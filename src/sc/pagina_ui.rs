//! A composed page of a note (a `scriptorium-pagina` block) open in the
//! compositor; saving writes the block back into the note.

use super::compositor::{Compositor, Event};
use super::library::Cx;
use super::Action;
use ateliet_core::scriptorium::book;
use ateliet_core::typeset::compose;

pub struct PaginaView {
    pub note: String,
    pub id: String,
    pub(super) edit: Option<Compositor>,
    missing: bool,
}

impl PaginaView {
    /// `path` is "<note>#<page id>".
    pub fn new(path: &str) -> PaginaView {
        let (note, id) = path.rsplit_once('#').unwrap_or((path, ""));
        PaginaView { note: note.into(), id: id.into(), edit: None, missing: false }
    }

    pub fn title(&self) -> String {
        format!("Página — {}", crate::vault::basename(&self.note))
    }

    pub(crate) fn moved(&mut self, path: &str) {
        self.note = path.to_owned();
        let title = self.title();
        if let Some(editor) = &mut self.edit {
            editor.retarget(path, title);
        }
    }

    pub fn dirty(&self) -> bool {
        self.edit.as_ref().is_some_and(|e| e.dirty())
    }

    pub fn ui(&mut self, ui: &mut eframe::egui::Ui, cx: &mut Cx) -> Vec<Action> {
        let mut acts = Vec::new();
        if self.edit.is_none() && !self.missing {
            let text = std::fs::read_to_string(cx.vault.root.join(&self.note)).unwrap_or_default();
            match compose::page_blocks(&text).into_iter().find(|(_, m)| m["id"].as_str() == Some(self.id.as_str())) {
                Some((_, m)) => {
                    let cfg = {
                        let ix = cx.vault.index.read().unwrap();
                        book::book_for(&ix, &self.note, &cx.sc.author()).map(|b| book::layout(&b)).unwrap_or_else(|| book::DEFAULT_LAYOUT.clone())
                    };
                    self.edit = Some(Compositor::new(m, false, cfg, 0, &self.note, &self.title()));
                }
                None => self.missing = true,
            }
        }
        let Some(ed) = self.edit.as_mut() else {
            ui.centered_and_justified(|ui| ui.label("Esta página composta não está mais na nota."));
            return acts;
        };
        match ed.ui(ui, cx) {
            Some(Event::Save) => acts.push(Action::SaveComposition(format!("scriptorium:pagina:{}#{}", self.note, self.id))),
            Some(Event::Close) => acts.push(Action::Open(self.note.clone(), false)),
            None => {}
        }
        acts
    }
}
