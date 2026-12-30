//! Enredo (plot): the book's plot tool inside the letter studio.
//!
//! The full Enredo workspace — Grade, Escaleta, Cronologia, Pistas, Arcos,
//! Mural and Relações, with filters, narrative structures, saga scope, drag
//! and drop, drawers and dialogs — is the legacy `sc::enredo_ui::EnredoView`.
//! Here it is hosted directly inside the studio tool, with its own actions
//! translated to the letter studio (no note tab is opened, the studio never
//! changes).

use super::{BookTool, Dialog, NewChapterForm, NewCharacterForm};
use crate::app::App;
use crate::sc::enredo_ui::EnredoView;
use crate::sc::library::Cx;
use crate::sc::Action;
use crate::studios::Studio;
use eframe::egui;
use serde_json::Value as Json;
use techne_core::scriptorium::book;

pub struct PlotState {
    /// Mirrors `EnredoView::is_dirty`; kept as a plain field because the
    /// studio header, workspace save and close checks read it directly.
    pub dirty: bool,
    view: Option<Box<EnredoView>>,
}

impl Default for PlotState {
    fn default() -> PlotState {
        PlotState {
            dirty: false,
            view: None,
        }
    }
}

impl PlotState {
    /// The view of the book that is open right now. A new view is created
    /// when the book changes (or on the first frame of the tool).
    fn view_for(&mut self, book: &str) -> &mut EnredoView {
        let stale = self
            .view
            .as_ref()
            .is_none_or(|v| v.book() != book);
        if stale {
            self.view = Some(Box::new(EnredoView::new(book)));
            self.dirty = false;
        }
        self.view.as_mut().unwrap()
    }

    /// True while an Enredo overlay (drawer, dialog or board editor) should
    /// consume Escape before the studio leaves the book.
    pub(super) fn wants_escape(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|v| v.wants_escape())
    }
}

impl App {
    pub(super) fn letter_save_plot(&mut self, st: &mut Studio) {
        let Some(book) = st
            .literature
            .workspace
            .as_ref()
            .map(|ws| ws.book.clone())
        else {
            return;
        };
        let dirty = st.literature.workspace.as_ref().is_some_and(|ws| {
            ws.plot.dirty
                || ws
                    .plot
                    .view
                    .as_ref()
                    .is_some_and(|v| v.is_dirty())
        });
        if !dirty {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.plot.dirty = false;
            }
            return;
        }
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        let author = self.letter_author();
        let saved = {
            let Some(v) = self.vault.as_ref() else {
                return;
            };
            let Ok(ix) = v.index.read() else {
                return;
            };
            let Some(ws) = st.literature.workspace.as_mut() else {
                return;
            };
            ws.plot
                .view
                .as_mut()
                .and_then(|view| view.save(&root, &ix, &author))
        };
        match saved {
            Some(path) => {
                self.letter_written(std::slice::from_ref(&path));
                if let Some(ws) = st.literature.workspace.as_mut() {
                    if ws.book == book {
                        ws.plot.dirty = ws
                            .plot
                            .view
                            .as_ref()
                            .is_some_and(|v| v.is_dirty());
                    }
                }
            }
            None => {
                let still = {
                    let Some(ws) = st.literature.workspace.as_mut() else {
                        return;
                    };
                    if let Some(view) = ws.plot.view.as_mut() {
                        view.defer_save();
                    }
                    let still = ws
                        .plot
                        .view
                        .as_ref()
                        .is_some_and(|v| v.is_dirty());
                    ws.plot.dirty = still;
                    still
                };
                if still {
                    st.toast = Some("Não foi possível salvar o enredo.".into());
                }
            }
        }
    }

    pub(super) fn plot_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let book = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            ws.book.clone()
        };
        {
            let Some(ws) = st.literature.workspace.as_mut() else {
                return;
            };
            ws.plot.view_for(&book);
        }
        let acts = {
            let Some(v) = self.vault.as_ref() else {
                return;
            };
            let Some(sc) = self.sc.as_mut() else {
                return;
            };
            let Some(ws) = st.literature.workspace.as_mut() else {
                return;
            };
            let Some(view) = ws.plot.view.as_mut() else {
                return;
            };
            let mut cx = Cx {
                vault: v,
                sc,
                caches: &mut self.caches,
                palette: p,
                dv: &self.dv_settings,
                music: &self.music,
            };
            view.ui(ui, &mut cx)
        };
        let mut switched_book: Option<String> = None;
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.plot.dirty = ws
                .plot
                .view
                .as_ref()
                .is_some_and(|v| v.is_dirty());
            if let Some(view) = ws.plot.view.as_ref() {
                if view.book() != ws.book.as_str() {
                    switched_book = Some(view.book().to_string());
                }
            }
        }
        for action in acts {
            self.plot_action(st, action);
        }
        if let Some(new_book) = switched_book {
            if st
                .literature
                .workspace
                .as_ref()
                .is_some_and(|w| w.book != new_book)
            {
                self.letter_open_book(st, &new_book, BookTool::Plot, false);
            }
        }
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.plot.dirty = ws
                .plot
                .view
                .as_ref()
                .is_some_and(|v| v.is_dirty());
        }
    }

    fn plot_action(&mut self, st: &mut Studio, action: Action) {
        let book = st
            .literature
            .workspace
            .as_ref()
            .map(|w| w.book.clone())
            .unwrap_or_default();
        match action {
            Action::Open(path, _) => self.plot_open(st, &path, &book),
            Action::OpenLink(target, source, _) => {
                self.plot_open_link(st, &target, &source, &book)
            }
            Action::NewChapter(book) => {
                st.literature.dialog = Some(Dialog::NewChapter(NewChapterForm::new(&book)));
            }
            Action::NewCharacter(book) => {
                st.literature.dialog =
                    Some(Dialog::NewCharacter(NewCharacterForm::new(&book)));
            }
            Action::Saved(path) => {
                self.letter_written(std::slice::from_ref(&path));
            }
            Action::SetFm(path, key, value) => {
                self.plot_set_fm(st, &path, &key, value);
            }
            Action::RetitleChapter(path, title) => {
                self.plot_retitle_chapter(st, &path, &title);
            }
            Action::Toast(msg) => {
                st.toast = Some(msg);
            }
            _ => {}
        }
    }

    fn plot_resolve_target(&self, target: &str, source: &str) -> Option<String> {
        let v = self.vault.as_ref()?;
        let raw = target.trim();
        let raw = raw.strip_prefix("[[").unwrap_or(raw);
        let raw = raw.strip_suffix("]]").unwrap_or(raw);
        let raw = raw.split('|').next().unwrap_or(raw).trim();
        if raw.is_empty() {
            return None;
        }
        if v.index
            .read()
            .ok()
            .is_some_and(|ix| ix.page(raw).is_some())
        {
            return Some(raw.to_string());
        }
        v.resolve(raw, source)
    }

    fn plot_open_link(&mut self, st: &mut Studio, target: &str, source: &str, book: &str) {
        let Some(resolved) = self.plot_resolve_target(target, source) else {
            st.toast = Some(format!("Link não encontrado: {target}"));
            return;
        };
        self.plot_open_resolved(st, &resolved, book);
    }

    fn plot_open(&mut self, st: &mut Studio, target: &str, book: &str) {
        let Some(resolved) = self.plot_resolve_target(target, book) else {
            st.toast = Some(format!("Não foi encontrado: {target}"));
            return;
        };
        self.plot_open_resolved(st, &resolved, book);
    }

    fn plot_open_resolved(&mut self, st: &mut Studio, resolved: &str, book: &str) {
        let author = self.letter_author();
        let kind = {
            let Some(v) = self.vault.as_ref() else {
                return;
            };
            let Ok(ix) = v.index.read() else {
                return;
            };
            let Some(b) = book::book_by_path(&ix, book, &author) else {
                return;
            };
            let in_manuscript = resolved
                .starts_with(&format!("{}/", b.manuscript));
            let belongs = in_manuscript
                || book::book_for(&ix, resolved, &author)
                    .is_some_and(|x| x.path == b.path);
            let chapter = ix.page(resolved).is_some()
                && (book::is_chapter(&ix, resolved) || in_manuscript);
            if chapter && belongs {
                "chapter"
            } else if book::characters(&ix, &b)
                .iter()
                .any(|c| c.as_str() == resolved)
            {
                "character"
            } else {
                ""
            }
        };
        match kind {
            "chapter" => {
                self.letter_select_chapter(st, resolved.to_string());
                let opened = st.literature.manuscript.as_ref().is_some_and(|m| {
                    m.book.as_str() == book && m.chapter.as_deref() == Some(resolved)
                });
                if opened {
                    self.letter_switch_tool(st, BookTool::Manuscript);
                }
            }
            "character" => {
                self.letter_cast_select(st, resolved);
                self.letter_switch_tool(st, BookTool::Cast);
            }
            _ => {
                st.toast = Some(format!(
                    "Abra {resolved} pela estante para ver esta nota."
                ));
            }
        }
    }

    fn plot_set_fm(&mut self, st: &mut Studio, path: &str, key: &str, value: Option<Json>) {
        let current = st
            .literature
            .manuscript
            .as_ref()
            .and_then(|m| m.chapter.clone());
        let is_current = current.as_deref() == Some(path);
        if is_current && !self.letter_save_manuscript(st) {
            return;
        }
        let key_owned = key.to_string();
        self.edit_file(path, |text| {
            techne_core::scriptorium::set_frontmatter(text, &key_owned, value.as_ref())
        });
        if let Some(v) = self.vault.as_mut() {
            v.rescan();
        }
        if is_current {
            self.letter_select_chapter(st, path.to_string());
        }
    }

    fn plot_retitle_chapter(&mut self, st: &mut Studio, path: &str, title: &str) {
        let t = title.trim();
        if t.is_empty() {
            return;
        }
        let current = st
            .literature
            .manuscript
            .as_ref()
            .and_then(|m| m.chapter.clone());
        let is_current = current.as_deref() == Some(path);
        if is_current && !self.letter_save_manuscript(st) {
            return;
        }
        let value = serde_json::json!(t);
        self.edit_file(path, |text| {
            techne_core::scriptorium::set_frontmatter(text, "titulo", Some(&value))
        });
        let name = crate::vault::basename(path).to_string();
        let num: String = name
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let new = format!(
            "{}{}",
            if num.is_empty() {
                String::new()
            } else {
                format!("{num} — ")
            },
            techne_core::scriptorium::safe_name(t)
        );
        let mut new_path = path.to_string();
        if new != name {
            let dir = crate::vault::parent(path);
            let ext = if path.to_lowercase().ends_with(".md")
                && !new.to_lowercase().ends_with(".md")
            {
                ".md"
            } else {
                ""
            };
            let to = if new.contains('/') || dir.is_empty() {
                format!("{new}{ext}")
            } else {
                format!("{dir}/{new}{ext}")
            };
            self.rename(path, &new);
            let moved = self.vault.as_ref().and_then(|v| {
                let ix = v.index.read().ok()?;
                ix.page(&to).map(|_| to.clone())
            });
            if let Some(to) = moved {
                new_path = to.clone();
                if let Some(ws) = st.literature.workspace.as_mut() {
                    if let Some(view) = ws.plot.view.as_mut() {
                        view.moved(&[(path.to_string(), new_path.clone())]);
                    }
                }
            }
        }
        if let Some(v) = self.vault.as_mut() {
            v.rescan();
        }
        if is_current {
            self.letter_select_chapter(st, new_path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sc::Sc;
    use crate::studios::Kind;
    use crate::vault::Vault;
    use eframe::egui;
    use techne_core::dataview::index::Index;

    struct Bench {
        app: App,
        st: Studio,
        ctx: egui::Context,
        _dir: tempfile::TempDir,
        root: std::path::PathBuf,
        book: String,
    }

    fn bench() -> Bench {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_path_buf();
        std::fs::create_dir_all(root.join("Livros/Vórtices/Manuscrito")).unwrap();
        std::fs::create_dir_all(root.join("Livros/Vórtices/Personagens")).unwrap();
        let book = "Livros/Vórtices/Vórtices.md".to_string();
        std::fs::write(
            root.join(&book),
            "---\nscriptorium: livro\ntitulo: Vórtices\nautor: Eu\nmeta_palavras: 80000\ncor: \"#2f6b6b\"\n---\n\n## Sinopse\n\nUma torre.\n",
        )
        .unwrap();
        std::fs::write(
            root.join("Livros/Vórtices/Manuscrito/01 — O céu.md"),
            "---\nscriptorium: capitulo\nordem: 1\ntitulo: O céu\nstatus: rascunho\ntipo: capitulo\n---\n\nO céu estava claro.\n",
        )
        .unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        let mut vault = Vault::open(&root, ctx.clone());
        *vault.index.write().unwrap() = Index::build(&root);
        vault.rescan();
        app.vault = Some(vault);
        app.sc = Some(Sc::load(&techne_core::vault::config_dir(&root)));
        let mut st = Studio::default();
        st.kind = Kind::Literature;
        Bench {
            app,
            st,
            ctx,
            _dir: d,
            root,
            book,
        }
    }

    fn frame(b: &mut Bench) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let ctx = b.ctx.clone();
        crate::testutil::run_ui(&ctx, input, |ui| {
            let _ = b.app.literature_ui(&mut b.st, ui);
        })
    }

    fn collect_text(shape: &egui::epaint::Shape, out: &mut String) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                out.push_str(t.galley.text());
                out.push('\n');
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_text(s, out);
                }
            }
            _ => {}
        }
    }

    fn texts(out: &egui::FullOutput) -> String {
        let mut s = String::new();
        for c in &out.shapes {
            collect_text(&c.shape, &mut s);
        }
        s
    }

    #[test]
    fn enredo_do_letter_studio_renderiza_o_view_completo() {
        let mut b = bench();
        let book = b.book.clone();
        b.app
            .letter_open_book(&mut b.st, &book, BookTool::Plot, false);
        let _ = frame(&mut b);
        let out = frame(&mut b);
        let text = texts(&out);
        for mode in [
            "Grade",
            "Escaleta",
            "Cronologia",
            "Pistas",
            "Arcos",
            "Mural",
            "Relações",
        ] {
            assert!(text.contains(mode), "modo {mode} deveria estar visível");
        }
        let ws = b.st.literature.workspace.as_ref().unwrap();
        assert!(ws.plot.view.is_some());
        assert_eq!(ws.plot.view.as_ref().unwrap().book(), book.as_str());
        assert!(!ws.plot.dirty);
        assert_eq!(b.st.kind, Kind::Literature);
        assert!(b.app.tabs.is_empty());
    }

    #[test]
    fn editar_no_enredo_marca_sujo_e_salva_no_cofre() {
        let mut b = bench();
        let book = b.book.clone();
        b.app
            .letter_open_book(&mut b.st, &book, BookTool::Plot, false);
        let _ = frame(&mut b);
        let _ = frame(&mut b);
        {
            let ws = b.st.literature.workspace.as_mut().unwrap();
            let view = ws.plot.view.as_mut().unwrap();
            view.changed();
        }
        let _ = frame(&mut b);
        assert!(b.st.literature.workspace.as_ref().unwrap().plot.dirty);
        b.app.letter_save_plot(&mut b.st);
        let ws = b.st.literature.workspace.as_ref().unwrap();
        assert!(!ws.plot.dirty);
        let path = b.root.join("Livros/Vórtices/Enredo/Enredo.md");
        assert!(path.is_file());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("scriptorium-enredo"));
    }

    #[test]
    fn acoes_do_enredo_abrem_capitulo_e_personagem_no_estudio() {
        let mut b = bench();
        let book = b.book.clone();
        b.app
            .letter_open_book(&mut b.st, &book, BookTool::Plot, false);
        let _ = frame(&mut b);
        let _ = frame(&mut b);
        let chapter = "Livros/Vórtices/Manuscrito/01 — O céu.md".to_string();
        b.app
            .plot_action(&mut b.st, Action::Open(chapter.clone(), true));
        assert_eq!(
            b.st.literature.workspace.as_ref().unwrap().tool,
            BookTool::Manuscript
        );
        assert_eq!(
            b.st.literature
                .manuscript
                .as_ref()
                .unwrap()
                .chapter
                .as_deref(),
            Some(chapter.as_str())
        );

        let char_path = b.app.letter_create_character(&book, "Ana").unwrap();
        b.st.literature.workspace.as_mut().unwrap().tool = BookTool::Plot;
        b.app
            .plot_action(&mut b.st, Action::Open(char_path, true));
        assert_eq!(
            b.st.literature.workspace.as_ref().unwrap().tool,
            BookTool::Cast
        );
        assert_eq!(b.st.kind, Kind::Literature);
        assert!(b.app.tabs.is_empty());
    }

    #[test]
    fn editar_metadado_de_capitulo_pelo_enredo_atualiza_a_nota() {
        let mut b = bench();
        let book = b.book.clone();
        let chapter = "Livros/Vórtices/Manuscrito/01 — O céu.md".to_string();
        b.app
            .letter_open_book(&mut b.st, &book, BookTool::Plot, false);
        let _ = frame(&mut b);
        b.app.plot_action(
            &mut b.st,
            Action::SetFm(chapter.clone(), "parte".into(), Some(serde_json::json!("Ato II"))),
        );
        let raw = std::fs::read_to_string(b.root.join(&chapter)).unwrap();
        assert!(raw.contains("Ato II"));
        assert!(b
            .st
            .literature
            .manuscript
            .as_ref()
            .unwrap()
            .head
            .contains("Ato II"));
        let ix = b.app.vault.as_ref().unwrap().index.read().unwrap();
        assert_eq!(ix.page(&chapter).unwrap().yaml["parte"], "Ato II");
    }

    #[test]
    fn novo_capitulo_abre_dialogo_nativo_sem_sair_do_estudio() {
        let mut b = bench();
        let book = b.book.clone();
        b.app
            .letter_open_book(&mut b.st, &book, BookTool::Plot, false);
        let _ = frame(&mut b);
        b.app.plot_action(&mut b.st, Action::NewChapter(book.clone()));
        assert!(matches!(
            b.st.literature.dialog,
            Some(Dialog::NewChapter(_))
        ));
        let _ = frame(&mut b);
        assert_eq!(b.st.kind, Kind::Literature);
        assert!(b.app.tabs.is_empty());
    }
}
