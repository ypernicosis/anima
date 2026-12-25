// Port of KiCad 10.0.8 pcbnew/drc/rule_editor/drc_re_panel_matcher.cpp and drc_re_panel_matcher.h.

use std::collections::BTreeSet;

use super::Rule;
use super::enums::ConstraintName;
use crate::libeval::drc_rule::DrcConstraintType;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrcPanelClaim {
    pub panel_type: ConstraintName,
    pub required_constraints: BTreeSet<DrcConstraintType>,
    pub optional_constraints: BTreeSet<DrcConstraintType>,
    pub priority: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrcPanelMatch {
    pub panel_type: ConstraintName,
    pub claimed_constraints: BTreeSet<DrcConstraintType>,
}

pub struct DrcPanelMatcher {
    claims: Vec<DrcPanelClaim>,
}

impl Default for DrcPanelMatcher {
    fn default() -> Self {
        DrcPanelMatcher::new()
    }
}

impl DrcPanelMatcher {
    pub fn new() -> DrcPanelMatcher {
        let mut matcher = DrcPanelMatcher { claims: Vec::new() };
        matcher.init_claims();
        matcher
    }

    fn init_claims(&mut self) {
        use ConstraintName as P;
        use DrcConstraintType as C;
        let table: [(P, &[C], &[C], i32); 29] = [
            (P::RoutingDiffPair, &[C::TrackWidth, C::DiffPairGap], &[C::MaxUncoupled, C::Skew], 100),
            (P::ViaStyle, &[C::ViaDiameter, C::HoleSize], &[], 90),
            (P::MinimumTextHeightAndThickness, &[C::TextHeight, C::TextThickness], &[], 80),
            (P::RoutingWidth, &[C::TrackWidth], &[], 70),
            (P::AbsoluteLength, &[C::Length], &[], 60),
            (P::PermittedLayers, &[C::Assertion], &[], 50),
            (P::AllowedOrientation, &[C::Assertion], &[], 40),
            (P::MinimumClearance, &[C::Clearance], &[], 30),
            (P::CopperToEdgeClearance, &[C::EdgeClearance], &[], 30),
            (P::CopperToHoleClearance, &[C::HoleClearance], &[], 30),
            (P::HoleToHoleDistance, &[C::HoleToHole], &[], 30),
            (P::CourtyardClearance, &[C::CourtyardClearance], &[], 30),
            (P::MinimumSoldermaskSliver, &[C::SolderMaskSliver], &[], 30),
            (P::PhysicalClearance, &[C::PhysicalClearance], &[], 30),
            (P::SilkToSilkClearance, &[C::SilkClearance], &[], 30),
            (P::CreepageDistance, &[C::Creepage], &[], 30),
            (P::HoleSize, &[C::HoleSize], &[], 20),
            (P::MinimumViaDiameter, &[C::ViaDiameter], &[], 20),
            (P::MinimumAnnularWidth, &[C::AnnularWidth], &[], 20),
            (P::MinimumConnectionWidth, &[C::ConnectionWidth], &[], 20),
            (P::MaximumViaCount, &[C::ViaCount], &[], 20),
            (P::SoldermaskExpansion, &[C::SolderMaskExpansion], &[], 20),
            (P::SolderpasteExpansion, &[C::SolderPasteAbsMargin], &[], 20),
            (P::MinimumThermalReliefSpokeCount, &[C::MinResolvedSpokes], &[], 20),
            (P::MatchedLengthDiffPair, &[C::Length, C::Skew], &[], 65),
            (P::MatchedLengthDiffPair, &[C::Skew], &[], 55),
            (P::RoutingDiffPair, &[C::DiffPairGap], &[C::MaxUncoupled], 15),
            (P::RoutingDiffPair, &[C::MaxUncoupled], &[], 10),
            (P::ViasUnderSmd, &[C::Disallow], &[], 5),
        ];

        self.claims = table
            .into_iter()
            .map(|(panel_type, required, optional, priority)| DrcPanelClaim {
                panel_type,
                required_constraints: required.iter().copied().collect(),
                optional_constraints: optional.iter().copied().collect(),
                priority,
            })
            .collect();

        self.claims.sort_by(|a, b| b.priority.cmp(&a.priority));
    }

    fn matches_claim(claim: &DrcPanelClaim, constraints: &BTreeSet<DrcConstraintType>) -> Option<BTreeSet<DrcConstraintType>> {
        if !claim.required_constraints.is_subset(constraints) {
            return None;
        }

        let mut claimed = claim.required_constraints.clone();
        claimed.extend(claim.optional_constraints.iter().filter(|optional| constraints.contains(optional)));

        if claimed.is_empty() {
            return None;
        }

        Some(claimed)
    }

    pub fn match_rule(&self, rule: &Rule) -> Vec<DrcPanelMatch> {
        let mut matches = Vec::new();

        let mut remaining: BTreeSet<DrcConstraintType> =
            rule.constraints.iter().map(|constraint| constraint.ty).filter(|ty| *ty != DrcConstraintType::Null).collect();

        if remaining.is_empty() {
            return matches;
        }

        for claim in &self.claims {
            if remaining.is_empty() {
                break;
            }

            let Some(claimed) = Self::matches_claim(claim, &remaining) else {
                continue;
            };

            if claim.panel_type == ConstraintName::ViasUnderSmd
                && !rule.condition.as_ref().is_some_and(|condition| condition.expression().contains("Pad_Type == 'SMD'"))
            {
                continue;
            }

            for ty in &claimed {
                remaining.remove(ty);
            }

            matches.push(DrcPanelMatch { panel_type: claim.panel_type, claimed_constraints: claimed });
        }

        if !remaining.is_empty() {
            matches.push(DrcPanelMatch { panel_type: ConstraintName::CustomRule, claimed_constraints: remaining });
        }

        matches
    }

    pub fn can_panel_load(&self, panel: ConstraintName, constraints: &BTreeSet<DrcConstraintType>) -> bool {
        match self.claims.iter().find(|claim| claim.panel_type == panel) {
            Some(claim) => constraints
                .iter()
                .all(|ty| claim.required_constraints.contains(ty) || claim.optional_constraints.contains(ty)),
            None => panel == ConstraintName::CustomRule,
        }
    }

    pub fn get_panel_for_constraint(&self, constraint_type: DrcConstraintType) -> ConstraintName {
        self.claims
            .iter()
            .find(|claim| {
                claim.required_constraints.len() == 1
                    && claim.optional_constraints.is_empty()
                    && claim.required_constraints.contains(&constraint_type)
            })
            .map_or(ConstraintName::CustomRule, |claim| claim.panel_type)
    }
}
