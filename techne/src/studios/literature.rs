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

/// A tela de escrita do techne: capítulos à esquerda, o capítulo aberto numa
/// coluna de leitura confortável à direita. Não é a nota do ateliet: sem abas,
/// sem explorador, sem o painel da biblioteca — só o livro e o texto.
pub struct Manuscript {
    pub book: String,
    pub chapter: Option<String>,
    /// O frontmatter cru (`--- … ---`), guardado à parte: a tela de escrita
    /// mostra só o corpo e o devolve inteiro ao salvar.
    pub head: String,
    pub text: String,
    pub words: usize,
    pub dirty: bool,
    pub edited: Option<std::time::Instant>,
}

#[derive(Default)]
pub struct Literature {
    pub library: crate::sc::library::Library,
    pub manuscript: Option<Manuscript>,
}

impl App {
    /// The literature studio screen. Returns false when a note or a tab takes
    /// over (the note editor is where a chapter is actually written).
    pub(crate) fn literature_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        if st.literature.manuscript.is_some() {
            return self.manuscript_ui(st, ui);
        }
        let act = header(self, st, ui, "letter studio", "livros, fanfics, roteiros");
        if act.back {
            st.kind = crate::studios::Kind::Home;
            return true;
        }
        if act.notes {
            return false;
        }
        let p = self.palette;
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return true;
        };
        let mut import_text = false;
        let mut export_text = false;
        let mut export_book = false;
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let book = st.literature.library.selected.clone();
            if crate::kit::quiet(ui, Some(crate::icons::EXTERNAL_LINK), "abrir no ateliet", p)
                .clicked()
            {
                let target = book
                    .clone()
                    .map(|b| root.join(b))
                    .unwrap_or_else(|| root.clone());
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
                ui.label(
                    egui::RichText::new(&st.bridge.status)
                        .size(10.5)
                        .color(p.faint),
                );
            }
        });
        if export_text {
            if let Some(rel) = st.literature.library.selected.clone() {
                if let Ok(text) = std::fs::read_to_string(root.join(&rel)) {
                    let title = techne_core::scriptorium::book::title_from_name(&rel);
                    let mut pkg = Package::new(
                        NativeKind::Text,
                        &title,
                        json!({ "markdown": text, "source": rel }),
                    );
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
            if let Some(f) = rfd::FileDialog::new()
                .add_filter(
                    "texto",
                    &["ttext", "tbook", "docx", "odt", "txt", "md", "html"],
                )
                .pick_file()
            {
                let name = f
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Importado".into());
                let ext = f
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                let loaded: Result<(String, String), String> = if ext == "docx" || ext == "odt" {
                    std::fs::read(&f)
                        .map_err(|e| e.to_string())
                        .and_then(|b| {
                            if ext == "docx" {
                                techne_core::docx_import::docx(&b)
                            } else {
                                techne_core::docx_import::odt(&b)
                            }
                        })
                        .map(|text| (name.clone(), text))
                } else if ext == "ttext" || ext == "tbook" {
                    Package::load(&f).map(|pkg| {
                        let md = pkg
                            .content
                            .get("markdown")
                            .and_then(|m| m.as_str())
                            .unwrap_or("")
                            .to_string();
                        let title = if pkg.manifest.title.trim().is_empty() {
                            name.clone()
                        } else {
                            pkg.manifest.title.clone()
                        };
                        (title, md)
                    })
                } else {
                    std::fs::read_to_string(&f)
                        .map_err(|e| e.to_string())
                        .map(|text| (name.clone(), text))
                };
                match loaded {
                    Ok((title, md)) => {
                        let rel = {
                            let Some(v) = self.vault.as_ref() else {
                                return true;
                            };
                            v.available_path(&format!("Livros/{title}"), "md")
                        };
                        let wrote = self
                            .vault
                            .as_ref()
                            .is_some_and(|v| v.write(&rel, &md).is_ok());
                        if wrote {
                            if let Some(v) = self.vault.as_mut() {
                                v.rescan();
                            }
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
                    let Some(v) = self.vault.as_ref() else {
                        return true;
                    };
                    let ix = v.index.read().unwrap();
                    let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
                    techne_core::scriptorium::book::book_by_path(&ix, &rel, &author).map(|b| {
                        let chapters = techne_core::scriptorium::book::chapters(&ix, &b);
                        let ch: Vec<serde_json::Value> = chapters
                            .iter()
                            .map(|c| {
                                let text = std::fs::read_to_string(v.root.join(&c.path))
                                    .unwrap_or_default();
                                json!({ "title": c.title, "path": c.path, "markdown": text })
                            })
                            .collect();
                        (b.title.clone(), b.author.clone(), ch)
                    })
                };
                if let Some((title, author, chapters)) = data {
                    let mut pkg = Package::new(
                        NativeKind::Book,
                        &title,
                        json!({ "title": title, "author": author, "chapters": chapters }),
                    );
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
            let Some(sc) = self.sc.as_mut() else {
                return true;
            };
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
            match &a {
                crate::sc::Action::View(v, b) if v == "binder" => {
                    let book = b.clone().or_else(|| st.literature.library.selected.clone());
                    if let Some(book) = book {
                        self.open_manuscript(st, &book, false);
                    }
                    continue;
                }
                crate::sc::Action::Continue(b) => {
                    let book = b.clone();
                    self.open_manuscript(st, &book, true);
                    continue;
                }
                _ => {}
            }
            let leaves = leaves_studio(&a);
            self.sc_apply(a);
            if leaves {
                close = true;
            }
        }
        !close
    }

    /// Abre a tela de escrita no livro, no primeiro capítulo (ou no último
    /// editado, quando vem de "Continuar escrevendo").
    fn open_manuscript(&mut self, st: &mut Studio, book: &str, prefer_last: bool) {
        let Some(v) = self.vault.as_ref() else { return };
        let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
        let pick = {
            let ix = v.index.read().unwrap();
            match techne_core::scriptorium::book::book_by_path(&ix, book, &author) {
                Some(b) => {
                    let chs = techne_core::scriptorium::book::chapters(&ix, &b);
                    if prefer_last {
                        chs.iter().max_by_key(|c| c.mtime).map(|c| c.path.clone())
                    } else {
                        chs.first().map(|c| c.path.clone())
                    }
                }
                None => None,
            }
        };
        let raw = pick
            .as_ref()
            .and_then(|p| std::fs::read_to_string(v.root.join(p)).ok())
            .unwrap_or_default();
        let (head, text) = split_body(&raw);
        let words = techne_core::scriptorium::count_words(&text);
        st.literature.manuscript = Some(Manuscript {
            book: book.to_string(),
            chapter: pick,
            head,
            text,
            words,
            dirty: false,
            edited: None,
        });
    }

    fn select_chapter(&mut self, st: &mut Studio, path: String) {
        self.save_manuscript(st);
        let raw = self
            .vault
            .as_ref()
            .and_then(|v| std::fs::read_to_string(v.root.join(&path)).ok())
            .unwrap_or_default();
        let (head, text) = split_body(&raw);
        let words = techne_core::scriptorium::count_words(&text);
        if let Some(m) = st.literature.manuscript.as_mut() {
            m.chapter = Some(path);
            m.head = head;
            m.text = text;
            m.words = words;
            m.dirty = false;
            m.edited = None;
        }
    }

    fn save_manuscript(&mut self, st: &mut Studio) {
        let Some(m) = st.literature.manuscript.as_ref() else {
            return;
        };
        if !m.dirty {
            return;
        }
        let Some(ch) = m.chapter.clone() else { return };
        let head = m.head.clone();
        let body = m.text.clone();
        let text = format!("{head}{body}");
        let Some(v) = self.vault.as_ref() else { return };
        if v.write(&ch, &text).is_err() {
            return;
        }
        v.index.write().unwrap().update(std::slice::from_ref(&ch));
        if let Some(v) = self.vault.as_mut() {
            v.rescan();
        }
        let words = techne_core::scriptorium::count_words(&body);
        if let Some(m) = st.literature.manuscript.as_mut() {
            m.dirty = false;
            m.words = words;
        }
    }

    /// A tela de escrita: minimalista, a coluna do texto no centro.
    fn manuscript_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;

        let due = st
            .literature
            .manuscript
            .as_ref()
            .map(|m| {
                m.dirty
                    && m.edited
                        .map(|t| t.elapsed() >= std::time::Duration::from_millis(700))
                        .unwrap_or(false)
            })
            .unwrap_or(false);
        if due {
            self.save_manuscript(st);
        }

        let Some(m) = st.literature.manuscript.as_ref() else {
            return true;
        };
        let book = m.book.clone();
        let current = m.chapter.clone();
        let words = m.words;

        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            st.literature.manuscript = None;
            return true;
        };
        let _ = root;
        let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
        let (book_title, chapters) = {
            let Some(v) = self.vault.as_ref() else {
                return true;
            };
            let ix = v.index.read().unwrap();
            match techne_core::scriptorium::book::book_by_path(&ix, &book, &author) {
                Some(b) => (
                    b.title.clone(),
                    techne_core::scriptorium::book::chapters(&ix, &b),
                ),
                None => (
                    techne_core::scriptorium::book::title_from_name(&book),
                    Vec::new(),
                ),
            }
        };

        let mut back = false;
        let mut select: Option<String> = None;
        let mut new_chapter = false;

        ui.horizontal(|ui| {
            if crate::kit::quiet(ui, Some(crate::icons::ARROW_LEFT), "estante", p).clicked() {
                back = true;
            }
            ui.add_space(4.0);
            crate::kit::eyebrow(ui, "manuscrito", p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let estado = st
                    .literature
                    .manuscript
                    .as_ref()
                    .map(|m| if m.dirty { "escrevendo…" } else { "salvo" })
                    .unwrap_or("salvo");
                ui.label(
                    egui::RichText::new(format!("{words} palavras · {estado}"))
                        .size(11.0)
                        .color(p.faint),
                );
            });
        });
        ui.add_space(2.0);
        crate::kit::rule(ui, p);
        ui.add_space(12.0);

        let mut text = st
            .literature
            .manuscript
            .as_ref()
            .map(|m| m.text.clone())
            .unwrap_or_default();
        let mut changed = false;
        let has_chapter = current.is_some();

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(230.0, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.label(
                        egui::RichText::new(&book_title)
                            .font(crate::kit::serif(18.0))
                            .color(p.text),
                    );
                    ui.add_space(10.0);
                    crate::kit::eyebrow(ui, "capítulos", p);
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .id_salt("ms-chapters")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for c in &chapters {
                                let is = current.as_deref() == Some(c.path.as_str());
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 30.0),
                                    egui::Sense::click(),
                                );
                                if is || resp.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        6.0,
                                        if is { p.bg_active } else { p.bg_hover },
                                    );
                                }
                                let name = if c.title.is_empty() {
                                    techne_core::scriptorium::book::title_from_name(&c.path)
                                } else {
                                    c.title.clone()
                                };
                                let color = if is { p.text } else { p.muted };
                                ui.painter().text(
                                    egui::pos2(rect.left() + 9.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    &name,
                                    crate::kit::serif(14.5),
                                    color,
                                );
                                if resp.clicked() {
                                    select = Some(c.path.clone());
                                }
                            }
                            ui.add_space(8.0);
                            if crate::kit::quiet(ui, Some(crate::icons::PLUS), "capítulo", p)
                                .clicked()
                            {
                                new_chapter = true;
                            }
                        });
                },
            );

            ui.add_space(14.0);
            let r = ui.available_rect_before_wrap();
            ui.painter()
                .vline(r.left(), r.y_range(), egui::Stroke::new(1.0, p.border));
            ui.add_space(26.0);

            ui.vertical(|ui| {
                if !has_chapter {
                    ui.add_space(44.0);
                    ui.label(
                        egui::RichText::new("Nenhum capítulo ainda.")
                            .font(crate::kit::serif(19.0))
                            .color(p.muted),
                    );
                    ui.label(
                        egui::RichText::new("Crie o primeiro no botão à esquerda.")
                            .size(12.5)
                            .color(p.faint),
                    );
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt("ms-editor")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let max = 720.0f32;
                        let w = ui.available_width().min(max);
                        let pad = ((ui.available_width() - w) / 2.0).max(0.0);
                        ui.horizontal(|ui| {
                            ui.add_space(pad);
                            let resp = ui.add(
                                egui::TextEdit::multiline(&mut text)
                                    .font(crate::kit::serif(18.0))
                                    .text_color(p.text)
                                    .desired_width(w)
                                    .desired_rows(26)
                                    .frame(egui::Frame::NONE)
                                    .hint_text(
                                        egui::RichText::new("Comece a escrever…")
                                            .font(crate::kit::serif(18.0))
                                            .color(p.faint),
                                    ),
                            );
                            if resp.changed() {
                                changed = true;
                            }
                        });
                    });
            });
        });

        if changed {
            if let Some(m) = st.literature.manuscript.as_mut() {
                m.text = text;
                m.dirty = true;
                m.edited = Some(std::time::Instant::now());
            }
        }
        if let Some(path) = select {
            self.select_chapter(st, path);
        }
        if new_chapter {
            self.sc_apply(crate::sc::Action::NewChapter(book.clone()));
        }
        if back {
            self.save_manuscript(st);
            st.literature.manuscript = None;
        }
        true
    }
}

/// Separa o frontmatter do corpo: a tela de escrita edita só o corpo e devolve
/// o cabeçalho intacto ao salvar.
fn split_body(text: &str) -> (String, String) {
    if let Some(rest) = text.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            let mut cut = 3 + end + 4;
            let bytes = text.as_bytes();
            while cut < bytes.len() && (bytes[cut] == b'\n' || bytes[cut] == b'\r') {
                cut += 1;
            }
            return (text[..cut].to_string(), text[cut..].to_string());
        }
    }
    (String::new(), text.to_string())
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
    use super::{leaves_studio, split_body};
    use crate::sc::Action;

    #[test]
    fn o_corpo_nao_mostra_o_frontmatter() {
        let raw = "---\nscriptorium: capitulo\nordem: 1\n---\n\no texto\n";
        let (head, body) = split_body(raw);
        assert_eq!(body, "o texto\n");
        assert_eq!(format!("{head}{body}"), raw);
        let (head, body) = split_body("só corpo\n");
        assert!(head.is_empty());
        assert_eq!(body, "só corpo\n");
    }

    #[test]
    fn o_manuscrito_nao_fecha_o_estudio() {
        assert!(!leaves_studio(&Action::View(
            "binder".into(),
            Some("Livros/x.md".into())
        )));
        assert!(leaves_studio(&Action::View("mundo".into(), None)));
        assert!(leaves_studio(&Action::Open("Livros/x.md".into(), false)));
        assert!(!leaves_studio(&Action::SelectBook("Livros/x.md".into())));
    }
}
