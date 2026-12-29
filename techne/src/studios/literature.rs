//! Letter studio: a native shelf and an immersive book workspace of the Techne.
//!
//! # UX study (what changed and why)
//!
//! The old letter studio delegated its landing to `sc::library::Library` and
//! every tool to `scriptorium:*` tabs in the note editor. Opening a chapter
//! left the studio, showed the Ateliet chrome, and the cover route was a
//! separate "simulating N pages" screen. The information architecture here is
//! the opposite: the shelf is the landing, and opening a book keeps
//! `Kind::Literature` on screen with one persistent internal tool rail:
//!
//! ```text
//! shelf (estante)
//!  └─ book workspace (always inside the letter studio)
//!       ├─ manuscrito   capítulos colapsáveis + coluna de escrita
//!       ├─ elenco       fichas de personagem (atributos, relações, seções)
//!       ├─ enredo       board / escaleta / linhas de cena
//!       ├─ mundo e mapas código do mundo + mapa em canvas nativo
//!       ├─ trilha       faixas do livro, links e arquivos
//!       ├─ capa         capa aberta real, lombada e exportação PNG/PDF
//!       ├─ diagramação  estilos, formato e preview real da página
//!       └─ exportar     formatos do livro, .ttext/.tbook e importação
//! ```
//!
//! Principles applied (better-interface, better-layout, better-typography,
//! better-colors, taste-skill):
//! - one accent per screen: the primary action or the active tool line;
//! - display serif for titles, Inter for controls, monospace for numbers;
//! - grouping by space and hairlines, never heavy cards or pill buttons;
//! - progressive disclosure: quick actions in the spotlight, details in the
//!   tools; `esc` returns to the shelf, `⌘S` saves and `Alt+1…8` switches tools
//!   when no field owns the keyboard;
//! - every tool has an empty state with one action, a loading state and an
//!   error toast that keeps the edited buffer dirty so nothing is lost.
//!
//! The workspace never calls `App::open`, never creates a note tab and never
//! calls the Ateliet bridge for a book. The shared studio header remains the only
//! door back to the suite; `literature_ui` keeps returning `bool`.

mod cast;
mod cover;
mod export;
mod layout;
mod plot;
mod shelf;
mod soundtrack;
mod style;
mod world;

use crate::app::App;
use crate::sc::BookStats;
use crate::studios::{header, Kind, Studio};
use eframe::egui;
use serde_json::json;
use std::sync::Arc;
use techne_core::scriptorium::book::{self, Book, Chapter};
use techne_core::scriptorium::count_words;

/// A tela de escrita do techne: o livro aberto com o capítulo atual e o
/// texto. `head` guarda o frontmatter cru para devolvê-lo intacto ao salvar.
pub struct Manuscript {
    pub book: String,
    pub chapter: Option<String>,
    pub head: String,
    pub text: String,
    pub words: usize,
    pub dirty: bool,
    pub edited: Option<std::time::Instant>,
}

/// The tools of an open book. They live inside the studio: switching a tool
/// changes the screen only, never the app's tabs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BookTool {
    #[default]
    Manuscript,
    Cast,
    Plot,
    World,
    Soundtrack,
    Cover,
    Layout,
    Export,
}

impl BookTool {
    pub const ALL: [(BookTool, &'static str, &'static str); 8] = [
        (BookTool::Manuscript, crate::icons::FEATHER, "manuscrito"),
        (BookTool::Cast, crate::icons::USERS, "elenco"),
        (BookTool::Plot, crate::icons::WAYPOINTS, "enredo"),
        (BookTool::World, crate::icons::GLOBE, "mundo e mapas"),
        (BookTool::Soundtrack, crate::icons::MUSIC, "trilha"),
        (BookTool::Cover, crate::icons::BOOK_OPEN, "capa"),
        (
            BookTool::Layout,
            crate::icons::LAYOUT_TEMPLATE,
            "diagramação",
        ),
        (BookTool::Export, crate::icons::DOWNLOAD, "exportar"),
    ];

    pub fn label(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|x| x.0 == self)
            .map(|x| x.2)
            .unwrap_or("")
    }

    pub fn from_index(i: usize) -> Option<BookTool> {
        Self::ALL.get(i).map(|x| x.0)
    }
}

/// State of the tools that only exist while a book is open. Each one is lazy
/// (the first draw loads from disk) and owns its own dirty/debounce clock.
pub struct Workspace {
    pub book: String,
    pub tool: BookTool,
    pub show_index: bool,
    pub cast: cast::CastState,
    pub plot: plot::PlotState,
    pub world: world::WorldState,
    pub soundtrack: soundtrack::SoundtrackState,
    pub cover: cover::CoverState,
    pub layout: layout::LayoutState,
}

impl Workspace {
    fn new(book: &str, tool: BookTool) -> Workspace {
        Workspace {
            book: book.to_string(),
            tool,
            show_index: true,
            cast: cast::CastState::default(),
            plot: plot::PlotState::default(),
            world: world::WorldState::default(),
            soundtrack: soundtrack::SoundtrackState::default(),
            cover: cover::CoverState::default(),
            layout: layout::LayoutState::default(),
        }
    }

    fn dirty(&self, manuscript: Option<&Manuscript>) -> bool {
        manuscript.is_some_and(|m| m.dirty)
            || self.cast.dirty
            || self.plot.dirty
            || self.world.dirty
            || self.soundtrack.dirty
            || self.cover.dirty
            || self.layout.dirty
    }
}

#[derive(Default)]
pub struct NewBookForm {
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub series: String,
    pub volume: String,
    pub genre: String,
    pub goal: String,
    pub deadline: String,
    pub synopsis: String,
    pub folder: String,
    pub error: Option<String>,
}

impl NewBookForm {
    pub fn new(author: &str, folder: &str) -> NewBookForm {
        NewBookForm {
            author: author.to_string(),
            goal: "80000".into(),
            folder: if folder.is_empty() { "Livros" } else { folder }.to_string(),
            ..Default::default()
        }
    }
}

pub struct NewChapterForm {
    pub book: String,
    pub title: String,
    pub part: String,
    pub tipo: usize,
    pub error: Option<String>,
}

impl NewChapterForm {
    pub fn new(book: &str) -> NewChapterForm {
        NewChapterForm {
            book: book.to_string(),
            title: String::new(),
            part: String::new(),
            tipo: 0,
            error: None,
        }
    }
}

pub struct NewCharacterForm {
    pub book: String,
    pub name: String,
    pub error: Option<String>,
}

impl NewCharacterForm {
    pub fn new(book: &str) -> NewCharacterForm {
        NewCharacterForm {
            book: book.to_string(),
            name: String::new(),
            error: None,
        }
    }
}

/// Modal forms hosted by the studio itself (no app tab is created).
pub enum Dialog {
    NewBook(NewBookForm),
    NewChapter(NewChapterForm),
    NewCharacter(NewCharacterForm),
}

#[derive(Default)]
pub struct Literature {
    /// Kept as the shared `Library` state because `Studio::asset_for` reads
    /// `library.selected` to offer the open book to a work. The old screen is
    /// not drawn: the shelf below is the native landing.
    pub library: crate::sc::library::Library,
    pub manuscript: Option<Manuscript>,
    pub workspace: Option<Workspace>,
    pub dialog: Option<Dialog>,
    pub shelf: shelf::ShelfState,
}

impl App {
    /// The letter studio screen. `true` keeps the studio open; `false` is only
    /// returned when the shared header asks to go to the notes.
    pub(crate) fn literature_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let modal_open = letter_modal_open(st);
        let app_dialog = st.literature.dialog.is_some();
        let act = header(self, st, ui, "letter studio", "livros, fanfics, roteiros");
        if modal_open {
            // Com um diálogo aberto, o cabeçalho não troca de estúdio nem de
            // cofre por trás dele; o formulário termina primeiro.
            st.switch_vault = false;
            if st.kind != Kind::Literature {
                st.kind = Kind::Literature;
            }
            let draw = |app: &mut App, st: &mut Studio, ui: &mut egui::Ui| {
                if st.literature.workspace.is_some() && st.literature.manuscript.is_some() {
                    app.workspace_ui(st, ui);
                } else {
                    app.shelf_ui(st, ui);
                }
            };
            if app_dialog {
                ui.add_enabled_ui(false, |ui| draw(self, st, ui));
            } else {
                draw(self, st, ui);
            }
            self.letter_dialogs(st, ui.ctx());
            return true;
        }
        if act.back {
            if self.letter_save_workspace(st) {
                st.kind = Kind::Home;
            }
            return true;
        }
        if act.notes {
            return !self.letter_save_workspace(st);
        }
        if st.switch_vault {
            if !self.letter_save_workspace(st) {
                st.switch_vault = false;
            }
        }
        if st.kind != Kind::Literature {
            // the header's 1..5 keys switched the studio; persist before leaving
            // and volta para o letter studio se a gravação falhar.
            if !self.letter_save_workspace(st) {
                st.kind = Kind::Literature;
            }
            return true;
        }
        let draw = |app: &mut App, st: &mut Studio, ui: &mut egui::Ui| {
            if st.literature.workspace.is_some() && st.literature.manuscript.is_some() {
                app.workspace_ui(st, ui);
            } else {
                app.shelf_ui(st, ui);
            }
        };
        draw(self, st, ui);
        self.letter_dialogs(st, ui.ctx());
        true
    }

    // ── data helpers ────────────────────────────────────────────────────────

    pub(super) fn letter_author(&self) -> String {
        self.sc.as_ref().map(|s| s.author()).unwrap_or_default()
    }

    /// The book and its computed statistics (word/chapter/scene/character
    /// counts), cached by the `Sc` caches and the vault generation.
    pub(super) fn letter_book(&mut self, path: &str) -> Option<(Book, Arc<BookStats>)> {
        let v = self.vault.as_ref()?;
        let (author, sc) = {
            let sc = self.sc.as_mut()?;
            (sc.author(), sc)
        };
        let ix = v.index.read().ok()?;
        let b = book::book_by_path(&ix, path, &author)?;
        let stats = sc.stats(&ix, &b);
        Some((b, stats))
    }

    pub(super) fn letter_chapters(&mut self, path: &str) -> Option<(Book, Vec<Chapter>)> {
        let v = self.vault.as_ref()?;
        let author = self.letter_author();
        let ix = v.index.read().ok()?;
        let b = book::book_by_path(&ix, path, &author)?;
        let chapters = book::chapters(&ix, &b);
        Some((b, chapters))
    }

    /// Every book in the vault with its statistics, for the shelf.
    pub(super) fn letter_books(&mut self) -> Vec<(Book, Arc<BookStats>)> {
        let (Some(v), Some(sc)) = (self.vault.as_ref(), self.sc.as_mut()) else {
            return Vec::new();
        };
        let author = sc.author();
        let ix = v.index.read().ok();
        let Some(ix) = ix else { return Vec::new() };
        let books = book::books(&ix, &author);
        books
            .into_iter()
            .map(|b| {
                let s = sc.stats(&ix, &b);
                (b, s)
            })
            .collect()
    }

    /// Write one vault-relative text file and refresh the index and tree.
    pub(super) fn letter_write(&mut self, rel: &str, text: &str) -> Result<(), String> {
        let write_res = match self.vault.as_ref() {
            Some(v) => v.write(rel, text),
            None => return Err("Cofre fechado.".into()),
        };
        if let Err(e) = write_res {
            return Err(format!("Não foi possível salvar {rel}: {e}"));
        }
        if let Some(v) = self.vault.as_ref() {
            v.index.write().unwrap().update(&[rel.to_string()]);
        }
        if let Some(v) = self.vault.as_mut() {
            v.rescan();
        }
        Ok(())
    }

    /// Register paths created by core helpers (which write directly to disk)
    /// in the index and vault tree.
    pub(super) fn letter_written(&mut self, rels: &[String]) {
        let Some(v) = self.vault.as_ref() else { return };
        if !rels.is_empty() {
            v.index.write().unwrap().update(rels);
        }
        if let Some(v) = self.vault.as_mut() {
            v.rescan();
        }
    }

    pub(super) fn letter_select(&mut self, st: &mut Studio, path: &str) {
        st.literature.library.selected = Some(path.to_string());
        if let Some(sc) = self.sc.as_mut() {
            sc.settings.set("ultimoLivro", json!(path));
        }
    }

    // ── opening a book / workspace ──────────────────────────────────────────

    pub(super) fn letter_open_book(
        &mut self,
        st: &mut Studio,
        book: &str,
        tool: BookTool,
        prefer_last: bool,
    ) {
        if st.literature.workspace.is_some() && !self.letter_save_workspace(st) {
            return;
        }
        let Some(v) = self.vault.as_ref() else { return };
        let author = self.letter_author();
        let pick = {
            let Ok(ix) = v.index.read() else { return };
            match book::book_by_path(&ix, book, &author) {
                Some(b) => {
                    let chs = book::chapters(&ix, &b);
                    if prefer_last {
                        chs.iter().max_by_key(|c| c.mtime).map(|c| c.path.clone())
                    } else {
                        chs.first().map(|c| c.path.clone())
                    }
                }
                None => {
                    drop(ix);
                    st.toast = Some("Livro não encontrado no cofre.".into());
                    return;
                }
            }
        };
        let (head, text) = match pick.as_ref() {
            Some(p) => match std::fs::read_to_string(v.root.join(p)) {
                Ok(raw) => split_body(&raw),
                Err(e) => {
                    st.toast = Some(format!("Não foi possível ler {p}: {e}"));
                    return;
                }
            },
            None => (String::new(), String::new()),
        };
        let words = count_words(&text);
        st.literature.manuscript = Some(Manuscript {
            book: book.to_string(),
            chapter: pick,
            head,
            text,
            words,
            dirty: false,
            edited: None,
        });
        st.literature.workspace = Some(Workspace::new(book, tool));
        self.letter_select(st, book);
    }

    pub(super) fn letter_back_to_shelf(&mut self, st: &mut Studio) {
        if !self.letter_save_workspace(st) {
            return;
        }
        st.literature.manuscript = None;
        st.literature.workspace = None;
        if let Some(sc) = self.sc.as_mut() {
            sc.settings.save();
        }
    }

    pub(super) fn letter_switch_tool(&mut self, st: &mut Studio, tool: BookTool) {
        let old = st.literature.workspace.as_ref().map(|w| w.tool);
        if old == Some(tool) {
            return;
        }
        if let Some(old) = old {
            if !self.letter_save_tool(st, old) {
                return;
            }
        }
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.tool = tool;
        }
    }

    fn letter_tool_dirty(st: &Studio, tool: BookTool) -> bool {
        let Some(ws) = st.literature.workspace.as_ref() else {
            return st.literature.manuscript.as_ref().is_some_and(|m| m.dirty);
        };
        match tool {
            BookTool::Manuscript => st.literature.manuscript.as_ref().is_some_and(|m| m.dirty),
            BookTool::Cast => ws.cast.dirty,
            BookTool::Plot => ws.plot.dirty,
            BookTool::World => ws.world.dirty,
            BookTool::Soundtrack => ws.soundtrack.dirty,
            BookTool::Cover => ws.cover.dirty,
            BookTool::Layout => ws.layout.dirty,
            BookTool::Export => false,
        }
    }

    fn letter_save_tool(&mut self, st: &mut Studio, tool: BookTool) -> bool {
        match tool {
            BookTool::Manuscript => self.letter_save_manuscript(st),
            BookTool::Cast => {
                let _ = self.letter_save_cast(st);
                !Self::letter_tool_dirty(st, tool)
            }
            BookTool::Plot => {
                self.letter_save_plot(st);
                !Self::letter_tool_dirty(st, tool)
            }
            BookTool::World => {
                self.letter_save_world(st);
                !Self::letter_tool_dirty(st, tool)
            }
            BookTool::Soundtrack => {
                self.letter_save_soundtrack(st);
                !Self::letter_tool_dirty(st, tool)
            }
            BookTool::Cover => {
                self.letter_save_cover(st);
                !Self::letter_tool_dirty(st, tool)
            }
            BookTool::Layout => self.letter_save_layout(st),
            BookTool::Export => true,
        }
    }

    /// Save every open buffer before leaving the studio, switching tools,
    /// dropping to the shelf or closing the vault. Failures keep the buffer
    /// dirty and show a toast; `false` means some buffer is still dirty.
    pub(crate) fn letter_save_workspace(&mut self, st: &mut Studio) -> bool {
        let mut ok = true;
        if st.literature.manuscript.is_some() {
            ok &= self.letter_save_manuscript(st);
        }
        if st.literature.workspace.is_some() {
            for tool in [
                BookTool::Cast,
                BookTool::Plot,
                BookTool::World,
                BookTool::Soundtrack,
                BookTool::Cover,
                BookTool::Layout,
            ] {
                ok &= self.letter_save_tool(st, tool);
            }
        }
        ok && !Self::letter_tool_dirty(st, BookTool::Manuscript)
            && [
                BookTool::Cast,
                BookTool::Plot,
                BookTool::World,
                BookTool::Soundtrack,
                BookTool::Cover,
                BookTool::Layout,
            ]
            .into_iter()
            .all(|tool| !Self::letter_tool_dirty(st, tool))
    }

    /// Grava o estado de todos os estúdios (incluindo o letter studio) sem
    /// fechar o estúdio. Usado ao sair do app/trocar de cofre.
    pub(crate) fn flush_studio(&mut self) {
        let Some(mut st) = self.studio.take() else {
            return;
        };
        // Sempre tenta gravar o letter studio, mesmo que o estúdio visível
        // tenha mudado (o workspace pode continuar sujo em segundo plano).
        if st.kind == Kind::Literature
            || st.literature.manuscript.is_some()
            || st.literature.workspace.is_some()
        {
            let _ = self.letter_save_workspace(&mut st);
        }
        if let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) {
            st.save(&root);
        }
        if let Some(sc) = self.sc.as_mut() {
            sc.settings.save();
        }
        self.studio = Some(st);
    }

    // ── creation helpers (called by native dialogs and tests) ───────────────

    pub(super) fn letter_create_book(&mut self, form: &NewBookForm) -> Result<Vec<String>, String> {
        let root = self
            .vault
            .as_ref()
            .map(|v| v.root.clone())
            .ok_or_else(|| "Cofre fechado.".to_string())?;
        let title = form.title.trim();
        if title.is_empty() {
            return Err("Dê um nome ao livro.".into());
        }
        let folder = if form.folder.trim().is_empty() {
            "Livros".to_string()
        } else {
            match letter_safe_rel(&form.folder) {
                Some(f) => f,
                None => {
                    return Err(
                        "Pasta inválida: use um caminho relativo dentro do cofre, sem '..' ou raiz absoluta."
                            .into(),
                    )
                }
            }
        };
        let nb = book::NewBook {
            title: title.to_string(),
            subtitle: form.subtitle.trim().to_string(),
            author: if form.author.trim().is_empty() {
                self.letter_author()
            } else {
                form.author.trim().to_string()
            },
            serie: form.series.trim().to_string(),
            volume: form.volume.trim().to_string(),
            genre: form.genre.trim().to_string(),
            goal: form.goal.trim().parse().unwrap_or(80000),
            deadline: form.deadline.trim().to_string(),
            synopsis: form.synopsis.trim().to_string(),
            folder,
        };
        let paths = book::create_book(&root, &nb)?;
        self.letter_written(&paths);
        Ok(paths)
    }

    pub(super) fn letter_create_chapter(
        &mut self,
        book_path: &str,
        title: &str,
        part: &str,
        tipo: &str,
    ) -> Result<String, String> {
        let root = self
            .vault
            .as_ref()
            .map(|v| v.root.clone())
            .ok_or_else(|| "Cofre fechado.".to_string())?;
        let author = self.letter_author();
        let res = {
            let Some(v) = self.vault.as_ref() else {
                return Err("Cofre fechado.".into());
            };
            let ix = v.index.read().map_err(|e| e.to_string())?;
            match book::book_by_path(&ix, book_path, &author) {
                Some(b) => book::create_chapter(&root, &ix, &b, title, part, tipo),
                None => Err("Livro não encontrado.".into()),
            }
        };
        let path = res?;
        self.letter_written(std::slice::from_ref(&path));
        Ok(path)
    }

    pub(super) fn letter_create_character(
        &mut self,
        book_path: &str,
        name: &str,
    ) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Informe o nome do personagem.".into());
        }
        let root = self
            .vault
            .as_ref()
            .map(|v| v.root.clone())
            .ok_or_else(|| "Cofre fechado.".to_string())?;
        let author = self.letter_author();
        let res = {
            let Some(v) = self.vault.as_ref() else {
                return Err("Cofre fechado.".into());
            };
            let ix = v.index.read().map_err(|e| e.to_string())?;
            match book::book_by_path(&ix, book_path, &author) {
                Some(b) => book::create_character(&root, &ix, &b, name),
                None => Err("Livro não encontrado.".into()),
            }
        };
        let path = res?;
        self.letter_written(std::slice::from_ref(&path));
        Ok(path)
    }

    // ── workspace shell ─────────────────────────────────────────────────────

    fn workspace_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let Some(ws) = st.literature.workspace.as_ref() else {
            return;
        };
        let book = ws.book.clone();
        let tool = ws.tool;
        let dirty = ws.dirty(st.literature.manuscript.as_ref());
        let (title, author, total_words, chapters) = match self.letter_book(&book) {
            Some((b, s)) => (b.title, b.author, s.words, s.chapters),
            None => (book::title_from_name(&book), String::new(), 0, 0),
        };

        let mut back = false;
        let mut switch: Option<BookTool> = None;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if crate::kit::quiet(ui, Some(crate::icons::ARROW_LEFT), "estante", p)
                .on_hover_text("Voltar à estante · Esc")
                .clicked()
            {
                back = true;
            }
            ui.label(egui::RichText::new("·").size(12.0).color(p.faint));
            let left_w = (ui.available_width() - 240.0).max(140.0);
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let title_w = (left_w * 0.68).max(70.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(title_w, 24.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&title)
                                        .font(crate::kit::serif(18.0))
                                        .color(p.text),
                                )
                                .truncate(),
                            );
                        },
                    );
                    if !author.is_empty() {
                        let author_w = (left_w - title_w - 8.0).max(30.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(author_w, 20.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&author)
                                            .font(crate::kit::medium(11.5))
                                            .color(p.faint),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                    }
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                style::save_state(ui, dirty, p);
                ui.label(
                    egui::RichText::new(format!(
                        "{} palavras · {} capítulos",
                        techne_core::scriptorium::fmt_n(total_words as i64),
                        chapters
                    ))
                    .size(11.0)
                    .color(p.faint),
                );
            });
        });
        ui.add_space(4.0);

        // The internal tool rail: compact 32 px controls that wrap in
        // controlled rows instead of clipping when the window is narrow.
        let full_w = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 4.0);
            for (i, (t, glyph, label)) in BookTool::ALL.iter().enumerate() {
                let on = *t == tool;
                let mut job = egui::text::LayoutJob::default();
                job.append(
                    glyph,
                    0.0,
                    egui::TextFormat {
                        font_id: crate::kit::icon_font(13.0),
                        color: if on { p.accent_strong } else { p.muted },
                        valign: egui::Align::Center,
                        ..Default::default()
                    },
                );
                job.append(
                    label,
                    6.0,
                    egui::TextFormat {
                        font_id: if on {
                            crate::kit::medium(12.5)
                        } else {
                            egui::FontId::proportional(12.5)
                        },
                        color: if on { p.text } else { p.muted },
                        valign: egui::Align::Center,
                        ..Default::default()
                    },
                );
                let g = ui.fonts_mut(|f| f.layout_job(job));
                let w = (g.size().x + 20.0).clamp(44.0, full_w.max(44.0));
                let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 32.0), egui::Sense::click());
                if on {
                    ui.painter().rect_filled(rect, 4.0, p.bg_active);
                    let line = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 2.0));
                    ui.painter().rect_filled(line, 1.0, p.accent_strong);
                } else if r.is_pointer_button_down_on() {
                    ui.painter().rect_filled(rect, 4.0, p.bg_active);
                } else if r.hovered() {
                    ui.painter().rect_filled(rect, 4.0, p.bg_hover);
                }
                ui.painter().galley(
                    egui::pos2(
                        rect.center().x - g.size().x / 2.0,
                        rect.center().y - g.size().y / 2.0 - 1.0,
                    ),
                    g,
                    p.text,
                );
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let r = r.on_hover_text(format!("{} · Alt+{}", label, i + 1));
                if r.clicked() {
                    switch = Some(*t);
                }
            }
        });
        crate::kit::hairline(ui, p);
        ui.add_space(8.0);

        // Keyboard: Cmd/Ctrl+S salva mesmo com o cursor num campo de texto;
        // os demais atalhos só quando nenhum campo, diálogo ou popup tem o foco.
        let modal = letter_modal_open(st);
        let popup = ui.ctx().any_popup_open();
        let save_hit = !modal
            && !popup
            && ui.input_mut(|i| {
                let cmd = i.modifiers.command || i.modifiers.ctrl;
                if cmd && i.key_pressed(egui::Key::S) {
                    let _ = i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)
                        || i.consume_key(egui::Modifiers::CTRL, egui::Key::S);
                    true
                } else {
                    false
                }
            });
        if save_hit {
            let _ = self.letter_save_workspace(st);
        }
        let blocked = modal || popup || ui.ctx().egui_wants_keyboard_input();
        if !blocked {
            let alt_tool = ui.input_mut(|i| {
                if !i.modifiers.alt || i.modifiers.command || i.modifiers.ctrl || i.modifiers.shift
                {
                    return None;
                }
                for k in 1..=8u32 {
                    let key = match k {
                        1 => egui::Key::Num1,
                        2 => egui::Key::Num2,
                        3 => egui::Key::Num3,
                        4 => egui::Key::Num4,
                        5 => egui::Key::Num5,
                        6 => egui::Key::Num6,
                        7 => egui::Key::Num7,
                        _ => egui::Key::Num8,
                    };
                    if i.consume_key(egui::Modifiers::ALT, key) {
                        return BookTool::from_index((k - 1) as usize);
                    }
                }
                None
            });
            if let Some(t) = alt_tool {
                switch = Some(t);
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                back = true;
            }
        }

        if back {
            self.letter_back_to_shelf(st);
            return;
        }
        if let Some(t) = switch {
            if !modal {
                self.letter_switch_tool(st, t);
            }
        }

        let tool = st
            .literature
            .workspace
            .as_ref()
            .map(|w| w.tool)
            .unwrap_or(BookTool::Manuscript);
        match tool {
            BookTool::Manuscript => self.manuscript_ui(st, ui),
            BookTool::Cast => self.cast_ui(st, ui),
            BookTool::Plot => self.plot_ui(st, ui),
            BookTool::World => self.world_ui(st, ui),
            BookTool::Soundtrack => self.soundtrack_ui(st, ui),
            BookTool::Cover => self.cover_ui(st, ui),
            BookTool::Layout => self.layout_ui(st, ui),
            BookTool::Export => self.letter_export_ui(st, ui),
        }
    }

    // ── manuscript (native editor) ───────────────────────────────────────────

    pub(super) fn letter_save_manuscript(&mut self, st: &mut Studio) -> bool {
        let Some(m) = st.literature.manuscript.as_ref() else {
            return true;
        };
        if !m.dirty {
            return true;
        }
        let Some(ch) = m.chapter.clone() else {
            return false;
        };
        let head = m.head.clone();
        let body = m.text.clone();
        let book = m.book.clone();
        let text = format!("{head}{body}");
        if let Err(e) = self.letter_write(&ch, &text) {
            if let Some(m) = st.literature.manuscript.as_mut() {
                // Reagenda o debounce em vez de tentar gravar a cada frame.
                m.edited = Some(std::time::Instant::now());
            }
            st.toast = Some(e);
            return false;
        }
        let words = count_words(&body);
        if let Some(m) = st.literature.manuscript.as_mut() {
            m.dirty = false;
            m.words = words;
        }
        // Keep the daily writing chart alive while writing inside the studio.
        let total = self.letter_book(&book).map(|(_, s)| s.words as i64);
        if let (Some(total), Some(sc)) = (total, self.sc.as_mut()) {
            sc.settings.record(&book, total);
        }
        true
    }

    pub(super) fn letter_select_chapter(&mut self, st: &mut Studio, path: String) {
        if !self.letter_save_manuscript(st) {
            return;
        }
        let raw = match self
            .vault
            .as_ref()
            .and_then(|v| std::fs::read_to_string(v.root.join(&path)).ok())
        {
            Some(raw) => raw,
            None => {
                st.toast = Some(format!("Não foi possível ler o capítulo {path}."));
                return;
            }
        };
        let (head, text) = split_body(&raw);
        let words = count_words(&text);
        if let Some(m) = st.literature.manuscript.as_mut() {
            m.chapter = Some(path);
            m.head = head;
            m.text = text;
            m.words = words;
            m.dirty = false;
            m.edited = None;
        }
    }

    fn manuscript_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let due = st.literature.manuscript.as_ref().is_some_and(|m| {
            m.dirty
                && m.edited
                    .map(|t| t.elapsed() >= std::time::Duration::from_millis(700))
                    .unwrap_or(false)
        });
        if due {
            self.letter_save_manuscript(st);
        }
        if st.literature.manuscript.as_ref().is_some_and(|m| m.dirty) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(300));
        }

        let Some((book, current)) = st
            .literature
            .manuscript
            .as_ref()
            .map(|m| (m.book.clone(), m.chapter.clone()))
        else {
            return;
        };
        let mut text = st
            .literature
            .manuscript
            .as_ref()
            .map(|m| m.text.clone())
            .unwrap_or_default();
        let chapters = match self.letter_chapters(&book) {
            Some((_, chs)) => chs,
            None => Vec::new(),
        };
        let show_index = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.show_index);
        let cur_info = current
            .as_ref()
            .and_then(|p| chapters.iter().find(|c| &c.path == p))
            .cloned();
        let chap_title = cur_info
            .as_ref()
            .map(|c| {
                if c.title.is_empty() {
                    book::title_from_name(&c.path)
                } else {
                    c.title.clone()
                }
            })
            .unwrap_or_else(|| "Sem capítulo".into());

        let mut toggle_index = false;
        let mut select: Option<String> = None;
        let mut new_chapter = false;
        let mut changed = false;

        let chap_pos = current
            .as_ref()
            .and_then(|p| chapters.iter().position(|c| &c.path == p));
        if !show_index {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if crate::kit::button(
                    ui,
                    Some(crate::icons::PANEL_LEFT),
                    "capítulos",
                    p,
                )
                .on_hover_text("Mostrar os capítulos")
                .clicked()
                {
                    toggle_index = true;
                }
                if let Some(pos) = chap_pos {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "capítulo {} de {}",
                                pos + 1,
                                chapters.len()
                            ))
                            .size(11.0)
                            .color(p.faint),
                        );
                    });
                }
            });
            ui.add_space(8.0);
        }

        let avail_h = ui.available_height().max(140.0);
        ui.horizontal_top(|ui| {
            if show_index {
                let side_w = 228.0f32.min((ui.available_width() * 0.34).max(160.0));
                ui.allocate_ui_with_layout(
                    egui::vec2(side_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(side_w);
                        ui.set_height(avail_h);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            crate::kit::eyebrow(ui, "capítulos", p);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if crate::kit::icon_button_sized(
                                        ui,
                                        crate::icons::PANEL_LEFT,
                                        "Esconder capítulos",
                                        false,
                                        p,
                                        28.0,
                                        13.0,
                                    )
                                    .clicked()
                                    {
                                        toggle_index = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                        let scroll_h = (ui.available_height() - 36.0).max(60.0);
                        egui::ScrollArea::vertical()
                            .id_salt("letter-chapters")
                            .auto_shrink([false, false])
                            .max_height(scroll_h)
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for c in &chapters {
                                    let is = current.as_deref() == Some(c.path.as_str());
                                    let name = if c.title.is_empty() {
                                        book::title_from_name(&c.path)
                                    } else {
                                        c.title.clone()
                                    };
                                    let label = format!(
                                        "{}{}{}",
                                        if c.numbered { "" } else { "· " },
                                        name,
                                        if c.part.is_empty() {
                                            String::new()
                                        } else {
                                            format!("  ·  {}", c.part)
                                        }
                                    );
                                    let mut row = crate::kit::Row::new(&label)
                                        .icon(crate::icons::FILE_TEXT)
                                        .selected(is);
                                    row.height = 32.0;
                                    if row.show(ui, p).clicked() {
                                        select = Some(c.path.clone());
                                    }
                                }
                            });
                        ui.add_space(4.0);
                        if crate::kit::quiet(ui, Some(crate::icons::PLUS), "capítulo", p).clicked()
                        {
                            new_chapter = true;
                        }
                    },
                );
                let r = ui.available_rect_before_wrap();
                ui.painter().vline(
                    r.left() - 8.0,
                    r.y_range(),
                    egui::Stroke::new(1.0_f32, p.border),
                );
                ui.add_space(18.0);
            }

            let editor_w = ui.available_width().max(200.0);
            ui.allocate_ui_with_layout(
                egui::vec2(editor_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_height(avail_h);
                    if current.is_none() {
                        style::empty_state(
                            ui,
                            crate::icons::FEATHER,
                            "Nenhum capítulo ainda",
                            "Crie o primeiro capítulo para começar a escrever.",
                            p,
                            |ui| {
                                if crate::kit::primary_icon(ui, crate::icons::PLUS, "Criar capítulo", p)
                                    .clicked()
                                {
                                    new_chapter = true;
                                }
                            },
                        );
                        return;
                    }
                    let body_h = ui.available_height().max(80.0);
                    egui::ScrollArea::vertical()
                        .id_salt("letter-editor")
                        .auto_shrink([false, false])
                        .max_height(body_h)
                        .show(ui, |ui| {
                            let avail_w = ui.available_width();
                            let w = avail_w.min(640.0);
                            let pad = ((avail_w - w) / 2.0).max(0.0);
                            ui.add_space(8.0);
                            ui.horizontal_top(|ui| {
                                ui.add_space(pad);
                                ui.vertical(|ui| {
                                    ui.set_width(w);
                                    if let Some(c) = &cur_info {
                                        if !c.part.is_empty() {
                                            crate::kit::eyebrow(ui, &c.part, p);
                                            ui.add_space(4.0);
                                        }
                                    }
                                    ui.label(
                                        egui::RichText::new(&chap_title)
                                            .font(crate::kit::serif(27.0))
                                            .color(p.text),
                                    );
                                    ui.add_space(8.0);
                                    let (rule, _) = ui.allocate_exact_size(
                                        egui::vec2(36.0, 2.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(rule, 1.0, p.accent_strong);
                                    ui.add_space(16.0);
                                    let resp = ui.add(
                                        egui::TextEdit::multiline(&mut text)
                                            .font(crate::kit::serif(18.0))
                                            .text_color(p.text)
                                            .desired_width(w)
                                            .desired_rows(24)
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
                                    ui.add_space(64.0);
                                });
                            });
                        });
                },
            );
        });

        if changed {
            let words = count_words(&text);
            if let Some(m) = st.literature.manuscript.as_mut() {
                m.text = text;
                m.dirty = true;
                m.words = words;
                m.edited = Some(std::time::Instant::now());
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(300));
        }
        if toggle_index {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.show_index = !ws.show_index;
            }
        }
        if let Some(path) = select {
            self.letter_select_chapter(st, path);
        }
        if new_chapter {
            st.literature.dialog = Some(Dialog::NewChapter(NewChapterForm::new(&book)));
        }
    }

    // ── native dialogs ───────────────────────────────────────────────────────

    fn letter_dialogs(&mut self, st: &mut Studio, ctx: &egui::Context) {
        let Some(mut dialog) = st.literature.dialog.take() else {
            return;
        };
        let p = self.palette;
        let mut confirm = false;
        let mut cancel = false;
        crate::kit::scrim(ctx, p);
        let title = match &dialog {
            Dialog::NewBook(_) => "novo livro",
            Dialog::NewChapter(_) => "novo capítulo",
            Dialog::NewCharacter(_) => "novo personagem",
        };
        egui::Window::new("letter-dialog")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(match &dialog {
                    Dialog::NewBook(_) => 480.0,
                    _ => 400.0,
                });
                ui.label(
                    egui::RichText::new(title)
                        .font(crate::kit::serif(22.0))
                        .color(p.text),
                );
                ui.add_space(8.0);
                let has_area = matches!(&dialog, Dialog::NewBook(_));
                match &mut dialog {
                    Dialog::NewBook(f) => {
                        egui::ScrollArea::vertical()
                            .max_height(430.0)
                            .show(ui, |ui| {
                                field(ui, "Título", &mut f.title, p);
                                field(ui, "Subtítulo", &mut f.subtitle, p);
                                field(ui, "Autor", &mut f.author, p);
                                ui.columns(2, |cols| {
                                    field(&mut cols[0], "Série", &mut f.series, p);
                                    field(&mut cols[1], "Volume", &mut f.volume, p);
                                });
                                ui.columns(2, |cols| {
                                    field(&mut cols[0], "Gênero", &mut f.genre, p);
                                    field(&mut cols[1], "Meta de palavras", &mut f.goal, p);
                                });
                                ui.columns(2, |cols| {
                                    field(&mut cols[0], "Prazo (AAAA-MM-DD)", &mut f.deadline, p);
                                    field(&mut cols[1], "Pasta", &mut f.folder, p);
                                });
                                ui.label(egui::RichText::new("Sinopse").size(11.5).color(p.muted));
                                ui.add(
                                    egui::TextEdit::multiline(&mut f.synopsis)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(3)
                                        .margin(egui::Margin::symmetric(8, 6)),
                                );
                                if let Some(e) = &f.error {
                                    ui.add_space(6.0);
                                    ui.label(egui::RichText::new(e).size(11.5).color(p.error));
                                }
                            });
                    }
                    Dialog::NewChapter(f) => {
                        let book_title = self
                            .letter_book(&f.book)
                            .map(|(b, _)| b.title)
                            .unwrap_or_else(|| book::title_from_name(&f.book));
                        ui.label(egui::RichText::new(book_title).size(11.5).color(p.faint));
                        field(ui, "Título (vazio = Capítulo N)", &mut f.title, p);
                        field(ui, "Parte / arco (opcional)", &mut f.part, p);
                        ui.label(egui::RichText::new("Tipo").size(11.5).color(p.muted));
                        let cur = book::CHAPTER_TYPES
                            .get(f.tipo)
                            .map(|x| x.1)
                            .unwrap_or("Capítulo");
                        egui::ComboBox::from_id_salt("letter-chapter-tipo")
                            .width(ui.available_width())
                            .selected_text(cur)
                            .show_ui(ui, |ui| {
                                for (i, (_, label)) in book::CHAPTER_TYPES.iter().enumerate() {
                                    ui.selectable_value(&mut f.tipo, i, *label);
                                }
                            });
                        if let Some(e) = &f.error {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(e).size(11.5).color(p.error));
                        }
                    }
                    Dialog::NewCharacter(f) => {
                        let book_title = self
                            .letter_book(&f.book)
                            .map(|(b, _)| b.title)
                            .unwrap_or_else(|| book::title_from_name(&f.book));
                        ui.label(egui::RichText::new(book_title).size(11.5).color(p.faint));
                        field(ui, "Nome", &mut f.name, p);
                        ui.label(
                            egui::RichText::new(
                                "A ficha copia automaticamente o modelo de personagem do livro.",
                            )
                            .size(11.0)
                            .color(p.faint),
                        );
                        if let Some(e) = &f.error {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(e).size(11.5).color(p.error));
                        }
                    }
                }
                ui.add_space(12.0);
                let popup = ui.ctx().any_popup_open();
                let (esc, enter) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::Escape),
                        i.key_pressed(egui::Key::Enter)
                            && (i.modifiers.command || (!has_area && !i.modifiers.shift)),
                    )
                });
                if esc && !popup {
                    cancel = true;
                } else if enter && !popup {
                    confirm = true;
                }
                ui.horizontal(|ui| {
                    let submit = match &dialog {
                        Dialog::NewBook(_) => "Criar livro",
                        Dialog::NewChapter(_) => "Criar capítulo",
                        Dialog::NewCharacter(_) => "Criar personagem",
                    };
                    if crate::kit::primary(ui, submit, p).clicked() {
                        confirm = true;
                    }
                    if crate::kit::quiet(ui, None, "cancelar", p).clicked() {
                        cancel = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(if has_area {
                                "esc cancelar · ⌘↵ criar"
                            } else {
                                "esc cancelar · ↵ criar"
                            })
                            .size(9.5)
                            .color(p.faint),
                        );
                    });
                });
            });
        if cancel {
            return;
        }
        if !confirm {
            st.literature.dialog = Some(dialog);
            return;
        }
        match dialog {
            Dialog::NewBook(mut f) => match self.letter_create_book(&f) {
                Ok(paths) => {
                    if let Some(book) = paths.first() {
                        self.letter_open_book(st, book, BookTool::Manuscript, false);
                        st.toast = Some(format!("Livro criado em {}", crate::vault::parent(book)));
                    }
                }
                Err(e) => {
                    f.error = Some(e);
                    st.literature.dialog = Some(Dialog::NewBook(f));
                }
            },
            Dialog::NewChapter(mut f) => {
                let tipo = book::CHAPTER_TYPES
                    .get(f.tipo)
                    .map(|x| x.0)
                    .unwrap_or("capitulo");
                match self.letter_create_chapter(&f.book, &f.title, &f.part, tipo) {
                    Ok(path) => {
                        let same = st
                            .literature
                            .workspace
                            .as_ref()
                            .is_some_and(|w| w.book == f.book);
                        if same {
                            if self.letter_save_workspace(st) {
                                if let Some(ws) = st.literature.workspace.as_mut() {
                                    ws.tool = BookTool::Manuscript;
                                }
                                self.letter_select_chapter(st, path);
                                st.toast = Some("Capítulo criado.".into());
                            }
                        } else {
                            self.letter_open_book(st, &f.book, BookTool::Manuscript, false);
                            if st
                                .literature
                                .workspace
                                .as_ref()
                                .is_some_and(|w| w.book == f.book)
                            {
                                self.letter_select_chapter(st, path);
                                st.toast = Some("Capítulo criado.".into());
                            }
                        }
                    }
                    Err(e) => {
                        f.error = Some(e);
                        st.literature.dialog = Some(Dialog::NewChapter(f));
                    }
                }
            }
            Dialog::NewCharacter(mut f) => match self.letter_create_character(&f.book, &f.name) {
                Ok(path) => {
                    let same = st
                        .literature
                        .workspace
                        .as_ref()
                        .is_some_and(|w| w.book == f.book);
                    if same {
                        if self.letter_save_workspace(st) {
                            if let Some(ws) = st.literature.workspace.as_mut() {
                                ws.tool = BookTool::Cast;
                            }
                            self.letter_cast_select(st, &path);
                            st.toast = Some("Personagem criado.".into());
                        }
                    } else {
                        self.letter_open_book(st, &f.book, BookTool::Cast, false);
                        if st
                            .literature
                            .workspace
                            .as_ref()
                            .is_some_and(|w| w.book == f.book)
                        {
                            self.letter_cast_select(st, &path);
                            st.toast = Some("Personagem criado.".into());
                        }
                    }
                }
                Err(e) => {
                    f.error = Some(e);
                    st.literature.dialog = Some(Dialog::NewCharacter(f));
                }
            },
        }
    }
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String, p: crate::theme::Palette) {
    ui.label(egui::RichText::new(label).size(11.5).color(p.muted));
    ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(8, 6)),
    );
    ui.add_space(6.0);
}

/// Separa o frontmatter do corpo: a tela de escrita edita só o corpo e devolve
/// o cabeçalho intacto ao salvar.
fn letter_modal_open(st: &Studio) -> bool {
    st.literature.dialog.is_some()
        || st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.world.has_dialog())
}

pub(super) fn split_body(text: &str) -> (String, String) {
    let body = techne_core::scriptorium::strip_frontmatter(text);
    let mut cut = text.len().saturating_sub(body.len());
    if cut > 0 {
        let bytes = text.as_bytes();
        while cut < bytes.len() && (bytes[cut] == b'\n' || bytes[cut] == b'\r') {
            cut += 1;
        }
    }
    (text[..cut].to_string(), text[cut..].to_string())
}

/// Caminho relativo seguro dentro do cofre (sem absoluto, `..` ou prefixo de
/// disco). Usado por fontes do mundo, trilha e importações para nunca ler ou
/// gravar fora da raiz.
pub(super) fn letter_safe_rel(raw: &str) -> Option<String> {
    let raw = raw.trim().replace('\\', "/");
    if raw.is_empty() || raw.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for p in raw.split('/') {
        match p {
            "" | "." => continue,
            ".." => return None,
            p if p.contains(':') => return None,
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

#[cfg(test)]
mod nao_fecha {
    use super::*;
    use eframe::egui;
    use std::path::Path;
    use techne_core::dataview::index::Index;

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

    fn fixture() -> (tempfile::TempDir, std::path::PathBuf, String) {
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
        (d, root, book)
    }

    struct Bench {
        app: App,
        st: Studio,
        ctx: egui::Context,
        _dir: tempfile::TempDir,
        root: std::path::PathBuf,
        book: String,
    }

    fn bench() -> Bench {
        let (dir, root, book) = fixture();
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        let mut vault = crate::vault::Vault::open(&root, ctx.clone());
        *vault.index.write().unwrap() = Index::build(&root);
        vault.rescan();
        app.vault = Some(vault);
        app.sc = Some(crate::sc::Sc::load(&techne_core::vault::config_dir(&root)));
        let mut st = Studio::default();
        st.kind = Kind::Literature;
        Bench {
            app,
            st,
            ctx,
            _dir: dir,
            root,
            book,
        }
    }

    fn frame(b: &mut Bench) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let ctx = b.ctx.clone();
        let _ = crate::testutil::run_ui(&ctx, input, |ui| {
            let _ = b.app.literature_ui(&mut b.st, ui);
        });
    }

    #[test]
    fn a_estante_nativa_desenha_e_seleciona_o_livro_do_cofre() {
        let mut b = bench();
        frame(&mut b);
        frame(&mut b);
        assert_eq!(
            b.st.literature.library.selected.as_deref(),
            Some(b.book.as_str())
        );
        assert!(b.st.literature.workspace.is_none());
        assert!(b.app.tabs.is_empty());
        assert_eq!(b.st.kind, Kind::Literature);
        assert!(b.st.literature.dialog.is_none());
    }

    #[test]
    fn abrir_o_livro_e_cada_ferramenta_fica_no_estudio_sem_criar_aba() {
        let mut b = bench();
        let book = b.book.clone();
        b.app
            .letter_open_book(&mut b.st, &book, BookTool::Manuscript, false);
        assert_eq!(b.st.kind, Kind::Literature);
        assert!(b.st.literature.manuscript.is_some());
        for tool in [
            BookTool::Manuscript,
            BookTool::Cast,
            BookTool::Plot,
            BookTool::World,
            BookTool::Soundtrack,
            BookTool::Cover,
            BookTool::Layout,
            BookTool::Export,
        ] {
            b.app.letter_switch_tool(&mut b.st, tool);
            assert_eq!(
                b.st.literature.workspace.as_ref().map(|w| w.tool),
                Some(tool)
            );
            frame(&mut b);
            frame(&mut b);
            assert_eq!(b.st.kind, Kind::Literature, "ferramenta {tool:?}");
            assert!(
                b.app.tabs.is_empty(),
                "ferramenta {tool:?} não pode abrir aba de nota"
            );
            assert!(
                b.st.literature.manuscript.is_some(),
                "o livro continua aberto em {tool:?}"
            );
        }
        assert!(b.app.tabs.is_empty());
    }

    #[test]
    fn editar_o_manuscrito_e_criar_capitulo_e_personagem_persistem_no_cofre() {
        let mut b = bench();
        let book = b.book.clone();
        let root = b.root.clone();
        b.app
            .letter_open_book(&mut b.st, &book, BookTool::Manuscript, false);
        frame(&mut b);
        let chapter = {
            let m = b.st.literature.manuscript.as_mut().unwrap();
            m.text = "Era uma vez uma torre de vidro.\n".into();
            m.dirty = true;
            m.edited = Some(std::time::Instant::now());
            m.chapter.clone().unwrap()
        };
        b.app.letter_save_manuscript(&mut b.st);
        let on_disk = std::fs::read_to_string(root.join(&chapter)).unwrap();
        assert!(on_disk.contains("Era uma vez uma torre de vidro."));
        assert!(on_disk.starts_with("---\nscriptorium: capitulo"));

        let new_ch = b
            .app
            .letter_create_chapter(&book, "A queda", "Ato I", "capitulo")
            .unwrap();
        assert!(root.join(&new_ch).is_file());
        let ch_text = std::fs::read_to_string(root.join(&new_ch)).unwrap();
        assert!(ch_text.contains("titulo: A queda"));
        assert!(ch_text.contains("parte: Ato I"));
        assert!(b
            .app
            .vault
            .as_ref()
            .unwrap()
            .index
            .read()
            .unwrap()
            .page(&new_ch)
            .is_some());

        let char_path = b.app.letter_create_character(&book, "Ana").unwrap();
        assert!(root.join(&char_path).is_file());
        let char_text = std::fs::read_to_string(root.join(&char_path)).unwrap();
        assert!(char_text.contains("scriptorium: personagem"));
        assert!(char_text.contains("Ana"));
        assert!(b
            .app
            .vault
            .as_ref()
            .unwrap()
            .index
            .read()
            .unwrap()
            .page(&char_path)
            .is_some());
        assert!(b.app.tabs.is_empty());
        assert_eq!(b.st.kind, Kind::Literature);
    }

    #[test]
    fn o_estudio_nao_chama_o_ateliet_nem_a_simulacao_antiga() {
        let files = [
            include_str!("literature.rs"),
            include_str!("literature/style.rs"),
            include_str!("literature/shelf.rs"),
            include_str!("literature/cast.rs"),
            include_str!("literature/plot.rs"),
            include_str!("literature/world.rs"),
            include_str!("literature/soundtrack.rs"),
            include_str!("literature/cover.rs"),
            include_str!("literature/layout.rs"),
            include_str!("literature/export.rs"),
        ];
        let door = ["abrir", "no", "ateliet"].join(" ");
        let launch = ["bridge", ".", "launch"].concat();
        let view = ["Action", "::", "View"].concat();
        let legacy_call = ["sc", "_apply"].concat();
        let sim = ["simu", "lando"].concat();
        for src in files {
            assert!(!src.contains(&door), "porta do ateliet no letter studio");
            assert!(!src.contains(&launch), "ponte do ateliet no letter studio");
            assert!(!src.contains(&view), "vista antiga no letter studio");
            assert!(!src.contains(&legacy_call), "ação antiga no letter studio");
            assert!(
                !src.to_lowercase().contains(&sim),
                "tela antiga no letter studio"
            );
        }
        assert!(Path::new(".").exists());
    }
}
