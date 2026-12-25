use std::collections::VecDeque;

use super::{Author, Diff, ItemChange};

const KEPT_NOTES: usize = 64;
const KEPT_ITEMS: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct EditNote {
    pub revision: u64,
    pub author: Option<Author>,
    pub label: String,
    pub items: Vec<ItemChange>,
    pub changed: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditsAfter {
    pub notes: Vec<EditNote>,
    pub complete: bool,
}

#[derive(Debug, Clone, Default)]
pub(super) struct EditLog {
    notes: VecDeque<EditNote>,
    dropped_up_to: u64,
}

impl EditLog {
    pub(super) fn note(&mut self, revision: u64, author: Option<Author>, label: &str, diff: &Diff) {
        let all = || diff.added.iter().chain(&diff.modified).chain(&diff.removed);
        self.notes.push_back(EditNote { revision, author, label: label.to_owned(), items: all().take(KEPT_ITEMS).cloned().collect(), changed: all().count() });
        while self.notes.len() > KEPT_NOTES {
            if let Some(dropped) = self.notes.pop_front() {
                self.dropped_up_to = self.dropped_up_to.max(dropped.revision);
            }
        }
    }

    pub(super) fn credit_newest(&mut self, revision: u64, author: Author) {
        if let Some(note) = self.notes.back_mut().filter(|note| note.revision == revision) {
            note.author = Some(author);
        }
    }

    pub(super) fn after(&self, revision: u64) -> EditsAfter {
        EditsAfter { notes: self.notes.iter().filter(|note| note.revision > revision).cloned().collect(), complete: revision >= self.dropped_up_to }
    }
}

impl super::Engine {
    pub fn edits_after(&self, revision: u64) -> EditsAfter {
        self.edits.after(revision)
    }

    pub fn credit_newest_edit(&mut self, author: Author) {
        self.edits.credit_newest(self.revision, author);
    }
}
