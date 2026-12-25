use serde::Serialize;

use crate::core::{Author, EditNote, Engine};
use crate::kiid::Kiid;

use super::names::uuid_name;

const SHOWN_EDITS: usize = 4;
const SHOWN_ITEMS: usize = 5;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Moved {
    pub by: String,
    pub what: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    #[serde(skip_serializing_if = "is_zero")]
    pub more_items: usize,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Since {
    pub changes: Vec<Moved>,
    #[serde(skip_serializing_if = "is_zero")]
    pub earlier: usize,
    #[serde(skip)]
    pub complete: bool,
}

impl Since {
    pub fn moved(&self) -> bool {
        !self.changes.is_empty() || self.earlier > 0 || !self.complete
    }
}

fn who(author: &Option<Author>) -> String {
    match author {
        Some(Author::Agent { name }) => name.clone(),
        Some(Author::Human) | None => "the user".to_owned(),
    }
}

fn moved(engine: &Engine, note: &EditNote) -> Moved {
    let mut names: Vec<String> = Vec::new();
    for change in &note.items {
        let name = Kiid::parse(&change.id).map_or_else(|| change.id.clone(), |uuid| uuid_name(engine, uuid));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let shown = names.len().min(SHOWN_ITEMS);
    let more_items = note.changed.saturating_sub(shown);
    names.truncate(shown);
    Moved { by: who(&note.author), what: note.label.clone(), items: names, more_items }
}

pub fn changes_since(engine: &Engine, revision: u64, own: Option<&str>) -> Since {
    let after = engine.edits_after(revision);
    let theirs: Vec<&EditNote> = after.notes.iter().filter(|note| !matches!((&note.author, own), (Some(Author::Agent { name }), Some(own)) if name == own)).collect();
    let earlier = theirs.len().saturating_sub(SHOWN_EDITS);
    let changes = theirs[earlier..].iter().map(|note| moved(engine, note)).collect();
    Since { changes, earlier, complete: after.complete }
}
