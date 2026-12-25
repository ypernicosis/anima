// Port of KiCad 10.0.8 eeschema/connection_graph.cpp (processSubGraphs, the candidate subgraphs of one sheet).

use std::collections::HashMap;

use super::graph::{ConnectionGraph, SgId};
use super::items::{ItemType, default_net_name};

pub(super) struct SheetCandidates {
    by_name: HashMap<String, Vec<(usize, SgId)>>,
    position: HashMap<SgId, usize>,
}

impl SheetCandidates {
    pub(super) fn named(&self, name: &str) -> &[(usize, SgId)] {
        self.by_name.get(name).map_or(&[], Vec::as_slice)
    }

    fn insert(&mut self, name: String, sg: SgId) {
        let entry = (self.position[&sg], sg);
        let list = self.by_name.entry(name).or_default();
        if let Err(at) = list.binary_search(&entry) {
            list.insert(at, entry);
        }
    }
}

impl ConnectionGraph<'_> {
    fn names_a_candidate_can_match(&mut self, sg: SgId) -> Vec<String> {
        let mut names = vec![self.conns.name(self.driver_conn(sg), true).to_string()];
        if !self.subgraphs[sg].multiple_drivers {
            return names;
        }
        let sheet = self.subgraphs[sg].sheet;
        for driver in self.subgraphs[sg].drivers.clone() {
            match self.table.items[driver].ty {
                ItemType::SheetPin => {}
                ItemType::Pin => {
                    if self.table.items[driver].pin.as_ref().is_some_and(|p| p.is_power()) {
                        names.push(default_net_name(&self.table, self.design, driver, sheet, false));
                    }
                }
                _ => names.push(self.name_for_driver(sg, driver)),
            }
        }
        names
    }

    pub(super) fn sheet_candidates(&mut self, sheet: usize) -> SheetCandidates {
        let subgraphs = self.sheet_to_subgraphs[&sheet].clone();
        let mut candidates = SheetCandidates {
            by_name: HashMap::new(),
            position: subgraphs.iter().enumerate().map(|(at, &sg)| (sg, at)).collect(),
        };
        for sg in subgraphs {
            if !self.subgraphs[sg].absorbed && self.subgraphs[sg].strong_driver {
                self.add_candidate(&mut candidates, sg);
            }
        }
        candidates
    }

    pub(super) fn add_candidate(&mut self, candidates: &mut SheetCandidates, sg: SgId) {
        for name in self.names_a_candidate_can_match(sg) {
            candidates.insert(name, sg);
        }
    }
}
