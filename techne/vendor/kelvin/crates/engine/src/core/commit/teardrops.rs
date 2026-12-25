use std::collections::HashMap;

use crate::kiid::Kiid;

use super::super::design::{DocId, Item};
use super::super::pcb_item::{BoardItem, BoardRef};
use super::{Commit, Picker, Seen};

pub(in crate::core) struct TeardropBase {
    pub(in crate::core) anchors: std::collections::BTreeMap<Kiid, crate::pcb::teardrop::ZoneAnchors>,
    pub(in crate::core) links: std::collections::BTreeMap<Kiid, std::collections::BTreeSet<Kiid>>,
    states: std::collections::HashMap<Kiid, Option<BoardItem>>,
    from: usize,
}

impl Commit<'_> {
    pub(in crate::core) fn teardrop_base(&self) -> Option<&TeardropBase> {
        self.teardrop_base.as_ref()
    }

    pub(in crate::core) fn changes_teardrop_inputs(&self) -> bool {
        let from = self.teardrop_base.as_ref().map_or(0, |base| base.from);
        self.teardrop_settings_changed || self.pickers.iter().skip(from).any(|picker| picker.doc() == Some(DocId::Board) || matches!(picker, Picker::DrcRules { .. }))
    }

    pub(in crate::core) fn propagate_nets(&mut self) {
        super::super::pcb_commit::recalculate(self.design, &mut self.pickers);
    }

    pub(in crate::core) fn watch_board(&mut self, doc: DocId) {
        if doc != DocId::Board || self.teardrop_base.is_some() {
            return;
        }
        let Some((_, board)) = &self.design.board else { return };
        let (anchors, links) = match self.design.connectivity() {
            Some(connectivity) => (crate::pcb::teardrop::teardrop_anchors(board, connectivity), crate::pcb::teardrop::track_links(board, connectivity)),
            None => Default::default(),
        };
        self.teardrop_base = Some(TeardropBase { anchors, links, states: HashMap::new(), from: 0 });
    }

    pub(in crate::core) fn teardrops_are_current(&mut self) {
        self.teardrop_settings_changed = false;
        let Some(base) = &self.teardrop_base else { return };
        let mut ids: Vec<Kiid> = base.states.keys().copied().collect();
        ids.extend(self.pickers.iter().skip(base.from).filter(|picker| picker.doc() == Some(DocId::Board)).filter_map(|picker| picker.target().map(|(_, id)| id)));
        ids.sort();
        ids.dedup();
        let Some((_, board)) = &self.design.board else { return };
        let mut copy = (**board).clone();
        let connectivity = crate::pcb::connectivity::ConnectivityData::build(&mut copy);
        let (anchors, links) = (crate::pcb::teardrop::teardrop_anchors(&copy, &connectivity), crate::pcb::teardrop::track_links(&copy, &connectivity));
        let states = ids
            .into_iter()
            .map(|id| {
                let now = self.design.locate(DocId::Board, id).and_then(|slot| match self.design.get(DocId::Board, slot) {
                    Item::Board(item) => Some(item),
                    Item::Sch(_) => None,
                });
                (id, now)
            })
            .collect();
        self.teardrop_base = Some(TeardropBase { anchors, links, states, from: self.pickers.len() });
    }

    pub(in crate::core) fn teardrop_items(&self) -> Vec<BoardRef<'_>> {
        let Some(base) = &self.teardrop_base else { return Vec::new() };
        let mut first: Vec<(Kiid, Option<BoardRef<'_>>)> = Vec::new();
        for (id, state) in &base.states {
            first.push((*id, state.as_ref().map(BoardItem::as_ref)));
        }
        for picker in self.pickers.iter().skip(base.from) {
            if picker.doc() != Some(DocId::Board) {
                continue;
            }
            let (id, before) = match picker {
                Picker::New { id, .. } => (*id, None),
                Picker::Deleted { item, .. } | Picker::Changed { item, .. } => (item.uuid(), item.board_ref()),
                _ => continue,
            };
            if !first.iter().any(|(seen, _)| *seen == id) {
                first.push((id, before));
            }
        }
        let mut items = Vec::new();
        for (id, before) in first {
            if let Some(state) = base.states.get(&id) {
                let now = self.design.locate(DocId::Board, id).and_then(|slot| match self.design.get(DocId::Board, slot) {
                    Item::Board(item) => Some(item),
                    Item::Sch(_) => None,
                });
                if now.as_ref() == state.as_ref() {
                    continue;
                }
            }
            items.extend(before);
            if let Some(slot) = self.design.locate(DocId::Board, id) {
                if let Seen::Board(after) = self.design.seen(DocId::Board, slot) {
                    items.push(after);
                }
            }
        }
        items
    }
}
