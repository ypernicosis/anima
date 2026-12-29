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

use crate::icons;
use crate::vault::Vault;
use ateliet_core::film::FilmSummary;
use ateliet_core::film::{
    self, DocKind, FilmProject, FilmStatus, LocationSort, ShotStatus,
};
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

/// As ferramentas e documentos do modo Filme, na ordem do índice lateral.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Overview,
    Script,
    Breakdown,
    Lookbook,
    Budget,
    Shots,
    Storyboard,
    Schedule,
    Equipment,
    Locations,
    CallSheet,
    Talent,
    Crew,
    Sources,
}

impl Section {
    pub const ALL: [Section; 14] = [
        Section::Overview,
        Section::Script,
        Section::Breakdown,
        Section::Lookbook,
        Section::Budget,
        Section::Shots,
        Section::Storyboard,
        Section::Schedule,
        Section::Equipment,
        Section::Locations,
        Section::CallSheet,
        Section::Talent,
        Section::Crew,
        Section::Sources,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Overview => "visão geral",
            Section::Script => "roteiro",
            Section::Breakdown => "decupagem",
            Section::Lookbook => "referências",
            Section::Budget => "orçamento",
            Section::Shots => "lista de planos",
            Section::Storyboard => "storyboard",
            Section::Schedule => "cronograma",
            Section::Equipment => "equipamentos",
            Section::Locations => "locações & acordos",
            Section::CallSheet => "call sheet",
            Section::Talent => "autorizações de imagem",
            Section::Crew => "memorandos de equipe",
            Section::Sources => "fontes",
        }
    }

    pub fn kicker(self) -> &'static str {
        match self {
            Section::Overview => "filme · ficha e checklist",
            Section::Script => "desenvolvimento · roteiro",
            Section::Breakdown => "desenvolvimento · decupagem",
            Section::Lookbook => "desenvolvimento · visão e referências",
            Section::Budget => "pré-produção · orçamento",
            Section::Shots => "pré-produção · lista de planos",
            Section::Storyboard => "pré-produção · storyboard",
            Section::Schedule => "pré-produção · diárias e stripboard",
            Section::Equipment => "pré-produção · equipamentos",
            Section::Locations => "pré-produção · locações e acordos",
            Section::CallSheet => "produção · call sheet",
            Section::Talent => "elenco · autorizações de imagem",
            Section::Crew => "equipe · memorandos",
            Section::Sources => "pesquisa · fontes e links",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Section::Overview => icons::FILM,
            Section::Script => icons::BOOK_OPEN_TEXT,
            Section::Breakdown => icons::SCISSORS,
            Section::Lookbook => icons::PALETTE,
            Section::Budget => icons::TABLE,
            Section::Shots => icons::CLAPPERBOARD,
            Section::Storyboard => icons::IMAGES,
            Section::Schedule => icons::CALENDAR_RANGE,
            Section::Equipment => icons::LAYERS,
            Section::Locations => icons::MAP_PIN,
            Section::CallSheet => icons::CLIPBOARD,
            Section::Talent => icons::USERS,
            Section::Crew => icons::CONTACT,
            Section::Sources => icons::GLOBE,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// Documento de produção correspondente (visão geral e fontes são apoio).
    pub fn doc_kind(self) -> Option<DocKind> {
        Some(match self {
            Section::Script => DocKind::Script,
            Section::Breakdown => DocKind::Breakdown,
            Section::Lookbook => DocKind::Lookbook,
            Section::Budget => DocKind::Budget,
            Section::Shots => DocKind::Shots,
            Section::Storyboard => DocKind::Storyboard,
            Section::Schedule => DocKind::Schedule,
            Section::Equipment => DocKind::Equipment,
            Section::Locations => DocKind::Locations,
            Section::CallSheet => DocKind::CallSheet,
            Section::Talent => DocKind::Talent,
            Section::Crew => DocKind::Crew,
            Section::Overview | Section::Sources => return None,
        })
    }

    pub fn from_doc(kind: DocKind) -> Section {
        match kind {
            DocKind::Script => Section::Script,
            DocKind::Breakdown => Section::Breakdown,
            DocKind::Lookbook => Section::Lookbook,
            DocKind::Budget => Section::Budget,
            DocKind::Shots => Section::Shots,
            DocKind::Storyboard => Section::Storyboard,
            DocKind::Schedule => Section::Schedule,
            DocKind::Equipment => Section::Equipment,
            DocKind::Locations => Section::Locations,
            DocKind::CallSheet => Section::CallSheet,
            DocKind::Talent => Section::Talent,
            DocKind::Crew => Section::Crew,
        }
    }
}

/// Grupo de navegação do índice lateral.
pub const SECTION_GROUPS: &[(&str, &[Section])] = &[
    ("projeto", &[Section::Overview]),
    (
        "desenvolvimento",
        &[Section::Script, Section::Breakdown, Section::Lookbook],
    ),
    (
        "pré-produção",
        &[
            Section::Budget,
            Section::Shots,
            Section::Storyboard,
            Section::Schedule,
            Section::Equipment,
            Section::Locations,
        ],
    ),
    ("produção", &[Section::CallSheet]),
    ("elenco & jurídico", &[Section::Talent, Section::Crew]),
    ("pesquisa", &[Section::Sources]),
];

/// Ação destrutiva aguardando confirmação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    Shot(String),
    Location(String),
    Card(String),
    Day(String),
    Link(String),
    Project(String),
    Scene(String),
    BudgetItem(String),
    Equipment(String),
    Cast(String),
    Crew(String),
    Frame(String),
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
    pub selected_scene: Option<String>,
    pub selected_budget_item: Option<String>,
    pub selected_equipment: Option<String>,
    pub selected_cast: Option<String>,
    pub selected_crew: Option<String>,
    pub selected_frame: Option<String>,
    pub query: String,
    pub shot_status: Option<ShotStatus>,
    pub shot_scene: Option<u32>,
    pub shot_group: bool,
    pub location_sort: LocationSort,
    pub show_inspector: bool,
    /// Índice lateral de documentos aberto (some em janelas estreitas).
    pub rail_open: bool,
    /// Painel de escolha do `.storyboard` do Techne para importar.
    pub storyboard_picker: bool,
    /// Cache de miniaturas dos quadros (`caminho → textura`).
    pub story_tex: std::collections::HashMap<String, Option<(eframe::egui::TextureHandle, eframe::egui::Vec2)>>,
    /// Campo temporário da decupagem (categoria selecionada + texto).
    pub breakdown_cat: usize,
    pub new_breakdown_item: String,
    pub dirty: bool,
    pub saved_at: Option<Instant>,
    pub save_error: Option<String>,
    pub undo: Vec<UndoEntry>,
    pub confirm: Option<Confirm>,
    /// False enquanto uma janela do app (paleta, configurações, ask…)
    /// estiver por cima: o modo não deve consumir teclas.
    pub keys_enabled: bool,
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
            selected_scene: None,
            selected_budget_item: None,
            selected_equipment: None,
            selected_cast: None,
            selected_crew: None,
            selected_frame: None,
            query: String::new(),
            shot_status: None,
            shot_scene: None,
            shot_group: true,
            location_sort: LocationSort::Rating,
            show_inspector: true,
            rail_open: true,
            storyboard_picker: false,
            story_tex: std::collections::HashMap::new(),
            breakdown_cat: 0,
            new_breakdown_item: String::new(),
            dirty: false,
            saved_at: None,
            save_error: None,
            undo: Vec::new(),
            confirm: None,
            keys_enabled: true,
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
        let keep = self.project.as_ref().map(|p| p.id.clone());
        let active = keep
            .and_then(|id| all.iter().find(|p| p.id == id).cloned())
            .or_else(|| all.first().cloned());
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
        self.selected_shot = None;
        self.selected_location = None;
        self.selected_card = None;
        self.selected_day = None;
        self.selected_link = None;
        self.selected_scene = None;
        self.selected_budget_item = None;
        self.selected_equipment = None;
        self.selected_cast = None;
        self.selected_crew = None;
        self.selected_frame = None;
        self.storyboard_picker = false;
        self.story_tex.clear();
        self.new_breakdown_item.clear();
        self.query.clear();
        self.shot_status = None;
        self.shot_scene = None;
        self.new_swatch.clear();
        self.new_crew_name.clear();
        self.new_crew_role.clear();
        self.new_crew_contact.clear();
        self.new_crew_ref.clear();
        self.new_reference.clear();
        self.new_link_ref.clear();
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
            self.selected_scene = None;
            self.selected_budget_item = None;
            self.selected_equipment = None;
            self.selected_cast = None;
            self.selected_crew = None;
            self.selected_frame = None;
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
        if self
            .selected_scene
            .as_ref()
            .is_some_and(|id| !p.script.scenes.iter().any(|s| &s.id == id))
        {
            self.selected_scene = None;
        }
        if self
            .selected_budget_item
            .as_ref()
            .is_some_and(|id| !p.budget_doc.items.iter().any(|i| &i.id == id))
        {
            self.selected_budget_item = None;
        }
        if self
            .selected_equipment
            .as_ref()
            .is_some_and(|id| !p.equipment.items.iter().any(|i| &i.id == id))
        {
            self.selected_equipment = None;
        }
        if self
            .selected_cast
            .as_ref()
            .is_some_and(|id| !p.cast.iter().any(|c| &c.id == id))
        {
            self.selected_cast = None;
        }
        if self
            .selected_crew
            .as_ref()
            .is_some_and(|id| !p.crew.iter().any(|c| &c.id == id))
        {
            self.selected_crew = None;
        }
        if self
            .selected_frame
            .as_ref()
            .is_some_and(|id| !p.storyboard.frames.iter().any(|f| &f.id == id))
        {
            self.selected_frame = None;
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
            Section::Script | Section::Breakdown if self.selected_scene.is_none() => {
                self.selected_scene = p.script.scenes.first().map(|s| s.id.clone());
            }
            Section::Budget if self.selected_budget_item.is_none() => {
                self.selected_budget_item = p.budget_doc.items.first().map(|i| i.id.clone());
            }
            Section::Equipment if self.selected_equipment.is_none() => {
                self.selected_equipment = p.equipment.items.first().map(|i| i.id.clone());
            }
            Section::Talent if self.selected_cast.is_none() => {
                self.selected_cast = p.cast.first().map(|c| c.id.clone());
            }
            Section::Crew if self.selected_crew.is_none() => {
                self.selected_crew = p.crew.first().map(|c| c.id.clone());
            }
            Section::Storyboard if self.selected_frame.is_none() => {
                self.selected_frame = p.storyboard.frames.first().map(|f| f.id.clone());
            }
            Section::CallSheet if self.selected_day.is_none() => {
                self.selected_day = p.days.first().map(|d| d.id.clone());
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
        }
        self.summaries.sort_by(|a, b| {
            film::fold(&a.title)
                .cmp(&film::fold(&b.title))
                .then(a.id.cmp(&b.id))
        });
    }

    /// Grava o projeto ativo agora; devolve true em sucesso.
    pub fn flush(&mut self, vault: &Vault) -> bool {
        let Some(original) = &self.project else {
            // nada aberto para gravar: não há falha a relatar
            return true;
        };
        let mut proj = original.clone();
        proj.sanitize();
        let json = proj.to_json();
        if json != self.seen_json {
            self.seen_json = json.clone();
            self.dirty = true;
        }
        if !self.dirty {
            if self.project.as_ref() != Some(&proj) {
                self.project = Some(proj);
            }
            return true;
        }
        let rel = match proj.rel_path() {
            Ok(r) => r,
            Err(e) => {
                self.save_error = Some(e);
                self.last_edit = Some(Instant::now());
                return false;
            }
        };
        match vault.write(&rel, &json) {
            Ok(()) => {
                self.project = Some(proj);
                self.dirty = false;
                self.save_error = None;
                self.saved_at = Some(Instant::now());
                self.last_edit = None;
                self.refresh_active_summary();
                true
            }
            Err(e) => {
                self.save_error = Some(e.to_string());
                // Reagenda o debounce em vez de tentar gravar a cada frame.
                self.last_edit = Some(Instant::now());
                false
            }
        }
    }

    /// Troca o filme ativo depois de gravar o atual.
    pub fn switch_project(&mut self, vault: &Vault, id: &str) {
        if self.project.as_ref().is_some_and(|p| p.id == id) {
            return;
        }
        if !self.flush(vault) {
            self.notify("Não foi possível salvar o filme atual; troca cancelada.");
            return;
        }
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
        self.confirm = None;
        self.new_project = Some(NewProjectForm::default());
    }

    fn create_project(&mut self, vault: &Vault, mut form: NewProjectForm, out: &mut Vec<FilmOut>) {
        form.title = form.title.trim().to_string();
        if form.title.is_empty() {
            form.error = Some("dê um nome ao filme.".into());
            self.new_project = Some(form);
            return;
        }
        if !self.flush(vault) {
            form.error = Some("não foi possível salvar o filme atual; tente de novo".into());
            self.new_project = Some(form);
            return;
        }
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
        if !self.flush(vault) {
            self.notify("Não foi possível salvar o filme atual; duplicação cancelada.");
            return;
        }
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
        self.new_project = None;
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
            ConfirmAction::Scene(id) => {
                if let Some(sc) = p.remove_scene(id) {
                    label = Some(format!("excluir cena {}", sc.number));
                    toast = Some("cena excluída.");
                }
            }
            ConfirmAction::BudgetItem(id) => {
                if let Some(item) = p.remove_budget_item(id) {
                    label = Some(format!("excluir linha do orçamento {}", clip(&item.description, 32)));
                    toast = Some("linha excluída.");
                }
            }
            ConfirmAction::Equipment(id) => {
                if let Some(item) = p.remove_equipment(id) {
                    label = Some(format!("excluir equipamento {}", clip(&item.name, 32)));
                    toast = Some("equipamento excluído.");
                }
            }
            ConfirmAction::Cast(id) => {
                if let Some(member) = p.remove_cast(id) {
                    label = Some(format!("excluir {}", clip(&member.name, 32)));
                    toast = Some("integrante do elenco excluído.");
                }
            }
            ConfirmAction::Crew(id) => {
                if let Some(member) = p.remove_crew(id) {
                    label = Some(format!("excluir {}", clip(&member.name, 32)));
                    toast = Some("membro da equipe excluído.");
                }
            }
            ConfirmAction::Frame(id) => {
                let pos = p.storyboard.frames.iter().position(|f| &f.id == id);
                if let Some(i) = pos {
                    let frame = p.storyboard.frames.remove(i);
                    // A imagem fica no disco: o undo restaura o quadro e ele
                    // precisa continuar abrindo; limpeza manual/exportação pode
                    // remover órfãos depois.
                    label = Some(format!("excluir quadro {}", frame.number));
                    toast = Some("quadro excluído do storyboard.");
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
            if self.undo.len() > 24 {
                self.undo.remove(0);
            }
        }
        match confirm.action {
            ConfirmAction::Shot(_) => self.selected_shot = None,
            ConfirmAction::Location(_) => self.selected_location = None,
            ConfirmAction::Card(_) => self.selected_card = None,
            ConfirmAction::Day(_) => self.selected_day = None,
            ConfirmAction::Link(_) => self.selected_link = None,
            ConfirmAction::Scene(_) => self.selected_scene = None,
            ConfirmAction::BudgetItem(_) => self.selected_budget_item = None,
            ConfirmAction::Equipment(_) => self.selected_equipment = None,
            ConfirmAction::Cast(_) => self.selected_cast = None,
            ConfirmAction::Crew(_) => self.selected_crew = None,
            ConfirmAction::Frame(_) => self.selected_frame = None,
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

fn clip(text: &str, max: usize) -> String {
    let t = text.trim().replace('\n', " ");
    if t.chars().count() <= max {
        t
    } else {
        let mut out: String = t.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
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
    fn draws_all_document_sections_with_content() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = sample();
        let sc = project.add_scene();
        if let Some(scene) = project.scene_mut(&sc) {
            scene.heading = "INT. ESTÚDIO - NOITE".into();
            scene.synopsis = "Uma cena.".into();
            scene.body = "Ação e diálogo.".into();
            scene.breakdown.cast.push("Ana".into());
        }
        let bi = project.add_budget_item();
        if let Some(item) = project.budget_item_mut(&bi) {
            item.category = "produção".into();
            item.description = "Câmera".into();
            item.rate = 500.0;
        }
        let eq = project.add_equipment();
        if let Some(item) = project.equipment_mut(&eq) {
            item.name = "Lente".into();
            item.category = "lentes".into();
        }
        let cast = project.add_cast();
        if let Some(c) = project.cast_mut(&cast) {
            c.name = "Bia".into();
            c.character = "Ela".into();
            c.scenes.push(1);
            c.minor = true;
            c.guardian = "Mãe".into();
        }
        let crew = project.add_crew();
        if let Some(m) = project.crew_mut(&crew) {
            m.name = "Caio".into();
            m.role = "som".into();
            m.signed = true;
        }
        let day_id = project.days[0].id.clone();
        if let Some(d) = project.day_mut(&day_id) {
            d.call_info.hospital_name = "Hospital".into();
            d.call_info.emergency = "192".into();
            d.call_info.shooting_call = "08:00".into();
            d.call_info.weather = "sol".into();
        }
        let img_dir = dir.path().join("Filme/teste-de-mesa/storyboard");
        std::fs::create_dir_all(&img_dir).unwrap();
        let png = image::RgbaImage::from_pixel(16, 9, image::Rgba([220, 210, 200, 255]));
        let img_path = img_dir.join("quadro 001.png");
        png.save(&img_path).unwrap();
        project.storyboard.frames.push(atrialiet_frame(
            "sb-teste",
            1,
            1,
            "Filme/teste-de-mesa/storyboard/quadro 001.png",
            &project.shots[0].id,
        ));
        project.storyboard.project_name = "Teste".into();
        project.storyboard.source = "Storyboards/Teste.storyboard".into();
        project.save(dir.path()).unwrap();
        let ctx = egui::Context::default();
        let vault = Vault::open(dir.path(), ctx);
        let p = Palette::new(&Appearance::default());
        let mut mode = FilmMode::default();
        mode.open(&vault);
        for sec in Section::ALL {
            mode.section = sec;
            mode.select_defaults();
            draw(&mut mode, &vault, p, egui::vec2(1280.0, 800.0), sec, vec![]);
            draw(&mut mode, &vault, p, egui::vec2(900.0, 700.0), sec, vec![]);
        }
    }

    fn atrialiet_frame(
        id: &str,
        scene: u32,
        number: u32,
        image: &str,
        shot_id: &str,
    ) -> ateliet_core::film::StoryboardFrame {
        ateliet_core::film::StoryboardFrame {
            id: id.into(),
            scene,
            number,
            name: "Abertura".into(),
            shot_size: "wide shot".into(),
            description: "Ela entra.".into(),
            dialogue: "— oi".into(),
            camera: "fixa".into(),
            sound: "chuva".into(),
            duration_sec: 2.0,
            image: image.into(),
            source: "Storyboards/Teste.storyboard".into(),
            source_frame_id: "f1".into(),
            shot_id: shot_id.into(),
            notes: String::new(),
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
            vec![key(egui::Key::Num6)],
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
