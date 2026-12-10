//! Literature studio: the Scriptorium's shelf and the books of the vault.
//!
//! The library is the same screen the ateliet opens (`sc::library::Library`);
//! from it a book is continued into the note editor, a chapter is created, or
//! the manuscript, the world, the outline, the cover and the export open in
//! tabs. A fanfic is a book with `genero: fanfic` (or any genre) in its frontmatter.

use crate::app::App;
use crate::studios::{header, Studio};
use eframe::egui;
use serde_json::json;
use techne_core::native::{Kind as NativeKind, Package};

#[derive(Default)]
pub struct Literature {
    pub library: crate::sc::library::Library,
}

impl App {
    /// The literature studio screen. Returns false when a note or a tab takes
    /// over (the note editor is where a chapter is actually written).
    pub(crate) fn literature_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let act = header(self, st, ui, "letter studio", "livros, fanfics, roteiros");
        if act.back {
            st.kind = crate::studios::Kind::Home;
            return true;
        }
        if act.notes {
            return false;
        }
        let p = self.palette;
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else { return true };
        let mut import_text = false;
        let mut export_text = false;
        let mut export_book = false;
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let book = st.literature.library.selected.clone();
            if crate::kit::quiet(ui, Some(crate::icons::EXTERNAL_LINK), "abrir no ateliet", p).clicked() {
                let target = book.clone().map(|b| root.join(b)).unwrap_or_else(|| root.clone());
                if let Err(e) = st.bridge.launch(&target) {
                    st.toast = Some(e);
                }
            }
            if crate::kit::quiet(ui, Some(crate::icons::SAVE), ".ttext", p).clicked() {
                export_text = true;
            }
            if crate::kit::quiet(ui, Some(crate::icons::FOLDER_OPEN), "abrir .ttext", p).clicked() {
                import_text = true;
            }
            if crate::kit::quiet(ui, Some(crate::icons::BOOK), ".tbook", p).clicked() {
                export_book = true;
            }
            if !st.bridge.found() {
                ui.label(egui::RichText::new(&st.bridge.status).size(10.5).color(p.faint));
            }
        });
        if export_text {
            if let Some(rel) = st.literature.library.selected.clone() {
                if let Ok(text) = std::fs::read_to_string(root.join(&rel)) {
                    let title = techne_core::scriptorium::book::title_from_name(&rel);
                    let mut pkg = Package::new(NativeKind::Text, &title, json!({ "markdown": text, "source": rel }));
                    pkg = pkg.with_source(&rel);
                    let out = format!("Livros/{}.ttext", techne_core::techne::slug(&title));
                    match pkg.save(&root.join(&out)) {
                        Ok(()) => st.toast = Some(format!("Salvo em {out}")),
                        Err(e) => st.toast = Some(e),
                    }
                }
            }
        }
        if import_text {
            if let Some(f) = rfd::FileDialog::new().add_filter("texto", &["ttext", "tbook", "docx", "odt", "txt", "md", "html"]).pick_file() {
                let name = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Importado".into());
                let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                let loaded: Result<(String, String), String> = if ext == "docx" || ext == "odt" {
                    std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| if ext == "docx" { techne_core::docx_import::docx(&b) } else { techne_core::docx_import::odt(&b) }).map(|text| (name.clone(), text))
                } else if ext == "ttext" || ext == "tbook" {
                    Package::load(&f).map(|pkg| {
                        let md = pkg.content.get("markdown").and_then(|m| m.as_str()).unwrap_or("").to_string();
                        let title = if pkg.manifest.title.trim().is_empty() { name.clone() } else { pkg.manifest.title.clone() };
                        (title, md)
                    })
                } else {
                    std::fs::read_to_string(&f).map_err(|e| e.to_string()).map(|text| (name.clone(), text))
                };
                match loaded {
                    Ok((title, md)) => {
                        let rel = {
                            let Some(v) = self.vault.as_ref() else { return true };
                            v.available_path(&format!("Livros/{title}"), "md")
                        };
                        let wrote = self.vault.as_ref().is_some_and(|v| v.write(&rel, &md).is_ok());
                        if wrote {
                            if let Some(v) = self.vault.as_mut() { v.rescan(); }
                            st.toast = Some(format!("Texto importado em {rel}"));
                        } else {
                            st.toast = Some("Não consegui escrever a nota importada.".into());
                        }
                    }
                    Err(e) => st.toast = Some(e),
                }
            }
        }
        if export_book {
            if let Some(rel) = st.literature.library.selected.clone() {
                let data = {
                    let Some(v) = self.vault.as_ref() else { return true };
                    let ix = v.index.read().unwrap();
                    let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
                    techne_core::scriptorium::book::book_by_path(&ix, &rel, &author).map(|b| {
                        let chapters = techne_core::scriptorium::book::chapters(&ix, &b);
                        let ch: Vec<serde_json::Value> = chapters.iter().map(|c| {
                            let text = std::fs::read_to_string(v.root.join(&c.path)).unwrap_or_default();
                            json!({ "title": c.title, "path": c.path, "markdown": text })
                        }).collect();
                        (b.title.clone(), b.author.clone(), ch)
                    })
                };
                if let Some((title, author, chapters)) = data {
                    let mut pkg = Package::new(NativeKind::Book, &title, json!({ "title": title, "author": author, "chapters": chapters }));
                    pkg = pkg.with_source(&rel);
                    let out = format!("Livros/{}.tbook", techne_core::techne::slug(&title));
                    match pkg.save(&root.join(&out)) {
                        Ok(()) => st.toast = Some(format!("Livro salvo em {out}")),
                        Err(e) => st.toast = Some(e),
                    }
                }
            }
        }
        let actions = {
            let Some(v) = self.vault.as_ref() else {
                ui.label("Abra um cofre para ver os livros.");
                return true;
            };
            let Some(sc) = self.sc.as_mut() else { return true };
            let mut cx = crate::sc::library::Cx {
                vault: v,
                sc,
                caches: &mut self.caches,
                palette: p,
                dv: &self.dv_settings,
                music: &self.music,
            };
            st.literature.library.ui(ui, &mut cx)
        };
        let mut close = false;
        for a in actions {
            let leaves = leaves_studio(&a);
            self.sc_apply(a);
            if leaves {
                close = true;
            }
        }
        !close
    }
}

/// Quais ações tiram o usuário da estante. `View("binder")` **não** tira: ele
/// só abre o painel do manuscrito ao lado, e fechar o estúdio ali deixava o
/// editor vazio no lugar do livro (a tela que parece a do ateliet). As demais
/// vistas (mundo, enredo, capa…) abrem uma aba e tomam a tela.
fn leaves_studio(a: &crate::sc::Action) -> bool {
    use crate::sc::Action;
    match a {
        Action::View(v, _) => v != "binder",
        Action::Open(..)
        | Action::Continue(_)
        | Action::OpenLink(..)
        | Action::CharacterModel(_)
        | Action::CreateSheetFor { .. }
        | Action::NewBook
        | Action::NewChapter(_)
        | Action::NewCharacter(_) => true,
        _ => false,
    }
}

#[cfg(test)]
mod nao_fecha {
    use super::leaves_studio;
    use crate::sc::Action;

    #[test]
    fn o_manuscrito_nao_fecha_o_estudio() {
        assert!(!leaves_studio(&Action::View("binder".into(), Some("Livros/x.md".into()))));
        assert!(leaves_studio(&Action::View("mundo".into(), None)));
        assert!(leaves_studio(&Action::Open("Livros/x.md".into(), false)));
        assert!(!leaves_studio(&Action::SelectBook("Livros/x.md".into())));
    }
}
