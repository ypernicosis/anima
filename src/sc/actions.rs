//! What the Scriptorium views ask for, carried out by the app.

use super::Action;
use crate::app::{App, Mode};
use crate::form::{Field, Form, Purpose};
use ateliet_core::scriptorium::book::{self, CHAPTER_TYPES};
use ateliet_core::scriptorium::{safe_name, set_frontmatter};
use serde_json::{json, Value as Json};
use std::collections::HashMap;

impl App {
    /// Change a note's text: in its tab when it is open, else on disk.
    pub fn edit_file(&mut self, path: &str, f: impl FnOnce(&str) -> String) {
        let mut window = None;
        if let Some(i) = self.tabs.iter().position(|t| t.path == path && t.view.is_none()) {
            let t = &mut self.tabs[i];
            t.text = f(&t.text);
            t.live.close();
            self.save_tab(i);
        } else if let Some(w) = self.windows.iter_mut().find(|w| w.tab.as_ref().is_some_and(|t| t.path == path && t.view.is_none())) {
            let t = w.tab.as_mut().unwrap();
            t.text = f(&t.text);
            t.live.close();
            window = Some(w.key);
        } else if let Some(v) = &self.vault {
            match std::fs::read_to_string(v.abs(path)) {
                Ok(text) => {
                    if let Err(e) = v.write(path, &f(&text)) {
                        self.toast(format!("Não foi possível salvar {path}: {e}"));
                    }
                }
                Err(e) => self.toast(format!("Não foi possível ler {path}: {e}")),
            }
        }
        if let Some(key) = window {
            self.save_window_tab(key);
        }
        if let Some(v) = &self.vault {
            v.index.write().unwrap().update(&[path.to_string()]);
        }
    }

    fn set_fm(&mut self, path: &str, key: &str, value: Option<Json>) {
        self.edit_file(path, |t| set_frontmatter(t, key, value.as_ref()));
    }

    /// The chapter's title (`titulo`) and its file name, kept together; the
    /// Enredo follows the rename.
    fn retitle_chapter(&mut self, path: &str, title: &str) {
        let t = title.trim();
        if t.is_empty() {
            return;
        }
        self.set_fm(path, "titulo", Some(json!(t)));
        let name = crate::vault::basename(path).to_string();
        let num: String = name.chars().take_while(|c| c.is_ascii_digit()).collect();
        let new = format!("{}{}", if num.is_empty() { String::new() } else { format!("{num} — ") }, safe_name(t));
        if new != name {
            self.rename(path, &new);
        }
    }

    fn written(&mut self, paths: &[String]) {
        if let Some(v) = &self.vault {
            v.index.write().unwrap().update(paths);
        }
        if let Some(v) = self.vault.as_mut() {
            v.rescan();
        }
    }

    pub fn open_view(&mut self, view: &str, book: Option<String>) {
        self.tracker_mode = false;
        if let (Some(b), Some(sc)) = (&book, self.sc.as_mut()) {
            sc.settings.set("ultimoLivro", json!(b));
        }
        match view {
            "binder" => {
                self.right_open = true;
                self.right_tab = crate::app::RightTab::Manuscript;
                self.binder.book = book;
            }
            "cast" | "enredo" | "mundo" | "trilha" | "layout" | "capa" => {
                if let Some(b) = book {
                    self.open(&format!("scriptorium:{view}:{b}"), true);
                }
            }
            "mapas" => {
                if let Some(b) = book {
                    self.open(&format!("scriptorium:mundo:{b}"), true);
                    if let Some(crate::sc::View::Mundo(m)) = self.tabs.get_mut(self.active).and_then(|t| t.view.as_mut()) {
                        m.aba = crate::sc::mundo_ui::Aba::Mapas;
                    }
                }
            }
            _ => self.open(&format!("scriptorium:{view}"), true),
        }
    }

    pub fn current_book(&mut self) -> Option<book::Book> {
        let active = self.active_path();
        let v = self.vault.as_ref()?;
        let ix = v.index.read().unwrap();
        self.sc.as_mut()?.current_book(&ix, active.as_deref())
    }

    pub fn new_book_form(&mut self) {
        let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
        let folder = self.sc.as_ref().map(|s| s.settings.books_folder()).unwrap_or_else(|| "Livros".into());
        self.form = Some(Form::new(
            "Novo livro",
            Purpose::NewBook,
            "Criar",
            vec![
                Field::text("titulo", "Título", "").hint(""),
                Field::text("subtitulo", "Subtítulo", ""),
                Field::text("autor", "Autor", &author),
                Field::text("serie", "Série (opcional)", ""),
                Field::text("volume", "Volume", ""),
                Field::text("genero", "Gênero", ""),
                Field::text("meta", "Meta de palavras", "80000"),
                Field::text("prazo", "Prazo (AAAA-MM-DD)", ""),
                Field::area("sinopse", "Sinopse", ""),
                Field::text("pasta", "Pasta", &folder),
            ],
        ));
    }

    fn chapter_form(&mut self, book: &str) {
        let parts: Vec<String> = {
            let Some(v) = &self.vault else { return };
            let ix = v.index.read().unwrap();
            let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
            match book::book_by_path(&ix, book, &author) {
                Some(b) => book::chapters(&ix, &b).into_iter().map(|c| c.part).filter(|p| !p.is_empty()).collect(),
                None => return,
            }
        };
        self.form = Some(Form::new(
            "Novo capítulo",
            Purpose::NewChapter { book: book.to_string() },
            "Criar",
            vec![
                Field::text("titulo", "Título", ""),
                Field::text("parte", "Parte / arco (opcional)", parts.last().map(String::as_str).unwrap_or("")),
                Field::select("tipo", "Tipo", "capitulo", &CHAPTER_TYPES),
            ],
        ));
    }

    pub fn sc_apply(&mut self, a: Action) {
        match a {
            Action::Open(p, new_tab) => self.open(&p, new_tab),
            Action::NewBook => self.new_book_form(),
            Action::NewChapter(b) => self.chapter_form(&b),
            Action::NewCharacter(b) => self.form = Some(Form::new("Novo personagem", Purpose::NewCharacter { book: b }, "Criar", vec![Field::text("nome", "Nome", "")])),
            Action::View(v, b) => self.open_view(&v, b),
            Action::SelectBook(b) => {
                if let Some(sc) = self.sc.as_mut() {
                    sc.settings.set("ultimoLivro", json!(b));
                }
            }
            Action::SetFm(p, k, v) => self.set_fm(&p, &k, v),
            Action::Reorder(files) => {
                for (i, f) in files.iter().enumerate() {
                    let n = i as i64 + 1;
                    let current = self.vault.as_ref().and_then(|v| v.index.read().unwrap().page(f).and_then(|p| p.yaml.get("ordem").and_then(|o| o.as_f64())));
                    if current != Some(n as f64) {
                        self.set_fm(f, "ordem", Some(json!(n)));
                    }
                }
            }
            Action::RetitleChapter(p, title) => self.retitle_chapter(&p, &title),
            Action::RenameChapter(p, title) => self.form = Some(Form::new("Renomear capítulo", Purpose::RenameChapter { path: p }, "Salvar", vec![Field::text("t", "Título", &title)])),
            Action::ChapterPart(p, part) => self.form = Some(Form::new("Parte / arco", Purpose::ChapterPart { path: p }, "Salvar", vec![Field::text("p", "Nome da parte (vazio para nenhuma)", &part)])),
            Action::Trash(p) => {
                let name = crate::vault::basename(&p).to_string();
                self.form = Some(Form::new("Mover capítulo para a lixeira?", Purpose::ConfirmTrash { path: p }, "Mover", vec![]).with_note(&format!("\"{name}\" vai para a lixeira (pode ser recuperado).")));
            }
            Action::Continue(b) => self.continue_book(&b),
            Action::Export(b) => self.open_export(&b),
            Action::Pick(p) => self.picker = Some(*p),
            Action::SaveComposition(path) => {
                if let Some(i) = self.tabs.iter().position(|tab| tab.path == path) {
                    match self.save_composition(i) {
                        Ok(()) => self.toast("Composição salva."),
                        Err(e) => self.toast(format!("Não foi possível salvar a composição: {e}")),
                    }
                }
            }
            Action::Saved(p) => {
                if let Some(v) = &self.vault {
                    v.index.write().unwrap().update(&[p]);
                }
            }
            Action::Rename(p, name) => {
                self.save_all();
                self.rename(&p, &name);
                let to = format!("{}{name}.md", p.rsplit_once('/').map(|(d, _)| format!("{d}/")).unwrap_or_default());
                if let Some(t) = self.tabs.iter_mut().chain(self.windows.iter_mut().filter_map(|w| w.tab.as_mut())).find(|t| t.path == to) {
                    if let Some(crate::sc::View::Sheet(s)) = t.view.as_mut() {
                        s.moved(&to);
                    }
                }
            }
            Action::AsMarkdown(p) => {
                self.save_all();
                if let Some(i) = self.tabs.iter().position(|t| t.path == p) {
                    let text = self.vault.as_ref().and_then(|v| std::fs::read_to_string(v.abs(&p)).ok()).unwrap_or_default();
                    let t = &mut self.tabs[i];
                    t.view = None;
                    t.text = text.clone();
                    t.saved = text;
                    t.mode = Mode::Edit;
                }
            }
            Action::CharacterModel(b) => {
                let made = {
                    let Some(v) = self.vault.as_ref() else { return };
                    let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
                    let ix = v.index.read().unwrap();
                    match book::book_by_path(&ix, &b, &author) {
                        Some(bk) => book::ensure_character_model(&v.root, &ix, &bk),
                        None => Err("livro não encontrado".into()),
                    }
                };
                match made {
                    Ok((path, created)) => {
                        if created {
                            self.written(std::slice::from_ref(&path));
                        }
                        self.open(&path, true);
                    }
                    Err(e) => self.toast(format!("Não foi possível abrir o modelo de ficha: {e}")),
                }
            }
            Action::ApplyCharacterModel(b) => {
                let n = self.vault.as_ref().and_then(|v| {
                    let ix = v.index.read().unwrap();
                    let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
                    book::book_by_path(&ix, &b, &author).map(|bk| book::characters(&ix, &bk).len())
                });
                let n = n.unwrap_or(0);
                self.form = Some(Form::new("Aplicar o modelo às fichas?", Purpose::ApplyCharacterModel { book: b }, "Aplicar", vec![]).with_note(&format!("{n} {} recebe{} as propriedades, listas e seções do modelo que faltarem. Nada do que já está escrito é apagado ou mudado.", if n == 1 { "ficha" } else { "fichas" }, if n == 1 { "" } else { "m" })));
            }
            Action::CreateSheetFor { sheet, list, idx, name } => {
                let made = {
                    let (Some(v), Some(sc)) = (self.vault.as_ref(), self.sc.as_ref()) else { return };
                    let ix = v.index.read().unwrap();
                    book::book_for(&ix, &sheet, &sc.author()).map(|b| book::create_character(&v.root, &ix, &b, &name))
                };
                match made {
                    Some(Ok(path)) => {
                        self.written(std::slice::from_ref(&path));
                        let base = path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".md").to_string();
                        if let Some(crate::sc::View::Sheet(s)) = self.tabs.iter_mut().chain(self.windows.iter_mut().filter_map(|w| w.tab.as_mut())).find(|t| t.path == sheet).and_then(|t| t.view.as_mut()) {
                            let mut l = s.sheet.list(&list);
                            if idx < l.len() {
                                l[idx] = json!(format!("[[{base}]]"));
                            }
                            s.sheet.fm.insert(list, Json::Array(l));
                            s.changed();
                        }
                        self.open(&path, true);
                    }
                    Some(Err(e)) => self.toast(format!("Não foi possível criar a ficha: {e}")),
                    None => self.toast("Esta ficha não pertence a um livro."),
                }
            }
            Action::Toast(t) => self.toast(t),
            Action::NewStoryboard(kind) => {
                self.images_mode = false;
                if kind == "canvas" {
                    self.new_board("canvas");
                } else {
                    let mut d = crate::board_ui::NewBoard::new();
                    d.o = ateliet_core::board::pages::KindOptions::defaults(&kind);
                    self.new_board_dlg = Some(d);
                }
            }
            Action::Music(cmd) => {
                let (Some(v), Some(sc)) = (&self.vault, &self.sc) else { return };
                let ix = v.index.read().unwrap();
                let resolve = |t: &str, s: &str| v.resolve(t, s);
                self.music.run(cmd, &v.root, &ix, &sc.author(), &resolve);
            }
            Action::OpenLink(t, source, nt) => {
                let target = self.vault.as_ref().and_then(|v| v.resolve(t.split('#').next().unwrap_or(&t), &source));
                match target {
                    Some(p) => self.open(&p, nt),
                    None => self.open_link(&t, nt),
                }
            }
        }
    }

    /// Open the chapter written last, cursor at its end, with the manuscript panel.
    pub fn continue_book(&mut self, b: &str) {
        let target = {
            let (Some(v), Some(sc)) = (self.vault.as_ref(), self.sc.as_mut()) else { return };
            let ix = v.index.read().unwrap();
            let author = sc.author();
            let Some(book) = book::book_by_path(&ix, b, &author) else { return };
            sc.settings.set("ultimoLivro", json!(b));
            let st = sc.stats(&ix, &book);
            st.last_edited.clone().or_else(|| st.per.first().map(|c| c.info.path.clone())).unwrap_or_else(|| b.to_string())
        };
        self.open(&target, false);
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.mode = Mode::Edit;
            t.cursor = t.text.chars().count();
        }
        self.open_view("binder", Some(b.to_string()));
    }

    /// Today's words (for sprints and the daily goal).
    fn words_today(&self) -> i64 {
        self.sc.as_ref().map(|s| s.settings.today_words(None)).unwrap_or(0)
    }

    pub fn toggle_focus(&mut self) {
        if self.focus.take().is_some() {
            (self.left_open, self.right_open) = self.focus_restore;
            crate::sc::focus::DIM.with(|d| d.set(false));
            crate::sc::focus::TYPEWRITER.with(|d| d.set(false));
            crate::sc::focus::ON.with(|d| d.set(false));
            return;
        }
        self.tracker_mode = false;
        self.images_mode = false;
        self.journal_mode = false;
        self.focus_restore = (self.left_open, self.right_open);
        self.focus = Some(crate::sc::focus::Focus::new());
        crate::sc::focus::ON.with(|d| d.set(true));
    }

    pub fn focus_hud(&mut self, ctx: &eframe::egui::Context) {
        let p = self.palette;
        let (dim, tw, goal) = match self.sc.as_ref() {
            Some(sc) => (sc.settings.data["esmaecer"].as_bool().unwrap_or(false), sc.settings.data["maquinaDeEscrever"].as_bool().unwrap_or(true), sc.settings.daily_goal()),
            None => (false, true, 0),
        };
        crate::sc::focus::DIM.with(|d| d.set(dim));
        crate::sc::focus::TYPEWRITER.with(|d| d.set(tw));
        let active = self.tabs.get(self.active).filter(|t| t.view.is_none() && t.board.is_none() && t.quadro.is_none()).map(|t| (t.path.clone(), t.words(ctx) as i64));
        let is_chapter = active.as_ref().is_some_and(|(p, _)| self.vault.as_ref().is_some_and(|v| ateliet_core::scriptorium::book::is_chapter(&v.index.read().unwrap(), p)));
        let tabs: Vec<(String, i64)> = self.tabs.iter().map(|t| (t.path.clone(), t.words(ctx) as i64)).collect();
        let root = self.vault.as_ref().map(|v| v.root.clone());
        let today = self.words_today();
        let words_now = today;
        let Some(f) = self.focus.as_mut() else { return };
        if let Some((path, w)) = &active {
            f.see(path, *w);
        }
        let live = |path: &str| -> Option<i64> {
            tabs.iter().find(|(p, _)| p == path).map(|(_, w)| *w).or_else(|| root.as_ref().and_then(|r| std::fs::read_to_string(r.join(path)).ok()).map(|t| ateliet_core::scriptorium::count_words(&t) as i64))
        };
        let session = f.session_words(&live);
        let chapter = if is_chapter { active.as_ref().map(|(_, w)| *w) } else { None };
        let act = crate::sc::focus::hud(ctx, p, session, chapter, today, goal, dim, tw, self.sprint.as_ref(), words_now, f);
        match act {
            Some(crate::sc::focus::HudAction::Exit) => {
                let mins = f.started.elapsed().as_secs() / 60;
                self.toggle_focus();
                if session > 0 || mins >= 5 {
                    self.toast(format!("Sessão de foco: {} palavras em {mins} min.", ateliet_core::scriptorium::fmt_n(session)));
                }
            }
            Some(crate::sc::focus::HudAction::ToggleDim) => {
                if let Some(sc) = self.sc.as_mut() {
                    sc.settings.set("esmaecer", json!(!dim));
                }
            }
            Some(crate::sc::focus::HudAction::ToggleTypewriter) => {
                if let Some(sc) = self.sc.as_mut() {
                    sc.settings.set("maquinaDeEscrever", json!(!tw));
                }
            }
            Some(crate::sc::focus::HudAction::StartSprint(m, g)) => self.sprint = Some(crate::sc::focus::Sprint::new(m, g, words_now)),
            Some(crate::sc::focus::HudAction::PauseSprint) => {
                if let Some(s) = self.sprint.as_mut() {
                    s.toggle_pause();
                }
            }
            Some(crate::sc::focus::HudAction::StopSprint) => self.finish_sprint(true),
            None => {}
        }
    }

    pub fn finish_sprint(&mut self, early: bool) {
        let words = self.words_today();
        let Some(s) = self.sprint.take() else { return };
        let rec = s.record(words, early);
        let gained = s.gained(words);
        if let Some(sc) = self.sc.as_mut() {
            let mut list = sc.settings.data["sprints"].as_array().cloned().unwrap_or_default();
            list.push(rec);
            let n = list.len();
            sc.settings.set("sprints", json!(list[n.saturating_sub(200)..].to_vec()));
        }
        let goal = if s.goal > 0 { format!(" de {}", ateliet_core::scriptorium::fmt_n(s.goal)) } else { String::new() };
        let hit = if s.goal > 0 && gained >= s.goal { " — meta batida!" } else { "" };
        self.toast(format!("Sprint {}: {} palavras{goal}{hit}", if early { "encerrado" } else { "concluído" }, ateliet_core::scriptorium::fmt_n(gained)));
    }

    pub fn sprint_tick(&mut self) {
        if self.sprint.as_ref().is_some_and(|s| s.done()) {
            self.finish_sprint(false);
        }
    }

    /// The music: what plays, the diary of the chapter being written, the app's answers.
    pub fn music_tick(&mut self, ctx: &eframe::egui::Context) {
        if let Some(sc) = self.sc.as_mut() {
            if !self.music.app_ok && sc.settings.data["musicaApp"] == "ok" {
                self.music.app_ok = true;
            } else if self.music.app_ok && sc.settings.data["musicaApp"] != "ok" {
                sc.settings.set("musicaApp", json!("ok"));
            }
            self.music.diary = sc.settings.data["diarioTrilha"] != false;
        }
        let (Some(v), Some(sc)) = (&self.vault, &self.sc) else { return };
        // a chapter being written
        if let Some(t) = self.tabs.get(self.active).filter(|t| t.view.is_none()) {
            if let Some(e) = t.last_edit.filter(|e| self.music.last_edit.is_none_or(|m| *e > m)) {
                let is_ch = v.index.read().unwrap().page(&t.path).is_some_and(|p| book::kind(p) == "capitulo");
                if is_ch {
                    self.music.last_edit = Some(e);
                    self.music.last_chapter = Some(t.path.clone());
                }
            }
        }
        {
            let ix = v.index.read().unwrap();
            self.music.tick(ctx, &v.root, &ix, &sc.author());
        }
        let written = std::mem::take(&mut self.music.written);
        if !written.is_empty() {
            v.index.write().unwrap().update(&written);
        }
        for t in std::mem::take(&mut self.music.toasts) {
            self.toast(t);
        }
        if let Some((b, list)) = self.music.playlists.take() {
            let items = list.into_iter().map(|(id, name)| (name.clone(), format!("{id}\t{name}"), String::new())).collect();
            self.picker = Some(crate::sc::picker::Picker::new("Qual playlist é a trilha deste livro?", items, crate::sc::picker::Purpose::Playlist(b), crate::icons::MUSIC));
        }
    }

    /// "Escrever ouvindo…": pick a track of the current book (themes of this chapter first).
    pub fn write_with(&mut self) {
        let Some(b) = self.current_book() else {
            self.toast("Abra um capítulo ou escolha um livro na Biblioteca.");
            return;
        };
        let (Some(v), Some(_)) = (&self.vault, &self.sc) else { return };
        let data = ateliet_core::scriptorium::trilha::load(&v.root, &b);
        let ch = self.active_path().filter(|p| v.index.read().unwrap().page(p).is_some_and(|pg| book::kind(pg) == "capitulo"));
        let fm = ch.as_ref().and_then(|c| v.index.read().unwrap().page(c).map(|pg| pg.yaml.clone())).unwrap_or(Json::Null);
        let themes = ch.as_ref().map(|c| ateliet_core::scriptorium::trilha::theme_keys_for_chapter(&data, c, &fm)).unwrap_or_default();
        let mut items: Vec<(String, String, String)> = data["faixas"].as_array().into_iter().flatten().map(|t| {
            let k = t["k"].as_str().unwrap_or("").to_string();
            let star = if themes.contains(&k) { "tema · " } else { "" };
            (format!("{star}{}", t["nome"].as_str().unwrap_or("")), k, t["artista"].as_str().unwrap_or("").to_string())
        }).collect();
        if items.is_empty() {
            self.toast("A trilha deste livro está vazia: adicione faixas na tela Trilha.");
            self.open_view("trilha", Some(b.path));
            return;
        }
        items.sort_by_key(|x| !x.0.starts_with("tema · "));
        let title = if ch.is_some() { "Escrever este capítulo ouvindo… (as faixas com tema vêm primeiro)" } else { "Tocar…" };
        self.picker = Some(crate::sc::picker::Picker::new(title, items, crate::sc::picker::Purpose::WriteWith(b.path, ch), crate::icons::MUSIC));
    }

    pub fn picker_ui(&mut self, ctx: &eframe::egui::Context) {
        let p = self.palette;
        let Some(pk) = self.picker.as_mut() else { return };
        let (chosen, close) = pk.show(ctx, p);
        if close {
            let pk = self.picker.take().unwrap();
            if let Some(v) = chosen {
                let target = match &pk.purpose {
                    crate::sc::picker::Purpose::Portrait(s) | crate::sc::picker::Purpose::Gallery(s) | crate::sc::picker::Purpose::Person(s, _) => s.clone(),
                    crate::sc::picker::Purpose::Playlist(b) => {
                        let (pid, name) = v.split_once('\t').unwrap_or((v.as_str(), ""));
                        if let (Some(vault), Some(sc)) = (&self.vault, &self.sc) {
                            let ix = vault.index.read().unwrap();
                            if let Some(book) = book::book_by_path(&ix, b, &sc.author()) {
                                self.music.import(&vault.root, &ix, &book, pid, name);
                            }
                        }
                        return;
                    }
                    crate::sc::picker::Purpose::WriteWith(b, ch) => {
                        let (b, ch) = (b.clone(), ch.clone());
                        self.sc_apply(Action::Music(crate::music::Cmd::Play(b, v, ch)));
                        return;
                    }
                };
                if let Some(crate::sc::View::Sheet(s)) = self.tabs.iter_mut().chain(self.windows.iter_mut().filter_map(|w| w.tab.as_mut())).find(|t| t.path == target).and_then(|t| t.view.as_mut()) {
                    s.picked(&pk.purpose, &v);
                }
            }
        }
    }

    pub fn open_export(&mut self, b: &str) {
        let (Some(v), Some(sc)) = (self.vault.as_ref(), self.sc.as_ref()) else { return };
        let title = book::book_by_path(&v.index.read().unwrap(), b, &sc.author()).map(|x| x.title).unwrap_or_default();
        let last: Vec<String> = sc.settings.data["ultimosFormatos"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(|x| if x == "epub" { "epub".to_string() } else { x.to_string() }).collect()).unwrap_or_default();
        self.export = Some(crate::sc::export_ui::ExportDialog::new(b, &title, &last));
    }

    pub fn export_ui(&mut self, ctx: &eframe::egui::Context) {
        let p = self.palette;
        let (Some(d), Some(v), Some(sc)) = (self.export.as_mut(), self.vault.as_ref(), self.sc.as_mut()) else { return };
        let opts = ateliet_core::scriptorium::export::Options {
            typography: sc.settings.data["tipografia"].as_bool().unwrap_or(true),
            soft_break: sc.settings.str("quebraSimples", "paragrafo"),
            author: sc.author(),
        };
        let (open, remember) = d.show(ctx, p, v.root.clone(), v.index.clone(), opts);
        if let Some(f) = remember {
            sc.settings.set("ultimosFormatos", json!(f));
            if let Some(v) = self.vault.as_mut() {
                v.rescan();
            }
        }
        if !open {
            self.export = None;
        }
    }

    pub fn form_ui(&mut self, ctx: &eframe::egui::Context) {
        let p = self.palette;
        let Some(form) = self.form.as_mut() else { return };
        form.palette = p;
        let (values, close) = form.show(ctx);
        if close {
            let form = self.form.take().unwrap();
            if let Some(v) = values {
                self.form_done(form.purpose, v);
            }
        }
    }

    fn form_done(&mut self, purpose: Purpose, v: HashMap<String, String>) {
        let g = |k: &str| v.get(k).map(|s| s.trim().to_string()).unwrap_or_default();
        let Some(root) = self.vault.as_ref().map(|x| x.root.clone()) else { return };
        let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
        match purpose {
            Purpose::NewBook => {
                let nb = book::NewBook { title: g("titulo"), subtitle: g("subtitulo"), author: g("autor"), serie: g("serie"), volume: g("volume"), genre: g("genero"), goal: g("meta").parse().unwrap_or(80000), deadline: g("prazo"), synopsis: g("sinopse"), folder: g("pasta") };
                match book::create_book(&root, &nb) {
                    Ok(paths) => {
                        self.written(&paths);
                        if let Some(sc) = self.sc.as_mut() {
                            sc.settings.set("ultimoLivro", json!(paths[0]));
                        }
                        self.open("scriptorium:library", true);
                        if let Some(crate::sc::View::Library(l)) = self.tabs.get_mut(self.active).and_then(|t| t.view.as_mut()) {
                            l.selected = Some(paths[0].clone());
                        }
                        self.toast(format!("Livro criado em {}", crate::vault::parent(&paths[0])));
                    }
                    Err(e) => self.toast(format!("Não foi possível criar o livro: {e}")),
                }
            }
            Purpose::NewChapter { book: b } => {
                let res = {
                    let Some(vt) = &self.vault else { return };
                    let ix = vt.index.read().unwrap();
                    match book::book_by_path(&ix, &b, &author) {
                        Some(bk) => book::create_chapter(&root, &ix, &bk, &g("titulo"), &g("parte"), &g("tipo")),
                        None => Err("livro não encontrado".into()),
                    }
                };
                match res {
                    Ok(p) => {
                        self.written(std::slice::from_ref(&p));
                        self.open(&p, false);
                        if let Some(t) = self.tabs.get_mut(self.active) {
                            t.mode = Mode::Edit;
                        }
                    }
                    Err(e) => self.toast(format!("Não foi possível criar o capítulo: {e}")),
                }
            }
            Purpose::NewCharacter { book: b } => {
                if g("nome").is_empty() {
                    return;
                }
                let res = {
                    let Some(vt) = &self.vault else { return };
                    let ix = vt.index.read().unwrap();
                    match book::book_by_path(&ix, &b, &author) {
                        Some(bk) => book::create_character(&root, &ix, &bk, &g("nome")),
                        None => Err("livro não encontrado".into()),
                    }
                };
                match res {
                    Ok(p) => {
                        self.written(std::slice::from_ref(&p));
                        self.open(&p, true);
                    }
                    Err(e) => self.toast(format!("Não foi possível criar o personagem: {e}")),
                }
            }
            Purpose::RenameChapter { path } => self.retitle_chapter(&path, &g("t")),
            Purpose::ChapterPart { path } => {
                let p = g("p");
                self.set_fm(&path, "parte", if p.is_empty() { None } else { Some(json!(p)) });
            }
            Purpose::ConfirmTrash { path } => self.delete(&path),
            Purpose::ApplyCharacterModel { book: b } => {
                let res = {
                    let Some(vt) = &self.vault else { return };
                    let ix = vt.index.read().unwrap();
                    match book::book_by_path(&ix, &b, &author) {
                        Some(bk) => {
                            let model = book::read_character_model(&root, &ix, &bk);
                            let all = book::characters(&ix, &bk);
                            // sheets open here change in place, so nothing unsaved is lost
                            let mut open = Vec::new();
                            for t in self.tabs.iter_mut() {
                                if let Some(crate::sc::View::Sheet(s)) = t.view.as_mut() {
                                    if all.contains(&s.path) {
                                        if s.sheet.apply_model(&model) {
                                            s.changed();
                                        }
                                        open.push(s.path.clone());
                                    }
                                }
                            }
                            for t in self.windows.iter_mut().filter_map(|w| w.tab.as_mut()) {
                                if let Some(crate::sc::View::Sheet(s)) = t.view.as_mut() {
                                    if all.contains(&s.path) {
                                        if s.sheet.apply_model(&model) {
                                            s.changed();
                                        }
                                        open.push(s.path.clone());
                                    }
                                }
                            }
                            let rest: Vec<String> = all.iter().filter(|p| !open.contains(p)).cloned().collect();
                            book::apply_character_model(&root, &ix, &bk, &rest).map(|w| (w, open.len()))
                        }
                        None => Err("livro não encontrado".into()),
                    }
                };
                match res {
                    Ok((written, open)) => {
                        self.written(&written);
                        self.toast(format!("Modelo aplicado: {} {} no disco{}.", written.len(), if written.len() == 1 { "ficha atualizada" } else { "fichas atualizadas" }, if open > 0 { format!(", {open} aberta(s) atualizada(s) na tela") } else { String::new() }));
                    }
                    Err(e) => self.toast(format!("Não foi possível aplicar o modelo: {e}")),
                }
            }
        }
    }
}

impl App {
    /// Merge a composition into its Markdown note, including edits in an open pane.
    pub(crate) fn save_composition(&mut self, i: usize) -> Result<(), String> {
        use super::View;
        use ateliet_core::{scriptorium::capa, typeset::compose};

        self.sync_clones();
        let v = self.vault.as_ref().ok_or("Cofre fechado.")?;
        let source = |path: &str| -> Result<Option<String>, String> {
            if let Some(t) = self.tabs.iter().find(|t| t.is_note() && t.path == path && t.dirty()) {
                return Ok(Some(t.text.clone()));
            }
            if let Some(t) = self.windows.iter().filter_map(|w| w.tab.as_ref()).find(|t| t.is_note() && t.path == path && t.dirty()) {
                return Ok(Some(t.text.clone()));
            }
            match std::fs::read_to_string(v.abs(path)) {
                Ok(text) => Ok(Some(text)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.to_string()),
            }
        };
        let (path, text) = match self.tabs[i].view.as_ref() {
            Some(View::Pagina(page)) => {
                let Some(ed) = page.edit.as_ref().filter(|ed| ed.dirty()) else { return Ok(()) };
                let src = source(&page.note)?.ok_or("Nota não encontrada.")?;
                let text = compose::replace_page(&src, &page.id, &ed.model).ok_or("O bloco da página sumiu da nota.")?;
                (page.note.clone(), text)
            }
            Some(View::Capa(cover)) => {
                let Some(ed) = cover.edit.as_ref().filter(|ed| ed.dirty()) else { return Ok(()) };
                let ix = v.index.read().unwrap();
                let author = self.sc.as_ref().map(|s| s.author()).unwrap_or_default();
                let b = book::book_by_path(&ix, &cover.book, &author).ok_or("Livro não encontrado.")?;
                let path = capa::path(&b);
                let src = source(&path)?;
                let text = capa::cover_note(&ix, &b, src.as_deref(), &ed.model);
                (path, text)
            }
            _ => return Ok(()),
        };
        v.write(&path, &text).map_err(|e| e.to_string())?;
        for t in self.tabs.iter_mut().filter(|t| t.is_note() && t.path == path) {
            t.text.clone_from(&text);
            t.saved.clone_from(&text);
            t.last_edit = None;
        }
        for t in self.windows.iter_mut().filter_map(|w| w.tab.as_mut()).filter(|t| t.is_note() && t.path == path) {
            t.text.clone_from(&text);
            t.saved.clone_from(&text);
            t.last_edit = None;
        }
        match self.tabs[i].view.as_mut() {
            Some(View::Pagina(page)) => page.edit.as_mut().unwrap().mark_saved(),
            Some(View::Capa(cover)) => {
                let ed = cover.edit.as_mut().unwrap();
                ed.mark_saved();
                cover.model = Some(ed.model.clone());
            }
            _ => unreachable!(),
        }
        v.index.write().unwrap().update(&[path]);
        Ok(())
    }

    /// A blank composed page at the cursor of the open note, opened in the compositor.
    pub fn insert_composed_page(&mut self) {
        use ateliet_core::typeset::compose;
        let Some(t) = self.tabs.get(self.active).filter(|t| t.view.is_none() && t.board.is_none() && t.quadro.is_none() && t.path.ends_with(".md")) else {
            self.toast("Abra uma nota ou um capítulo para inserir a página.");
            return;
        };
        let path = t.path.clone();
        let cfg = self.vault.as_ref().and_then(|v| {
            let ix = v.index.read().unwrap();
            book::book_for(&ix, &path, "").map(|b| book::layout(&b))
        });
        let cfg = cfg.unwrap_or_else(|| book::DEFAULT_LAYOUT.clone());
        let env = compose::page_env(&json!({}), &cfg, true);
        let model = compose::new_page("pagina", "livre", &env);
        let id = model["id"].as_str().unwrap_or("").to_string();
        let block = compose::page_block(&model);
        let i = self.active;
        let t = &mut self.tabs[i];
        let b = crate::editor::char_to_byte(&t.text, t.cursor.min(t.text.chars().count()));
        let before = if b == 0 || t.text[..b].ends_with("\n\n") { "" } else if t.text[..b].ends_with('\n') { "\n" } else { "\n\n" };
        let ins = format!("{before}{block}\n");
        t.text.insert_str(b, &ins);
        t.cursor += ins.chars().count();
        t.last_edit = Some(std::time::Instant::now());
        t.live.close();
        self.save_tab(i);
        if let Some(v) = &self.vault {
            v.index.write().unwrap().update(std::slice::from_ref(&path));
        }
        self.open(&format!("scriptorium:pagina:{path}#{id}"), true);
    }
}

#[cfg(test)]
mod composition_tests {
    use super::*;
    use crate::sc::{compositor::Compositor, View};
    use ateliet_core::{scriptorium::capa, typeset::compose};

    #[test]
    fn saving_pages_and_covers_merges_into_the_real_note() {
        let ctx = eframe::egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        let root = std::env::temp_dir().join(format!("ateliet-composition-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let model = json!({ "id": "pg1", "tipo": "pagina", "camadas": [] });
        std::fs::write(root.join("Nota.md"), compose::page_block(&model)).unwrap();
        std::fs::write(root.join("Livro.md"), "---\nscriptorium: livro\ntitulo: Livro\n---\n").unwrap();
        app.vault = Some(crate::vault::Vault::open(&root, ctx));
        app.open("Nota.md", true);
        app.tabs[0].text.push_str("Anotação ainda não salva.\n");
        let page = "scriptorium:pagina:Nota.md#pg1";
        app.open(page, true);
        let Some(View::Pagina(view)) = app.tabs[1].view.as_mut() else { panic!("expected page") };
        let mut ed = Compositor::new(model, false, json!({}), 0, "Nota.md", "Página");
        ed.model["tipo"] = json!("dupla");
        view.edit = Some(ed);
        app.save_tab(1);
        let saved = std::fs::read_to_string(root.join("Nota.md")).unwrap();
        assert_eq!(compose::page_blocks(&saved)[0].1["tipo"], "dupla");
        assert!(saved.contains("Anotação ainda não salva."));
        assert_eq!(app.tabs[0].text, saved);
        assert!(!app.tabs[0].dirty() && !app.tabs[1].dirty());
        assert!(!root.join(page).exists());

        let cover = "scriptorium:capa:Livro.md";
        app.open(cover, true);
        let Some(View::Capa(view)) = app.tabs[2].view.as_mut() else { panic!("expected cover") };
        let mut ed = Compositor::new(json!({"camadas":[]}), true, json!({}), 100, "Livro.md", "Capa");
        ed.model["camadas"] = json!([{"t":"texto","texto":"Título final"}]);
        view.edit = Some(ed);
        app.vault.as_ref().unwrap().index.write().unwrap().update(&["Livro.md".into()]);
        app.close_tab(2);
        assert_eq!(app.tabs.len(), 2);
        let ix = app.vault.as_ref().unwrap().index.read().unwrap();
        let book = book::book_by_path(&ix, "Livro.md", "").unwrap();
        assert_eq!(capa::path(&book), "Capa.md");
        assert_eq!(capa::load(&root, &book).unwrap()["camadas"][0]["texto"], "Título final");
        assert_eq!(ateliet_core::scriptorium::enredo::path(&book), "Enredo/Enredo.md");
        assert_eq!(ateliet_core::scriptorium::mundo::path(&book), "Mundo/Mundo.md");
        assert_eq!(ateliet_core::scriptorium::trilha::path(&book), "Trilha.md");
        assert!(!root.join(cover).exists());
        drop(ix);
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    }
}
