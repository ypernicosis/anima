//! Filme: modo de pré-produção ao lado do Ateliê.
//!
//! ## Assinatura exata
//!
//! ```ignore
//! pub fn ui(&mut self, ui: &mut egui::Ui, vault: &crate::vault::Vault,
//!           p: crate::theme::Palette, locale: &str) -> Vec<FilmOut>
//! ```
//!
//! `FilmOut` tem `Toast(String)`, `OpenUrl(String)`, `Rescan` e `Close`.
//! O módulo é autocontido: só precisa de uma instância de `FilmMode` no App.
//! Persistência em `Filme/<slug>/filme.json` via `vault.write` (atômico);
//! exportações em `Filme/<slug>/exports/`.
//!
//! ## Wiring no App
//!
//! 1. `main.rs`: `mod film_mode;`
//! 2. `app.rs`: campo de estado `pub film: crate::film_mode::FilmMode`
//!    (iniciar com `Default::default()`) e flag `pub film_mode: bool`
//!    (iniciar `false`).
//! 3. `panels.rs`, na ribbon logo depois de `app.tracker_ribbon_button(ui)`:
//!    ```ignore
//!    if kit::icon_button(ui, icons::CLAPPERBOARD, "Filme: pré-produção", app.film_mode, p).clicked() {
//!        if app.film_mode {
//!            if let Some(v) = &app.vault { app.film.flush(v); }
//!            app.film_mode = false;
//!        } else {
//!            app.journal_mode = false;
//!            app.tracker_mode = false;
//!            app.film_mode = true;
//!        }
//!    }
//!    ```
//! 4. No dispatch de modos (onde `tracker_mode_ui(ui)` é chamado em `app.rs`):
//!    ```ignore
//!    } else if self.film_mode {
//!        let Some(v) = &self.vault else { self.film_mode = false; return; };
//!        let palette = self.palette;
//!        let locale = self.locale.clone();
//!        let outs = self.film.ui(ui, v, palette, &locale);
//!        for o in outs {
//!            match o {
//!                crate::film_mode::FilmOut::Toast(t) => self.toast(t),
//!                crate::film_mode::FilmOut::OpenUrl(u) => { let _ = open::that(u); }
//!                crate::film_mode::FilmOut::Rescan => {
//!                    if let Some(v) = self.vault.as_mut() { v.rescan(); }
//!                }
//!                crate::film_mode::FilmOut::Close => {
//!                    if let Some(v) = &self.vault { self.film.flush(v); }
//!                    self.film_mode = false;
//!                }
//!            }
//!        }
//!    }
//!    ```
//!    Inclua `self.film_mode = false;` onde os outros modos são fechados
//!    (como já é feito com `self.tracker_mode`); ao trocar de cofre, chame
//!    `self.film = Default::default()`.
//!    Atalhos: 1–6 trocam seção, N cria, Delete/Backspace remove com
//!    confirmação, Ctrl/Cmd+Z desfaz, Ctrl/Cmd+S grava, Esc fecha.
//!
#![allow(dead_code)]

use crate::vault::Vault;
use ateliet_core::film::FilmSummary;
use ateliet_core::film::{self, FilmProject, FilmStatus, LocationSort, ShotStatus};
use std::path::PathBuf;
use std::time::Instant;

#[path = "film_ui/mod.rs"]
mod film_ui;

/// O que o modo pede ao app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilmOut {
    Toast(String),
    OpenUrl(String),
    Rescan,
    Close,
}

/// As seis ferramentas da pré-produção.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Overview,
    Shots,
    Locations,
    Lookbook,
    Schedule,
    Sources,
}

impl Section {
    pub const ALL: [Section; 6] = [
        Section::Overview,
        Section::Shots,
        Section::Locations,
        Section::Lookbook,
        Section::Schedule,
        Section::Sources,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Overview => "visão geral",
            Section::Shots => "lista de planos",
            Section::Locations => "locações",
            Section::Lookbook => "referências",
            Section::Schedule => "cronograma",
            Section::Sources => "fontes",
        }
    }

    pub fn kicker(self) -> &'static str {
        match self {
            Section::Overview => "filme · ficha e checklist",
            Section::Shots => "pré-produção · lista de planos",
            Section::Locations => "pré-produção · locações",
            Section::Lookbook => "pré-produção · visão e referências",
            Section::Schedule => "pré-produção · diárias e stripboard",
            Section::Sources => "pesquisa · fontes e links",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Section::Overview => crate::icons::FILM,
            Section::Shots => crate::icons::CLAPPERBOARD,
            Section::Locations => crate::icons::MAP_PIN,
            Section::Lookbook => crate::icons::PALETTE,
            Section::Schedule => crate::icons::CALENDAR_RANGE,
            Section::Sources => crate::icons::GLOBE,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// Ação destrutiva aguardando confirmação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    Shot(String),
    Location(String),
    Card(String),
    Day(String),
    Link(String),
    Project(String),
}

#[derive(Clone, Debug)]
pub struct Confirm {
    pub title: String,
    pub detail: String,
    pub action: ConfirmAction,
}

/// Entrada do histórico de desfazer (snapshot do JSON do projeto).
#[derive(Clone, Debug)]
pub struct UndoEntry {
    pub label: String,
    pub json: String,
}

/// Formulário de novo filme.
#[derive(Clone, Debug, Default)]
pub struct NewProjectForm {
    pub title: String,
    pub logline: String,
    pub genre: String,
    pub aspect: String,
    pub error: Option<String>,
}

/// Estado do modo Filme.
pub struct FilmMode {
    loaded: bool,
    root: Option<PathBuf>,
    pub section: Section,
    pub summaries: Vec<FilmSummary>,
    pub project: Option<FilmProject>,
    pub selected_shot: Option<String>,
    pub selected_location: Option<String>,
    pub selected_card: Option<String>,
    pub selected_day: Option<String>,
    pub selected_link: Option<String>,
    pub query: String,
    pub shot_status: Option<ShotStatus>,
    pub shot_scene: Option<u32>,
    pub shot_group: bool,
    pub location_sort: LocationSort,
    pub show_inspector: bool,
    pub dirty: bool,
    pub saved_at: Option<Instant>,
    pub save_error: Option<String>,
    pub undo: Vec<UndoEntry>,
    pub confirm: Option<Confirm>,
    pub new_project: Option<NewProjectForm>,
    pub new_swatch: String,
    pub new_crew_name: String,
    pub new_crew_role: String,
    pub new_crew_contact: String,
    pub new_crew_ref: String,
    pub new_reference: String,
    pub new_link_ref: String,
    pub notice: Option<(String, Instant)>,
    seen_json: String,
    last_edit: Option<Instant>,
    rev: u64,
}

impl Default for FilmMode {
    fn default() -> Self {
        FilmMode {
            loaded: false,
            root: None,
            section: Section::Overview,
            summaries: Vec::new(),
            project: None,
            selected_shot: None,
            selected_location: None,
            selected_card: None,
            selected_day: None,
            selected_link: None,
            query: String::new(),
            shot_status: None,
            shot_scene: None,
            shot_group: true,
            location_sort: LocationSort::Rating,
            show_inspector: true,
            dirty: false,
            saved_at: None,
            save_error: None,
            undo: Vec::new(),
            confirm: None,
            new_project: None,
            new_swatch: String::new(),
            new_crew_name: String::new(),
            new_crew_role: String::new(),
            new_crew_contact: String::new(),
            new_crew_ref: String::new(),
            new_reference: String::new(),
            new_link_ref: String::new(),
            notice: None,
            seen_json: String::new(),
            last_edit: None,
            rev: 0,
        }
    }
}

impl FilmMode {
    /// Abre (ou recarrega) os filmes do cofre.
    pub fn open(&mut self, vault: &Vault) {
        self.reload(vault);
    }

    fn reload(&mut self, vault: &Vault) {
        let (all, errors) = FilmProject::scan(&vault.root);
        self.summaries = all.iter().map(|p| p.summary()).collect();
        let keep = self
            .project
            .as_ref()
            .map(|p| p.id.clone())
            .or_else(|| self.summaries.first().map(|s| s.id.clone()));
        let active = keep.and_then(|id| all.into_iter().find(|p| p.id == id));
        if let Some(err) = errors.first() {
            self.notify(format!("Arquivo de filme ilegível: {err}"));
        }
        self.set_project(active);
        self.loaded = true;
        self.root = Some(vault.root.clone());
    }

    fn set_project(&mut self, project: Option<FilmProject>) {
        self.rev = self.rev.wrapping_add(1);
        self.seen_json = project.as_ref().map(|p| p.to_json()).unwrap_or_default();
        self.project = project;
        self.dirty = false;
        self.save_error = None;
        self.undo.clear();
        self.confirm = None;
        self.new_project = None;
        self.select_defaults();
        if self.x_section_is_empty() {
            // mantém a seção; o estado vazio orienta
        }
    }

    fn x_section_is_empty(&self) -> bool {
        false
    }

    /// Garante que a seleção de cada seção aponta para algo existente.
    pub fn select_defaults(&mut self) {
        let Some(p) = &self.project else {
            self.selected_shot = None;
            self.selected_location = None;
            self.selected_card = None;
            self.selected_day = None;
            self.selected_link = None;
            return;
        };
        if self
            .selected_shot
            .as_ref()
            .is_some_and(|id| !p.shots.iter().any(|s| &s.id == id))
        {
            self.selected_shot = None;
        }
        if self
            .selected_location
            .as_ref()
            .is_some_and(|id| !p.locations.iter().any(|l| &l.id == id))
        {
            self.selected_location = None;
        }
        if self
            .selected_card
            .as_ref()
            .is_some_and(|id| !p.look.cards.iter().any(|c| &c.id == id))
        {
            self.selected_card = None;
        }
        if self
            .selected_day
            .as_ref()
            .is_some_and(|id| !p.days.iter().any(|d| &d.id == id))
        {
            self.selected_day = None;
        }
        if self
            .selected_link
            .as_ref()
            .is_some_and(|id| !p.research.links.iter().any(|l| &l.id == id))
        {
            self.selected_link = None;
        }
        match self.section {
            Section::Shots if self.selected_shot.is_none() => {
                let first = p
                    .shots
                    .first()
                    .or_else(|| p.ordered_shots().first().copied())
                    .map(|s| s.id.clone());
                self.selected_shot = first;
            }
            Section::Locations if self.selected_location.is_none() => {
                self.selected_location = p.locations.first().map(|l| l.id.clone());
            }
            Section::Lookbook if self.selected_card.is_none() => {
                self.selected_card = p.look.cards.first().map(|c| c.id.clone());
            }
            Section::Schedule if self.selected_day.is_none() => {
                self.selected_day = p.days.first().map(|d| d.id.clone());
            }
            Section::Sources if self.selected_link.is_none() => {
                self.selected_link = p.research.links.first().map(|l| l.id.clone());
            }
            _ => {}
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    fn refresh_summaries(&mut self, vault: &Vault) {
        let (all, _) = FilmProject::scan(&vault.root);
        self.summaries = all.iter().map(|p| p.summary()).collect();
    }

    fn refresh_active_summary(&mut self) {
        let Some(p) = &self.project else { return };
        let s = p.summary();
        if let Some(slot) = self.summaries.iter_mut().find(|x| x.id == s.id) {
            *slot = s;
        } else {
            self.summaries.push(s);
            self.summaries.sort_by(|a, b| {
                a.title
                    .to_lowercase()
                    .cmp(&b.title.to_lowercase())
                    .then(a.id.cmp(&b.id))
            });
        }
    }

    /// Grava o projeto ativo agora; devolve true em sucesso.
    pub fn flush(&mut self, vault: &Vault) -> bool {
        let Some(proj) = &self.project else {
            return false;
        };
        let json = proj.to_json();
        if json != self.seen_json {
            self.seen_json = json.clone();
            self.dirty = true;
        }
        if !self.dirty {
            return true;
        }
        let rel = match proj.rel_path() {
            Ok(r) => r,
            Err(e) => {
                self.save_error = Some(e);
                return false;
            }
        };
        match vault.write(&rel, &json) {
            Ok(()) => {
                self.dirty = false;
                self.save_error = None;
                self.saved_at = Some(Instant::now());
                self.last_edit = None;
                self.refresh_active_summary();
                true
            }
            Err(e) => {
                self.save_error = Some(e.to_string());
                false
            }
        }
    }

    /// Troca o filme ativo depois de gravar o atual.
    pub fn switch_project(&mut self, vault: &Vault, id: &str) {
        if self.project.as_ref().is_some_and(|p| p.id == id) {
            return;
        }
        self.flush(vault);
        match FilmProject::load(&vault.root, id) {
            Ok(p) => {
                self.selected_shot = None;
                self.selected_location = None;
                self.selected_card = None;
                self.selected_day = None;
                self.selected_link = None;
                self.set_project(Some(p));
            }
            Err(e) => self.notify(format!("Não foi possível abrir o filme: {e}")),
        }
    }

    fn open_new_project_dialog(&mut self) {
        self.new_project = Some(NewProjectForm::default());
    }

    fn create_project(&mut self, vault: &Vault, mut form: NewProjectForm, out: &mut Vec<FilmOut>) {
        form.title = form.title.trim().to_string();
        if form.title.is_empty() {
            form.error = Some("dê um nome ao filme.".into());
            self.new_project = Some(form);
            return;
        }
        self.flush(vault);
        let mut p = FilmProject::new(&form.title);
        // evita colidir com um slug já existente
        let base = p.id.clone();
        let film_dir = vault.root.join(film::FOLDER);
        let mut n = 2;
        while film_dir.join(&p.id).exists() {
            p.id = format!("{base}-{n}");
            n += 1;
        }
        p.logline = form.logline.trim().to_string();
        p.genre = form.genre.trim().to_string();
        p.aspect = form.aspect.trim().to_string();
        p.status = FilmStatus::Development;
        p.sanitize();
        let rel = match p.rel_path() {
            Ok(r) => r,
            Err(e) => {
                form.error = Some(e);
                self.new_project = Some(form);
                return;
            }
        };
        let json = p.to_json();
        if let Err(e) = vault.write(&rel, &json) {
            form.error = Some(format!("não foi possível salvar: {e}"));
            self.new_project = Some(form);
            return;
        }
        self.new_project = None;
        self.selected_shot = None;
        self.selected_location = None;
        self.selected_card = None;
        self.selected_day = None;
        self.selected_link = None;
        self.set_project(Some(p));
        self.seen_json = json;
        self.saved_at = Some(Instant::now());
        self.refresh_summaries(vault);
        self.section = Section::Overview;
        out.push(FilmOut::Rescan);
        self.notify(format!("filme \"{}\" criado.", form.title));
    }

    fn duplicate_active(&mut self, vault: &Vault, out: &mut Vec<FilmOut>) {
        self.flush(vault);
        let Some(p) = &self.project else { return };
        match p.duplicate(&vault.root, None) {
            Ok(copy) => {
                let title = copy.title.clone();
                self.selected_shot = None;
                self.selected_location = None;
                self.selected_card = None;
                self.selected_day = None;
                self.selected_link = None;
                self.set_project(Some(copy));
                self.saved_at = Some(Instant::now());
                self.refresh_summaries(vault);
                out.push(FilmOut::Rescan);
                self.notify(format!("cópia criada: {title}"));
            }
            Err(e) => self.notify(format!("não foi possível duplicar: {e}")),
        }
    }

    fn delete_project(&mut self, vault: &Vault, id: &str, out: &mut Vec<FilmOut>) {
        match FilmProject::delete(&vault.root, id) {
            Ok(()) => {
                if self.project.as_ref().is_some_and(|p| p.id == id) {
                    self.project = None;
                }
                self.refresh_summaries(vault);
                let next = self.summaries.first().map(|s| s.id.clone());
                let next = next.and_then(|n| FilmProject::load(&vault.root, &n).ok());
                self.selected_shot = None;
                self.selected_location = None;
                self.selected_card = None;
                self.selected_day = None;
                self.selected_link = None;
                self.set_project(next);
                out.push(FilmOut::Rescan);
                self.notify("filme excluído.");
            }
            Err(e) => self.notify(format!("não foi possível excluir: {e}")),
        }
    }

    /// Guarda um snapshot antes de uma ação destrutiva.
    pub fn push_undo(&mut self, proj: &FilmProject, label: &str) {
        self.undo.push(UndoEntry {
            label: label.to_string(),
            json: proj.to_json(),
        });
        if self.undo.len() > 24 {
            self.undo.remove(0);
        }
    }

    /// Restaura o último snapshot (Ctrl/Cmd+Z).
    pub fn undo(&mut self, out: &mut Vec<FilmOut>) {
        self.rev = self.rev.wrapping_add(1);
        let Some(entry) = self.undo.pop() else {
            self.notify("nada para desfazer.");
            return;
        };
        match FilmProject::from_json(&entry.json) {
            Ok(mut p) => {
                // o id do projeto ativo continua sendo o mesmo
                if let Some(old) = &self.project {
                    p.id = old.id.clone();
                }
                self.project = Some(p);
                self.select_defaults();
                self.notify(format!("desfeito: {}", entry.label));
                out.push(FilmOut::Rescan);
            }
            Err(e) => self.notify(format!("não foi possível desfazer: {e}")),
        }
    }

    pub fn ask_confirm(
        &mut self,
        action: ConfirmAction,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        self.confirm = Some(Confirm {
            title: title.into(),
            detail: detail.into(),
            action,
        });
    }

    /// Executa a confirmação pendente.
    pub fn apply_confirm(&mut self, vault: &Vault, out: &mut Vec<FilmOut>) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        if let ConfirmAction::Project(id) = confirm.action {
            self.delete_project(vault, &id, out);
            return;
        }
        let Some(p) = self.project.as_mut() else {
            return;
        };
        let snapshot = p.clone();
        let mut label: Option<String> = None;
        let mut toast: Option<&'static str> = None;
        match &confirm.action {
            ConfirmAction::Shot(id) => {
                if let Some(shot) = p.remove_shot(id) {
                    label = Some(format!("excluir plano {}", snapshot.shot_label(&shot.id)));
                    toast = Some("plano excluído.");
                }
            }
            ConfirmAction::Location(id) => {
                if let Some(loc) = p.remove_location(id) {
                    label = Some(format!("excluir locação {}", loc.name));
                    toast = Some("locação excluída.");
                }
            }
            ConfirmAction::Card(id) => {
                if p.remove_card(id).is_some() {
                    label = Some("excluir referência".into());
                    toast = Some("referência excluída.");
                }
            }
            ConfirmAction::Day(id) => {
                if let Some(day) = p.remove_day(id) {
                    label = Some(format!("excluir {}", day.label));
                    toast = Some("diária excluída; os planos continuam na lista.");
                }
            }
            ConfirmAction::Link(id) => {
                if p.remove_link(id).is_some() {
                    label = Some("excluir link".into());
                    toast = Some("link excluído.");
                }
            }
            ConfirmAction::Project(_) => {}
        }
        if let Some(l) = label {
            self.rev = self.rev.wrapping_add(1);
            self.undo.push(UndoEntry {
                label: l,
                json: snapshot.to_json(),
            });
        }
        match confirm.action {
            ConfirmAction::Shot(_) => self.selected_shot = None,
            ConfirmAction::Location(_) => self.selected_location = None,
            ConfirmAction::Card(_) => self.selected_card = None,
            ConfirmAction::Day(_) => self.selected_day = None,
            ConfirmAction::Link(_) => self.selected_link = None,
            ConfirmAction::Project(_) => {}
        }
        if let Some(t) = toast {
            self.notify(t);
        }
        self.select_defaults();
    }

    /// Escreve uma exportação na pasta do filme e devolve o caminho relativo.
    pub fn export(
        &mut self,
        vault: &Vault,
        file_name: &str,
        content: &str,
        out: &mut Vec<FilmOut>,
    ) {
        let Some(p) = &self.project else { return };
        match p.write_export(&vault.root, file_name, content) {
            Ok(rel) => {
                out.push(FilmOut::Rescan);
                self.notify(format!("exportado em {rel}"));
            }
            Err(e) => self.notify(format!("não foi possível exportar: {e}")),
        }
    }

    pub fn export_shot_list_md(&mut self, vault: &Vault, out: &mut Vec<FilmOut>) {
        let Some(p) = &self.project else { return };
        let content = p.export_shot_list_md();
        self.export(vault, "lista-de-planos.md", &content, out);
    }

    // __MODE_MORE__
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Appearance;
    use crate::theme::Palette;
    use ateliet_core::film::{DayNight, IntExt, LookCard};
    use eframe::egui;

    fn sample() -> FilmProject {
        let mut p = FilmProject::new("Teste de Mesa");
        p.logline = "Uma equipe monta um filme em uma tarde.".into();
        p.genre = "documentário".into();
        p.aspect = "16:9".into();
        let a = p.add_shot(1);
        {
            let s = p.shot_mut(&a).unwrap();
            s.description = "Plano geral da mesa".into();
            s.size = "geral".into();
            s.lens = "24mm".into();
            s.movement = "fixa".into();
            s.location = "Estúdio".into();
            s.int_ext = IntExt::Int;
            s.day_night = DayNight::Day;
            s.pages = 0.25;
            s.minutes = 30.0;
        }
        let b = p.add_shot(2);
        {
            let s = p.shot_mut(&b).unwrap();
            s.description = "Close no roteiro".into();
            s.location = "Estúdio".into();
            s.minutes = 15.0;
            s.pages = 0.125;
        }
        let l = p.add_location("Estúdio");
        {
            let loc = p.location_mut(&l).unwrap();
            loc.rating = 4;
            loc.cost = 500.0;
            loc.status = ateliet_core::film::LocationStatus::Approved;
            loc.light_window = "manhã".into();
            loc.refs.push("https://exemplo.com/estudio".into());
        }
        p.look.direction = "luz natural e papel".into();
        p.add_swatch("#9BD3EA");
        let c = p.add_card();
        {
            let card: &mut LookCard = p.card_mut(&c).unwrap();
            card.caption = "mesa de trabalho".into();
            card.category = "luz".into();
            card.source = "https://shotdeck.com/".into();
            card.image = "Referências/mesa.jpg".into();
        }
        let d = p.add_day();
        {
            let day = p.day_mut(&d).unwrap();
            day.date = "2027-04-02".into();
            day.call = "08:00".into();
            day.location = "Estúdio".into();
            day.crew.push("Ana".into());
        }
        p.assign_shot_to_day(&a, &d);
        let k = p.add_link();
        if let Some(link) = p.link_mut(&k) {
            link.title = "Festival".into();
            link.url = "https://filmfreeway.com/".into();
            link.note = "prazo em maio".into();
        }
        p
    }

    fn draw(
        mode: &mut FilmMode,
        vault: &Vault,
        p: Palette,
        size: egui::Vec2,
        section: Section,
        events: Vec<egui::Event>,
    ) -> Vec<FilmOut> {
        let ctx = egui::Context::default();
        let mut outs = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events: events.clone(),
                ..Default::default()
            };
            let mut o: Vec<FilmOut> = Vec::new();
            let _ = crate::testutil::run_ui(&ctx, input, |ui| {
                mode.section = section;
                o = mode.ui(ui, vault, p, "pt");
            });
            outs = o.clone();
            let _ = crate::testutil::run_ui(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ui| {
                    o = mode.ui(ui, vault, p, "pt");
                },
            );
            outs = o;
        }
        outs
    }

    fn setup() -> (tempfile::TempDir, Vault, Palette) {
        let dir = tempfile::tempdir().unwrap();
        let p = sample();
        p.save(dir.path()).unwrap();
        let ctx = egui::Context::default();
        let vault = Vault::open(dir.path(), ctx);
        let palette = Palette::new(&Appearance::default());
        (dir, vault, palette)
    }

    #[test]
    fn draws_every_section_at_1280_and_1000_without_panicking() {
        let (_dir, vault, p) = setup();
        let mut mode = FilmMode::default();
        mode.open(&vault);
        assert_eq!(mode.summaries.len(), 1);
        assert!(mode.project.is_some());
        for sec in Section::ALL {
            mode.select_defaults();
            let outs = draw(&mut mode, &vault, p, egui::vec2(1280.0, 800.0), sec, vec![]);
            let _ = outs;
            draw(&mut mode, &vault, p, egui::vec2(1000.0, 700.0), sec, vec![]);
        }
        // inspetor fechado também desenha
        mode.show_inspector = false;
        for sec in Section::ALL {
            draw(&mut mode, &vault, p, egui::vec2(1000.0, 700.0), sec, vec![]);
        }
    }

    #[test]
    fn empty_vault_shows_empty_state_and_creates_project() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let vault = Vault::open(dir.path(), ctx);
        let p = Palette::new(&Appearance::default());
        let mut mode = FilmMode::default();
        mode.open(&vault);
        assert!(mode.project.is_none());
        draw(
            &mut mode,
            &vault,
            p,
            egui::vec2(1280.0, 800.0),
            Section::Overview,
            vec![],
        );
        let mut out = Vec::new();
        let form = NewProjectForm {
            title: "Meu Filme".into(),
            logline: "Uma ideia.".into(),
            genre: "drama".into(),
            aspect: "2.39:1".into(),
            error: None,
        };
        mode.create_project(&vault, form, &mut out);
        assert!(mode.project.is_some());
        assert_eq!(mode.project.as_ref().unwrap().id, "meu-filme");
        assert!(dir.path().join("Filme/meu-filme/filme.json").is_file());
        assert!(out.iter().any(|o| matches!(o, FilmOut::Rescan)));
        assert_eq!(mode.summaries.len(), 1);
        // título vazio não cria
        let mut out2 = Vec::new();
        mode.create_project(&vault, NewProjectForm::default(), &mut out2);
        assert!(mode.new_project.is_some());
        assert!(out2.is_empty());
    }

    #[test]
    fn keyboard_changes_sections_and_delete_confirms_then_undo_restores() {
        let (_dir, vault, p) = setup();
        let mut mode = FilmMode::default();
        mode.open(&vault);
        let key = |k| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        draw(
            &mut mode,
            &vault,
            p,
            egui::vec2(1280.0, 800.0),
            Section::Overview,
            vec![key(egui::Key::Num2)],
        );
        assert_eq!(mode.section, Section::Shots);
        let before = mode.project.as_ref().unwrap().shots.len();
        mode.shortcut_delete();
        assert!(mode.confirm.is_some());
        let mut out = Vec::new();
        mode.apply_confirm(&vault, &mut out);
        assert_eq!(mode.project.as_ref().unwrap().shots.len(), before - 1);
        assert!(mode.project.as_ref().unwrap().strips.is_empty());
        assert_eq!(mode.undo.len(), 1);
        let mut out2 = Vec::new();
        mode.undo(&mut out2);
        assert_eq!(mode.project.as_ref().unwrap().shots.len(), before);
        assert_eq!(mode.project.as_ref().unwrap().strips.len(), 1);
    }

    #[test]
    fn edits_autosave_by_debounce_and_flush_writes_to_vault() {
        let (dir, vault, p) = setup();
        let mut mode = FilmMode::default();
        mode.open(&vault);
        if let Some(proj) = mode.project.as_mut() {
            proj.title = "Teste Editado".into();
            if let Some(shot) = proj.shots.first_mut() {
                shot.description = "Nova descrição".into();
            }
        }
        let ctx = egui::Context::default();
        let size = egui::vec2(1280.0, 800.0);
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let _ = crate::testutil::run_ui(&ctx, input(), |ui| {
            let _ = mode.ui(ui, &vault, p, "pt");
        });
        assert!(mode.dirty, "a mudança é detectada");
        std::thread::sleep(std::time::Duration::from_millis(720));
        let _ = crate::testutil::run_ui(&ctx, input(), |ui| {
            let _ = mode.ui(ui, &vault, p, "pt");
        });
        assert!(!mode.dirty, "o debounce gravou");
        let loaded = FilmProject::load(dir.path(), "teste-de-mesa").unwrap();
        assert_eq!(loaded.title, "Teste Editado");
        assert_eq!(loaded.shots[0].description, "Nova descrição");
        // flush manual grava edição direta
        if let Some(proj) = mode.project.as_mut() {
            proj.logline = "Outro logline".into();
        }
        assert!(mode.flush(&vault));
        let loaded = FilmProject::load(dir.path(), "teste-de-mesa").unwrap();
        assert_eq!(loaded.logline, "Outro logline");
    }

    #[test]
    fn export_writes_to_film_exports_and_duplicate_creates_new_slug() {
        let (dir, vault, p) = setup();
        let mut mode = FilmMode::default();
        mode.open(&vault);
        let mut out = Vec::new();
        mode.run_export(&vault, "shots-csv", &mut out);
        assert!(dir
            .path()
            .join("Filme/teste-de-mesa/exports/lista-de-planos.csv")
            .is_file());
        assert!(
            dir.path()
                .join("Filme/teste-de-mesa/exports/lista-de-planos.md")
                .exists()
                == false
        );
        mode.run_export(&vault, "shots-md", &mut out);
        assert!(dir
            .path()
            .join("Filme/teste-de-mesa/exports/lista-de-planos.md")
            .is_file());
        mode.duplicate_active(&vault, &mut out);
        assert_eq!(mode.summaries.len(), 2);
        assert_ne!(mode.project.as_ref().unwrap().id, "teste-de-mesa");
        assert!(mode.project.as_ref().unwrap().title.contains("cópia"));
        // confirmação de projeto exclui a pasta
        let id = mode.project.as_ref().unwrap().id.clone();
        mode.ask_confirm(ConfirmAction::Project(id.clone()), "excluir?", "teste");
        let mut out2 = Vec::new();
        mode.apply_confirm(&vault, &mut out2);
        assert!(!dir.path().join(format!("Filme/{id}")).exists());
        assert_eq!(mode.summaries.len(), 1);
        assert!(mode.project.is_some());
    }
}
