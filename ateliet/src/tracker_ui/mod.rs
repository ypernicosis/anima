//! The tracker as the app's fourth mode, beside writing, pictures and the
//! Journal: the atelier, a day cockpit for projects, habits and tasks.
//!
//! A project is a markdown note (`tracker: projeto`) with a milestone
//! checklist and a session log; a habit is a note with a log table; tasks are
//! the lines already written in the tracker's own note. The core
//! (`ateliet_core::tracker`) owns the formats and the arithmetic; this module
//! owns the state, the editing and the screens.

mod editor;
mod habitos;
mod hoje;
mod insights;
pub mod obra;
mod projetos;
mod semana;
mod tarefas;
pub mod widgets;

use crate::theme::Palette;
use crate::vault::Vault;
use ateliet_core::datefmt::{self, Locale};
use ateliet_core::tracker::model::{self, Cadence, Entry, Habit};
use ateliet_core::tracker::projects::{self, Project, Stage};
use ateliet_core::tracker::stats;
use ateliet_core::tracker::tasks::{self, Priority, Smart, Task};
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{self, Color32, RichText, Sense, Stroke};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration as StdDuration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Panorama,
    Today,
    Week,
    Tasks,
    Insights,
    Habits,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskView {
    List,
    Matrix,
}

/// The saved lenses of the project board. They answer the questions a
/// polymath actually asks: what is moving, what stopped, what is nearly done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProjectLens {
    Active,
    Attention,
    Nearly,
    Paused,
    Done,
    All,
    Archived,
}

impl ProjectLens {
    pub fn label(self) -> &'static str {
        match self {
            ProjectLens::Active => "Panorama",
            ProjectLens::Attention => "Retomar",
            ProjectLens::Nearly => "Quase lá",
            ProjectLens::Paused => "Pausados",
            ProjectLens::Done => "Concluídos",
            ProjectLens::All => "Tudo",
            ProjectLens::Archived => "Arquivados",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            ProjectLens::Active => crate::icons::LAYOUT_DASHBOARD,
            ProjectLens::Attention => crate::icons::HISTORY,
            ProjectLens::Nearly => crate::icons::MILESTONE,
            ProjectLens::Paused => crate::icons::PAUSE,
            ProjectLens::Done => crate::icons::CHECK,
            ProjectLens::All => crate::icons::LAYERS,
            ProjectLens::Archived => crate::icons::ARCHIVE,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProjectView {
    Board,
    List,
}

/// The card being dragged between stages, with the grab offset so the ghost
/// stays under the pointer.
#[derive(Clone, Debug)]
pub struct ProjectDrag {
    pub id: String,
    pub offset: egui::Vec2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewTaskWhen {
    Today,
    Tomorrow,
    NoDate,
}

impl NewTaskWhen {
    pub fn label(self) -> &'static str {
        match self {
            NewTaskWhen::Today => "Hoje",
            NewTaskWhen::Tomorrow => "Amanhã",
            NewTaskWhen::NoDate => "Sem data",
        }
    }
    pub fn date(self, today: NaiveDate) -> Option<NaiveDate> {
        match self {
            NewTaskWhen::Today => Some(today),
            NewTaskWhen::Tomorrow => Some(today + Duration::days(1)),
            NewTaskWhen::NoDate => None,
        }
    }
}

/// What the tracker asks the app to do.
pub enum Out {
    Toast(String),
    /// Leave the mode and open a note.
    Open(String),
    /// Open an external URL in the system browser.
    OpenUrl(String),
    /// Leave the mode and open a note at a line (a task).
    OpenTask(String, usize),
    /// Append a task to the tracker's own task note (created when missing).
    AddTask { note: String, text: String, due: Option<NaiveDate>, created: NaiveDate },
    /// Write `[ ]` or `[x]` at a task line.
    ToggleTask(String, usize, char),
    /// Files were added to the vault.
    Rescan,
    /// The app should leave the tracker mode.
    Close,
}

/// A change the undo stack can bring back.
struct Undo {
    path: String,
    source: String,
    kind: UndoKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum UndoKind {
    Habit,
    Project,
}

/// A running timer for a time habit.
struct Timer {
    habit: String,
    date: NaiveDate,
    started: Instant,
    base: f32,
}

/// A running focus timer for a project. Stopping it writes a session.
struct ProjectTimer {
    project: String,
    stage: Option<String>,
    intention: String,
    started: Instant,
}

pub struct Tracker {
    pub habits: Vec<Habit>,
    pub tab: Tab,
    /// The day the "Hoje" screen shows, and the day of the week screen.
    pub day: NaiveDate,
    pub selected: Option<String>,
    pub group: Option<String>,
    pub show_archived: bool,
    pub search: String,
    pub loaded: bool,
    pub root: Option<PathBuf>,
    pub folder: String,
    pub show_side: bool,
    pub show_inspector: bool,
    pub editor: Option<editor::HabitEditor>,
    pub entry_editor: Option<editor::EntryEditor>,
    timer: Option<Timer>,
    undo: Vec<Undo>,
    pub task_smart: Smart,
    pub task_view: TaskView,
    pub task_query: String,
    /// The one note the tracker reads tasks from. It never scans the rest of
    /// the vault: a checkbox in a reading list is not a task.
    pub task_note: String,
    pub new_task: String,
    pub new_task_when: NewTaskWhen,
    tasks: Vec<Task>,
    tasks_gen: Option<u64>,
    pub notice: Option<(String, Instant)>,
    pub collapsed: std::collections::HashSet<String>,

    // ── the atelier ────────────────────────────────────────────────────────
    pub projects: Vec<Project>,
    pub selected_project: Option<String>,
    pub project_area: Option<String>,
    pub project_lens: ProjectLens,
    pub project_view: ProjectView,
    pub project_query: String,
    pub project_folder: String,
    pub project_editor: Option<editor::ProjectEditor>,
    pub session_editor: Option<editor::SessionEditor>,
    pub project_drag: Option<ProjectDrag>,
    /// The stage under the pointer while dragging, for the drop highlight.
    pub project_drop: Option<Stage>,
    pub new_milestone: String,
    pub project_sheet: bool,
    project_timer: Option<ProjectTimer>,
    /// The project the person has entered, with the section open and the
    /// buffers being written. `None` on the portfolio.
    pub obra: Option<obra::Obra>,
}

impl Default for Tracker {
    fn default() -> Self {
        Tracker {
            habits: Vec::new(),
            tab: Tab::Panorama,
            day: datefmt::today().date(),
            selected: None,
            group: None,
            show_archived: false,
            search: String::new(),
            loaded: false,
            root: None,
            folder: model::FOLDER.to_string(),
            show_side: true,
            show_inspector: true,
            editor: None,
            entry_editor: None,
            timer: None,
            undo: Vec::new(),
            task_smart: Smart::Today,
            task_view: TaskView::List,
            task_query: String::new(),
            task_note: format!("{}/Tarefas.md", model::FOLDER),
            new_task: String::new(),
            new_task_when: NewTaskWhen::Today,
            tasks: Vec::new(),
            tasks_gen: None,
            notice: None,
            collapsed: Default::default(),
            projects: Vec::new(),
            selected_project: None,
            project_area: None,
            project_lens: ProjectLens::Active,
            project_view: ProjectView::Board,
            project_query: String::new(),
            project_folder: projects::PROJECT_FOLDER.to_string(),
            project_editor: None,
            session_editor: None,
            project_drag: None,
            project_drop: None,
            new_milestone: String::new(),
            project_sheet: false,
            project_timer: None,
            obra: None,
        }
    }
}

impl Tracker {
    // ── loading and saving ─────────────────────────────────────────────────

    pub fn open(&mut self, vault: &Vault) {
        self.loaded = false;
        self.root = Some(vault.root.clone());
        self.day = datefmt::today().date();
        self.obra = None;
        self.reload(vault);
    }

    pub fn reload(&mut self, vault: &Vault) {
        let mut paths: BTreeSet<String> = BTreeSet::new();
        let mut project_paths: BTreeSet<String> = BTreeSet::new();
        {
            let ix = vault.index.read().unwrap();
            for path in ix.page_paths() {
                if let Some(page) = ix.page(path) {
                    if ateliet_core::tracker::is_habit_page(&page.yaml) {
                        paths.insert(path.clone());
                    }
                    if ateliet_core::tracker::is_project_page(&page.yaml) {
                        project_paths.insert(path.clone());
                    }
                }
            }
        }
        // New notes may not have reached the index yet: the default folders
        // are read directly as well.
        let prefix = format!("{}/", self.folder.trim_matches('/'));
        for e in &vault.files {
            if !e.folder && e.path.to_lowercase().ends_with(".md") && e.path.starts_with(&prefix) {
                paths.insert(e.path.clone());
            }
        }
        let project_prefix = format!("{}/", self.project_folder.trim_matches('/'));
        for e in &vault.files {
            if !e.folder && e.path.to_lowercase().ends_with(".md") && e.path.starts_with(&project_prefix) {
                project_paths.insert(e.path.clone());
            }
        }
        let mut habits: Vec<Habit> = Vec::new();
        for path in paths {
            let Ok(text) = std::fs::read_to_string(vault.abs(&path)) else { continue };
            if let Some(h) = Habit::parse(path.clone(), &text) {
                habits.push(h);
            }
        }
        habits.sort_by(|a, b| a.archived.cmp(&b.archived).then(a.group.to_lowercase().cmp(&b.group.to_lowercase())).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        if self.selected.as_ref().is_none_or(|id| !habits.iter().any(|h| &h.id == id)) {
            self.selected = habits.iter().find(|h| !h.archived).map(|h| h.id.clone());
        }
        self.habits = habits;

        let mut projects: Vec<Project> = Vec::new();
        let mut project_ids: BTreeSet<String> = BTreeSet::new();
        for path in project_paths {
            let Ok(text) = std::fs::read_to_string(vault.abs(&path)) else { continue };
            if let Some(mut p) = Project::parse(path.clone(), &text) {
                // A copied note can carry the same id. The path is still the
                // identity on disk, so make the in-memory id unique.
                if !project_ids.insert(p.id.clone()) {
                    let base = p.id.clone();
                    let mut n = 2;
                    while !project_ids.insert(format!("{base}-{n}")) {
                        n += 1;
                    }
                    p.id = format!("{base}-{n}");
                }
                projects.push(p);
            }
        }
        Self::sort_projects(&mut projects);
        if self.selected_project.as_ref().is_none_or(|id| !projects.iter().any(|p| &p.id == id)) {
            self.selected_project = projects
                .iter()
                .filter(|p| p.stage.is_active() && !p.archived)
                .max_by_key(|p| p.last_worked())
                .or_else(|| projects.iter().find(|p| p.stage.is_active() && !p.archived))
                .map(|p| p.id.clone());
        }
        if self.obra.as_ref().is_some_and(|o| !projects.iter().any(|p| p.id == o.project)) {
            self.obra = None;
        }
        self.projects = projects;
        self.project_drag = None;
        self.project_drop = None;

        self.loaded = true;
        self.tasks_gen = None;
        self.undo.clear();
    }

    fn sort_projects(projects: &mut [Project]) {
        projects.sort_by(|a, b| {
            a.archived
                .cmp(&b.archived)
                .then(a.stage.order().cmp(&b.stage.order()))
                .then(b.priority.cmp(&a.priority))
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }

    fn push_undo(&mut self, id: &str) {
        if let Some(i) = self.index_habit_ro(id) {
            self.undo.push(Undo { path: self.habits[i].path.clone(), source: self.habits[i].source.clone(), kind: UndoKind::Habit });
            if self.undo.len() > 40 {
                self.undo.remove(0);
            }
        }
    }

    fn index_habit_ro(&self, id: &str) -> Option<usize> {
        self.habits.iter().position(|h| h.id == id)
    }

    /// Write one habit's note and keep its in-memory source in step.
    fn save(&mut self, vault: &Vault, id: &str) -> bool {
        let Some(i) = self.index_habit_ro(id) else { return false };
        let habit = self.habits[i].clone();
        let text = habit.render();
        match vault.write(&habit.path, &text) {
            Ok(()) => {
                self.habits[i].source = text;
                if let Some(ix) = vault.index.write().ok().as_mut() {
                    ix.update(&[habit.path.clone()]);
                }
                true
            }
            Err(e) => {
                self.notice = Some((format!("Não foi possível salvar {}: {e}", habit.name), Instant::now()));
                false
            }
        }
    }

    pub fn undo(&mut self, vault: &Vault) {
        let Some(snapshot) = self.undo.pop() else {
            self.notice = Some(("Nada para desfazer.".into(), Instant::now()));
            return;
        };
        let _ = vault.write(&snapshot.path, &snapshot.source);
        if let Some(ix) = vault.index.write().ok().as_mut() {
            ix.update(&[snapshot.path.clone()]);
        }
        match snapshot.kind {
            UndoKind::Habit => {
                if let Some(h) = self.habits.iter_mut().find(|h| h.path == snapshot.path) {
                    if let Some(parsed) = Habit::parse(snapshot.path.clone(), &snapshot.source) {
                        *h = parsed;
                    }
                }
            }
            UndoKind::Project => {
                if let Some(p) = self.projects.iter_mut().find(|p| p.path == snapshot.path) {
                    if let Some(parsed) = Project::parse(snapshot.path.clone(), &snapshot.source) {
                        *p = parsed;
                    }
                }
            }
        }
    }

    // ── actions on a habit ─────────────────────────────────────────────────

    pub fn toggle(&mut self, vault: &Vault, id: &str, date: NaiveDate) {
        self.push_undo(id);
        if let Some(i) = self.index_habit_ro(id) {
            self.habits[i].toggle(date);
            self.save(vault, id);
        }
    }

    pub fn bump(&mut self, vault: &Vault, id: &str, date: NaiveDate, sign: f32) {
        self.push_undo(id);
        if let Some(i) = self.index_habit_ro(id) {
            let step = self.habits[i].step_or_default();
            self.habits[i].bump(date, sign * step);
            self.save(vault, id);
        }
    }

    pub fn skip(&mut self, vault: &Vault, id: &str, date: NaiveDate) {
        self.push_undo(id);
        if let Some(i) = self.index_habit_ro(id) {
            if self.habits[i].skipped(date) {
                self.habits[i].entries.remove(&date);
            } else {
                self.habits[i].set_entry(date, Some(Entry::skip()));
            }
            self.save(vault, id);
        }
    }

    pub fn clear_day(&mut self, vault: &Vault, id: &str, date: NaiveDate) {
        self.push_undo(id);
        if let Some(i) = self.index_habit_ro(id) {
            self.habits[i].entries.remove(&date);
            self.save(vault, id);
        }
    }

    pub fn set_entry(&mut self, vault: &Vault, id: &str, date: NaiveDate, entry: Option<Entry>) {
        self.push_undo(id);
        if let Some(i) = self.index_habit_ro(id) {
            self.habits[i].set_entry(date, entry);
            self.save(vault, id);
        }
    }

    pub fn archive(&mut self, vault: &Vault, id: &str) {
        self.push_undo(id);
        if let Some(i) = self.index_habit_ro(id) {
            self.habits[i].archived = !self.habits[i].archived;
            self.save(vault, id);
            self.notice = Some((if self.habits[i].archived { format!("{} arquivado.", self.habits[i].name) } else { format!("{} está de volta.", self.habits[i].name) }, Instant::now()));
        }
    }

    pub fn select(&mut self, id: &str) {
        self.selected = Some(id.to_string());
    }

    // ── projects ───────────────────────────────────────────────────────────

    fn index_project_ro(&self, id: &str) -> Option<usize> {
        self.projects.iter().position(|p| p.id == id)
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    fn push_project_undo(&mut self, id: &str) {
        if let Some(i) = self.index_project_ro(id) {
            self.undo.push(Undo { path: self.projects[i].path.clone(), source: self.projects[i].source.clone(), kind: UndoKind::Project });
            if self.undo.len() > 60 {
                self.undo.remove(0);
            }
        }
    }

    /// Write one project's note and keep its in-memory source in step.
    fn save_project(&mut self, vault: &Vault, id: &str) -> bool {
        let Some(i) = self.index_project_ro(id) else { return false };
        let project = self.projects[i].clone();
        let text = project.render();
        match vault.write(&project.path, &text) {
            Ok(()) => {
                self.projects[i].source = text;
                if let Some(ix) = vault.index.write().ok().as_mut() {
                    ix.update(&[project.path.clone()]);
                }
                true
            }
            Err(e) => {
                self.notice = Some((format!("Não foi possível salvar {}: {e}", project.name), Instant::now()));
                false
            }
        }
    }

    pub fn select_project(&mut self, id: &str) {
        self.selected_project = Some(id.to_string());
    }

    pub fn move_project(&mut self, vault: &Vault, id: &str, stage: Stage) {
        let Some(i) = self.index_project_ro(id) else { return };
        if self.projects[i].stage == stage {
            return;
        }
        self.push_project_undo(id);
        self.projects[i].stage = stage;
        let name = self.projects[i].name.clone();
        if self.save_project(vault, id) {
            if stage == Stage::Done {
                self.notice = Some((format!("{name} está no mundo."), Instant::now()));
            } else if stage == Stage::Paused {
                self.notice = Some((format!("{name} guardado para depois."), Instant::now()));
            } else {
                self.notice = Some((format!("{name} → {}.", stage.label()), Instant::now()));
            }
        }
    }

    pub fn toggle_milestone(&mut self, vault: &Vault, id: &str, index: usize) {
        self.push_project_undo(id);
        if let Some(i) = self.index_project_ro(id) {
            self.projects[i].toggle_milestone(index);
            self.save_project(vault, id);
        }
    }

    /// Mark the next unfinished milestone and move the eye to the next one.
    pub fn finish_step(&mut self, vault: &Vault, id: &str) {
        let Some(i) = self.index_project_ro(id) else { return };
        let Some((index, _)) = self.projects[i].next_step() else { return };
        self.push_project_undo(id);
        let next = self.projects[i].complete_step(index);
        let name = self.projects[i].name.clone();
        let done = self.projects[i].done_milestones();
        let total = self.projects[i].milestones.len();
        self.save_project(vault, id);
        self.notice = Some((step_notice(&name, done, total, next.as_deref()), Instant::now()));
    }

    pub fn add_milestone(&mut self, vault: &Vault, id: &str, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        self.push_project_undo(id);
        if let Some(i) = self.index_project_ro(id) {
            self.projects[i].add_milestone(text);
            self.save_project(vault, id);
        }
    }

    pub fn remove_milestone(&mut self, vault: &Vault, id: &str, index: usize) {
        self.push_project_undo(id);
        if let Some(i) = self.index_project_ro(id) {
            self.projects[i].remove_milestone(index);
            self.save_project(vault, id);
        }
    }

    pub fn add_session(&mut self, vault: &Vault, id: &str, date: NaiveDate, minutes: u32, note: &str) {
        self.add_session_on(vault, id, date, minutes, None, note);
    }

    pub fn add_session_on(&mut self, vault: &Vault, id: &str, date: NaiveDate, minutes: u32, stage: Option<&str>, note: &str) {
        if minutes == 0 {
            return;
        }
        self.push_project_undo(id);
        if let Some(i) = self.index_project_ro(id) {
            self.projects[i].add_session_on(date, minutes, stage, note);
            let name = self.projects[i].name.clone();
            self.save_project(vault, id);
            self.notice = Some((format!("{minutes} min em {name}."), Instant::now()));
        }
    }

    pub fn remove_session(&mut self, vault: &Vault, id: &str, index: usize) {
        self.push_project_undo(id);
        if let Some(i) = self.index_project_ro(id) {
            self.projects[i].remove_session(index);
            self.save_project(vault, id);
        }
    }

    pub fn archive_project(&mut self, vault: &Vault, id: &str) {
        let Some(i) = self.index_project_ro(id) else { return };
        self.push_project_undo(id);
        self.projects[i].archived = !self.projects[i].archived;
        let name = self.projects[i].name.clone();
        let archived = self.projects[i].archived;
        self.save_project(vault, id);
        self.notice = Some((if archived { format!("{name} arquivado.") } else { format!("{name} está de volta.") }, Instant::now()));
    }

    // ── project timer ──────────────────────────────────────────────────────

    pub fn project_timer_running(&self, id: &str) -> bool {
        self.project_timer.as_ref().is_some_and(|t| t.project == id)
    }

    pub fn project_timer_seconds(&self) -> Option<f32> {
        self.project_timer.as_ref().map(|t| t.started.elapsed().as_secs_f32())
    }

    pub fn toggle_project_timer(&mut self, vault: &Vault, id: &str) {
        if self.project_timer_running(id) {
            self.stop_project_timer(vault);
            return;
        }
        self.start_project_timer(vault, id, None, "");
    }

    /// Start a focus session on a project, optionally on a stage and with an
    /// intention. Any other timer is closed first, recording its time.
    pub fn start_project_timer(&mut self, vault: &Vault, id: &str, stage: Option<&str>, intention: &str) {
        if self.timer.is_some() {
            self.stop_timer(vault);
        }
        self.stop_project_timer(vault);
        if self.index_project_ro(id).is_none() {
            return;
        }
        self.project_timer = Some(ProjectTimer {
            project: id.to_string(),
            stage: stage.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
            intention: intention.trim().to_string(),
            started: Instant::now(),
        });
    }

    pub fn project_timer_stage(&self) -> Option<&str> {
        self.project_timer.as_ref().and_then(|t| t.stage.as_deref())
    }

    pub fn project_timer_intention(&self) -> Option<&str> {
        self.project_timer.as_ref().map(|t| t.intention.as_str()).filter(|s| !s.is_empty())
    }

    pub fn stop_project_timer(&mut self, vault: &Vault) {
        let Some(t) = self.project_timer.take() else { return };
        let secs = t.started.elapsed().as_secs_f32();
        if secs < 5.0 {
            return;
        }
        let id = t.project;
        let minutes = (secs / 60.0).round().max(1.0) as u32;
        let note = if t.intention.trim().is_empty() { "Sessão cronometrada".to_string() } else { t.intention.clone() };
        self.add_session_on(vault, &id, datefmt::today().date(), minutes, t.stage.as_deref(), &note);
    }

    // ── project views ──────────────────────────────────────────────────────

    pub fn project_areas(&self) -> Vec<(String, egui::Color32, usize)> {
        let mut areas: Vec<(String, egui::Color32, usize)> = Vec::new();
        for p in self.projects.iter().filter(|p| !p.archived) {
            let color = widgets::color(&projects::area_color(&p.area), egui::Color32::GRAY);
            match areas.iter_mut().find(|(name, _, _)| name == &p.area) {
                Some((_, _, n)) => *n += 1,
                None => areas.push((p.area.clone(), color, 1)),
            }
        }
        areas.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        areas
    }

    pub fn filtered_projects(&self, today: NaiveDate) -> Vec<String> {
        let q = model::normalize(self.project_query.trim());
        let mut list: Vec<String> = self
            .projects
            .iter()
            .filter(|p| {
                let lens = match self.project_lens {
                    ProjectLens::Active => p.stage.is_active() && !p.archived,
                    ProjectLens::Attention => p.needs_attention(today) && !p.archived,
                    ProjectLens::Nearly => p.stage.is_active() && !p.archived && p.progress() >= 0.7,
                    ProjectLens::Paused => p.stage == Stage::Paused && !p.archived,
                    ProjectLens::Done => p.stage == Stage::Done && !p.archived,
                    ProjectLens::All => !p.archived,
                    ProjectLens::Archived => p.archived,
                };
                let area = self.project_area.as_ref().is_none_or(|a| &p.area == a);
                let query = q.is_empty()
                    || model::normalize(&p.name).contains(&q)
                    || model::normalize(&p.area).contains(&q)
                    || p.milestones.iter().any(|m| model::normalize(&m.text).contains(&q));
                lens && area && query
            })
            .map(|p| p.id.clone())
            .collect();
        list.sort_by_key(|id| {
            self.projects
                .iter()
                .find(|p| &p.id == id)
                .map(|p| (p.stage.order(), std::cmp::Reverse(p.priority.rank()), p.name.to_lowercase()))
                .unwrap_or((0, std::cmp::Reverse(0), String::new()))
        });
        list
    }

    /// Projects that deserve a line in today's cockpit: the ones that have
    /// been waiting longest, weighted by priority.
    pub fn project_focus(&self, today: NaiveDate, limit: usize) -> Vec<String> {
        let mut list: Vec<&Project> = self
            .projects
            .iter()
            .filter(|p| !p.archived && p.stage.is_active())
            .collect();
        list.sort_by_key(|p| {
            let quiet = p.quiet_days(today).min(60);
            let due = p.due.map(|d| (d - today).num_days()).unwrap_or(90);
            let overdue = if due < 0 { 100 } else { 0 };
            let no_step = if p.next_step().is_none() { 28 } else { 0 };
            (std::cmp::Reverse(quiet * 2 + p.priority.rank() as i64 * 12 + overdue - due.min(30) / 3 + no_step), p.name.to_lowercase())
        });
        list.into_iter().take(limit.max(1)).map(|p| p.id.clone()).collect()
    }

    // ── creating and editing projects ──────────────────────────────────────

    pub fn new_project(&mut self, today: NaiveDate) {
        self.project_editor = Some(editor::ProjectEditor::new(today));
    }

    pub fn new_project_from_template(&mut self, today: NaiveDate, key: &str) {
        self.project_editor = Some(editor::ProjectEditor::from_template(today, key));
    }

    pub fn edit_project(&mut self, id: &str) {
        if let Some(p) = self.project(id) {
            self.project_editor = Some(editor::ProjectEditor::from_project(p));
        }
    }

    fn unique_project_path(&self, vault: &Vault, name: &str) -> String {
        let safe: String = name.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }).collect();
        let safe = safe.trim().trim_matches('.').trim();
        let stem = if safe.is_empty() { "Projeto" } else { safe };
        vault.available_path(&format!("{}/{stem}", self.project_folder.trim_matches('/')), "md")
    }

    /// Save the project form: a new note or an edited one.
    pub fn save_project_editor(&mut self, vault: &Vault) -> bool {
        let Some(mut ed) = self.project_editor.take() else { return false };
        if !ed.valid() {
            self.project_editor = Some(ed);
            return false;
        }
        if let Some(id) = ed.editing.clone() {
            if let Some(i) = self.index_project_ro(&id) {
                self.push_project_undo(&id);
                let p = &mut self.projects[i];
                p.name = ed.name.trim().to_string();
                p.area = if ed.area.trim().is_empty() { "Geral".into() } else { ed.area.trim().to_string() };
                p.stage = ed.stage;
                p.priority = ed.priority;
                p.due = ed.due_date();
                p.description = ed.description.trim().to_string();
                p.explicit_progress = ed.progress_value();
                p.color = ed.color.clone();
                p.icon = ed.icon.clone();
                self.save_project(vault, &id);
                self.selected_project = Some(id);
                return true;
            }
            return false;
        }
        let name = ed.name.trim().to_string();
        let path = self.unique_project_path(vault, &name);
        let mut p = if let Some(key) = ed.template.as_deref() {
            projects::template(key)
                .map(|t| Project::from_template(path.clone(), &name, t, ed.created))
                .unwrap_or_else(|| Project::new(path.clone(), &name, &ed.area, ed.created))
        } else {
            Project::new(path.clone(), &name, &ed.area, ed.created)
        };
        // The form wins over the template's defaults.
        p.area = if ed.area.trim().is_empty() { "Geral".into() } else { ed.area.trim().to_string() };
        p.stage = ed.stage;
        p.priority = ed.priority;
        p.due = ed.due_date();
        p.description = ed.description.trim().to_string();
        p.explicit_progress = ed.progress_value();
        p.color = ed.color.clone();
        p.icon = ed.icon.clone();
        // Two projects can share a name; their ids cannot.
        if self.projects.iter().any(|x| x.id == p.id) {
            let base = p.id.clone();
            let mut n = 2;
            while self.projects.iter().any(|x| x.id == format!("{base}-{n}")) {
                n += 1;
            }
            p.id = format!("{base}-{n}");
        }
        let text = p.render();
        if let Err(e) = vault.write(&path, &text) {
            ed.error = Some(format!("Não foi possível criar a nota: {e}"));
            self.project_editor = Some(ed);
            return false;
        }
        p.source = text;
        self.selected_project = Some(p.id.clone());
        self.projects.push(p);
        Self::sort_projects(&mut self.projects);
        if let Some(ix) = vault.index.write().ok().as_mut() {
            ix.update(&[path]);
        }
        self.tasks_gen = None;
        self.notice = Some((format!("{name} entrou no ateliê."), Instant::now()));
        true
    }

    pub fn export_projects_csv(&mut self, vault: &Vault) -> Result<String, String> {
        let text = projects::csv(&self.projects);
        let path = format!("{}/projetos.csv", self.folder.trim_matches('/'));
        vault.write(&path, &text).map_err(|e| e.to_string())?;
        Ok(path)
    }

    /// Write this month's atelier review, or return the existing one.
    pub fn write_project_review(&mut self, vault: &Vault, today: NaiveDate) -> Option<String> {
        let text = projects::review_note(&self.projects, today);
        let path = format!("{}/Revisões/{}-{:02}-atelie.md", self.folder.trim_matches('/'), today.year(), today.month());
        if !vault.abs(&path).is_file() {
            if let Err(e) = vault.write(&path, &text) {
                self.notice = Some((format!("Não foi possível escrever a revisão: {e}"), Instant::now()));
                return None;
            }
            if let Some(ix) = vault.index.write().ok().as_mut() {
                ix.update(&[path.clone()]);
            }
        }
        Some(path)
    }

    // ── the timer ──────────────────────────────────────────────────────────

    pub fn timer_running(&self, id: &str) -> bool {
        self.timer.as_ref().is_some_and(|t| t.habit == id)
    }

    pub fn timer_seconds(&self) -> Option<f32> {
        self.timer.as_ref().map(|t| t.started.elapsed().as_secs_f32() + 0.0)
    }

    pub fn timer_active(&self) -> bool {
        self.timer.is_some()
    }

    pub fn toggle_timer(&mut self, vault: &Vault, id: &str, date: NaiveDate) {
        if self.timer_running(id) {
            self.stop_timer(vault);
            return;
        }
        if self.timer.is_some() {
            self.stop_timer(vault);
        }
        let Some(i) = self.index_habit_ro(id) else { return };
        let h = &self.habits[i];
        if !is_time_unit(&h.unit) {
            return;
        }
        self.timer = Some(Timer { habit: id.to_string(), date, started: Instant::now(), base: h.value(date) });
    }

    pub fn stop_timer(&mut self, vault: &Vault) {
        let Some(t) = self.timer.take() else { return };
        let secs = t.started.elapsed().as_secs_f32();
        if secs < 5.0 {
            return;
        }
        let Some(i) = self.index_habit_ro(&t.habit) else { return };
        let unit = model::normalize(&self.habits[i].unit);
        let amount = if matches!(unit.as_str(), "h" | "hora" | "horas") { (secs / 3600.0 * 100.0).round() / 100.0 } else { (secs / 60.0).max(1.0).round() };
        self.push_undo(&t.habit);
        let mut note = self.habits[i].entries.get(&t.date).map(|e| e.note.clone()).unwrap_or_default();
        if self.habits[i].value(t.date) == 0.0 && note.is_empty() {
            note.clear();
        }
        let value = t.base.max(self.habits[i].value(t.date)) + amount;
        self.habits[i].set_entry(t.date, Some(Entry { value, skip: false, note }));
        let name = self.habits[i].name.clone();
        self.save(vault, &t.habit);
        self.notice = Some((format!("{} min registrados em {name}.", (secs / 60.0).max(1.0).round() as u32), Instant::now()));
    }

    // ── tasks ──────────────────────────────────────────────────────────────

    pub fn tasks(&mut self, vault: &Vault) -> &[Task] {
        let generation = vault.index.read().unwrap().generation;
        if self.tasks_gen != Some(generation) {
            let path = self.task_note.clone();
            let list = {
                let ix = vault.index.read().unwrap();
                tasks::collect(&ix, &path)
            };
            self.tasks = list;
            self.tasks_gen = Some(generation);
        }
        &self.tasks
    }

    pub fn task_note_exists(&self, vault: &Vault) -> bool {
        vault.abs(&self.task_note).is_file()
    }

    pub fn task_counts(&mut self, vault: &Vault, today: NaiveDate) -> (usize, usize, usize) {
        let list = self.tasks(vault);
        let today_n = list.iter().filter(|t| t.is_today(today)).count();
        let overdue = list.iter().filter(|t| t.is_overdue(today)).count();
        let open = list.iter().filter(|t| t.is_open()).count();
        (today_n, overdue, open)
    }

    // ── creating habits ────────────────────────────────────────────────────

    pub fn new_habit(&mut self, today: NaiveDate) {
        self.editor = Some(editor::HabitEditor::new(today, self.group.clone()));
    }

    pub fn edit_habit(&mut self, id: &str) {
        if let Some(h) = self.habits.iter().find(|h| h.id == id) {
            self.editor = Some(editor::HabitEditor::from_habit(h));
        }
    }

    fn unique_path(&self, vault: &Vault, name: &str) -> String {
        let safe: String = name.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }).collect();
        let safe = safe.trim().trim_matches('.').trim();
        let stem = if safe.is_empty() { "Hábito" } else { safe };
        vault.available_path(&format!("{}/{stem}", self.folder.trim_matches('/')), "md")
    }

    /// Save the editor: a new note or an edited one. Returns false when the
    /// form is not valid (the editor shows why).
    pub fn save_editor(&mut self, vault: &Vault) -> bool {
        let Some(mut ed) = self.editor.take() else { return false };
        if !ed.valid() {
            self.editor = Some(ed);
            return false;
        }
        if let Some(id) = ed.editing.clone() {
            if let Some(i) = self.index_habit_ro(&id) {
                let old_name = self.habits[i].name.clone();
                self.push_undo(&id);
                let h = &mut self.habits[i];
                h.name = ed.name.trim().to_string();
                h.group = if ed.group.trim().is_empty() { "Geral".into() } else { ed.group.trim().to_string() };
                h.color = ed.color.clone();
                h.icon = ed.icon.clone();
                h.cadence = ed.cadence();
                h.target = ed.target.max(0.01);
                h.unit = ed.unit.trim().to_string();
                h.step = ed.step.max(0.01).min(h.target.max(0.01));
                h.start = ed.start_date().unwrap_or(ed.start);
                h.description = ed.description.trim().to_string();
                let _ = old_name;
                self.save(vault, &id);
                self.selected = Some(id);
                return true;
            }
        }
        let name = ed.name.trim().to_string();
        if self.habits.iter().any(|h| h.name.eq_ignore_ascii_case(&name) && !h.archived) {
            ed.error = Some("Já existe um hábito com esse nome.".into());
            self.editor = Some(ed);
            return false;
        }
        let path = self.unique_path(vault, &name);
        let mut h = Habit::new(path.clone(), &name, &ed.group, ed.start_date().unwrap_or(ed.start));
        h.color = ed.color.clone();
        h.icon = ed.icon.clone();
        h.cadence = ed.cadence();
        h.target = ed.target.max(0.01);
        h.unit = ed.unit.trim().to_string();
        h.step = ed.step.max(0.01).min(h.target.max(0.01));
        h.description = ed.description.trim().to_string();
        let text = h.render();
        if let Err(e) = vault.write(&path, &text) {
            ed.error = Some(format!("Não foi possível criar a nota: {e}"));
            self.editor = Some(ed);
            return false;
        }
        h.source = text;
        self.selected = Some(h.id.clone());
        self.habits.push(h);
        self.sort_habits();
        if let Some(ix) = vault.index.write().ok().as_mut() {
            ix.update(&[path]);
        }
        self.tasks_gen = None;
        true
    }

    fn sort_habits(&mut self) {
        self.habits.sort_by(|a, b| a.archived.cmp(&b.archived).then(a.group.to_lowercase().cmp(&b.group.to_lowercase())).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    }

    pub fn create_suggestion(&mut self, vault: &Vault, s: &Suggestion) {
        if self.habits.iter().any(|h| h.name.eq_ignore_ascii_case(s.name) && !h.archived) {
            self.notice = Some((format!("{} já está na rotina.", s.name), Instant::now()));
            return;
        }
        let path = self.unique_path(vault, s.name);
        let mut h = Habit::new(path.clone(), s.name, s.group, self.day);
        h.icon = s.icon.into();
        h.color = s.color.into();
        h.cadence = Cadence::parse(s.cadence);
        h.target = s.target;
        h.unit = s.unit.into();
        h.step = s.step.max(0.01).min(h.target.max(0.01));
        h.description = s.description.into();
        let text = h.render();
        if vault.write(&path, &text).is_ok() {
            h.source = text;
            self.selected = Some(h.id.clone());
            self.habits.push(h);
            self.sort_habits();
            if let Some(ix) = vault.index.write().ok().as_mut() {
                ix.update(&[path]);
            }
            self.notice = Some((format!("{} entrou na rotina.", s.name), Instant::now()));
        }
    }

    pub fn export_csv(&mut self, vault: &Vault) -> Result<String, String> {
        let text = model::csv(&self.habits);
        let path = format!("{}/habitos.csv", self.folder.trim_matches('/'));
        vault.write(&path, &text).map_err(|e| e.to_string())?;
        Ok(path)
    }

    // ── filtered lists ─────────────────────────────────────────────────────

    fn matches_search(&self, h: &Habit) -> bool {
        let q = self.search.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        model::normalize(&h.name).contains(&model::normalize(&q)) || model::normalize(&h.group).contains(&model::normalize(&q))
    }

    pub fn groups(&self) -> Vec<(String, Color32, usize)> {
        let mut groups: Vec<(String, Color32, usize)> = Vec::new();
        for h in self.habits.iter().filter(|h| !h.archived) {
            if !self.matches_search(h) {
                continue;
            }
            match groups.iter_mut().find(|(g, _, _)| g == &h.group) {
                Some((_, _, n)) => *n += 1,
                None => groups.push((h.group.clone(), widgets::color(&h.color, Color32::GRAY), 1)),
            }
        }
        groups.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        groups
    }

    /// The habits that belong on `day` (and pass the filters), grouped for the
    /// day screen. Within a group, pending first, then done; each keeps the
    /// note order (group, name).
    pub fn day_groups(&self, day: NaiveDate) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for h in &self.habits {
            if h.archived && !self.show_archived {
                continue;
            }
            if h.start > day {
                continue;
            }
            if self.group.as_ref().is_some_and(|g| &h.group != g) {
                continue;
            }
            if !self.matches_search(h) {
                continue;
            }
            if h.cadence.quota().is_none() && !h.cadence.due_on(day, h.start) {
                continue;
            }
            match out.iter_mut().find(|(g, _)| g == &h.group) {
                Some((_, list)) => list.push(h.id.clone()),
                None => out.push((h.group.clone(), vec![h.id.clone()])),
            }
        }
        // pending before done, preserving name order inside each half
        let mut lists: Vec<(String, Vec<String>)> = out;
        for (_, ids) in &mut lists {
            ids.sort_by_key(|id| {
                let h = self.habits.iter().find(|h| &h.id == id);
                h.map(|h| (h.met(day) || h.skipped(day)) as u8).unwrap_or(0)
            });
        }
        lists
    }

    pub fn day_counts(&self, day: NaiveDate) -> (usize, usize) {
        let mut done = 0;
        let mut total = 0;
        for h in &self.habits {
            if h.archived && !self.show_archived {
                continue;
            }
            if h.start > day {
                continue;
            }
            if self.group.as_ref().is_some_and(|g| &h.group != g) || !self.matches_search(h) {
                continue;
            }
            if h.cadence.quota().is_none() && !h.cadence.due_on(day, h.start) {
                continue;
            }
            total += 1;
            if h.met(day) || h.skipped(day) {
                done += 1;
            }
        }
        (done, total)
    }

    pub fn filtered_habits(&self) -> Vec<String> {
        let mut list: Vec<String> = self
            .habits
            .iter()
            .filter(|h| (self.show_archived || !h.archived) && self.group.as_ref().is_none_or(|g| &h.group == g) && self.matches_search(h))
            .map(|h| h.id.clone())
            .collect();
        list.sort_by_key(|id| {
            let h = self.habits.iter().find(|h| &h.id == id);
            h.map(|h| (h.archived as u8, h.group.to_lowercase(), h.name.to_lowercase())).unwrap_or((0, String::new(), String::new()))
        });
        list
    }

    pub fn habit(&self, id: &str) -> Option<&Habit> {
        self.habits.iter().find(|h| h.id == id)
    }

    pub fn archived_count(&self) -> usize {
        self.habits.iter().filter(|h| h.archived).count()
    }

    // ── review note ────────────────────────────────────────────────────────

    pub fn write_review(&mut self, vault: &Vault, week: NaiveDate) -> Option<String> {
        let start = model::week_start(week);
        let today = datefmt::today().date();
        let text = stats::review_note(&self.habits, start, today);
        let iso = start.iso_week();
        let path = format!("{}/Revisões/{}-W{:02}.md", self.folder.trim_matches('/'), iso.year(), iso.week());
        if !vault.abs(&path).exists() {
            if let Err(e) = vault.write(&path, &text) {
                self.notice = Some((format!("Não foi possível escrever a revisão: {e}"), Instant::now()));
                return None;
            }
        }
        Some(path)
    }

    // ── the screen ─────────────────────────────────────────────────────────

    pub fn ui(&mut self, ui: &mut egui::Ui, vault: &Vault, p: Palette, locale: &str) -> Vec<Out> {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        let loc = datefmt::locale(if locale.to_ascii_lowercase().starts_with("pt") { locale } else { "pt" });
        let mut out = Vec::new();
        if !self.loaded {
            self.reload(vault);
        }
        let today = datefmt::today().date();
        let width = ctx.input(|i| i.viewport_rect()).width();
        // With a wallpaper, the mode's rounded paper card is drawn behind
        // these panels; they stay transparent so there is only one surface.
        let chrome_fill = if p.wallpaper { egui::Color32::TRANSPARENT } else { p.bg_secondary };
        let page_fill = if p.wallpaper { egui::Color32::TRANSPARENT } else { p.bg };
        let wide = width >= 1040.0;
        let very_wide = width >= 1240.0;
        // Only show a panel toggle when the panel can actually appear: the
        // board gives way to the inspector on medium windows, and both fit
        // only on a very wide one.
        let left_toggle = if self.tab == Tab::Panorama { wide && (width < 1380.0 || width >= 1620.0) } else { wide };
        let right_toggle = if self.tab == Tab::Panorama { width >= 1380.0 } else { very_wide };

        // mode bar
        let mut close = false;
        let mut back_obra = false;
        let mut toggle_side = false;
        let mut toggle_inspector = false;
        egui::Panel::top("tracker-head").exact_size(54.0).frame(egui::Frame::new().fill(chrome_fill).inner_margin(egui::Margin { left: 16, right: 12, top: 8, bottom: 8 })).show(ui, |ui| {
            let clip = ui.clip_rect();
            ui.painter().hline(clip.x_range(), clip.bottom() - 0.5, Stroke::new(1.0_f32, p.border));
            ui.horizontal_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 14.0, p.accent_soft);
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, crate::icons::TARGET, crate::kit::icon_font(16.0), p.accent_strong);
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Ateliê").font(crate::kit::bold(16.0)).color(p.text));
                    ui.label(RichText::new("projetos, hábitos e tarefas").font(crate::kit::medium(9.5)).color(p.faint));
                });
                if self.obra.is_some() {
                    if crate::kit::icon_button(ui, crate::icons::ARROW_LEFT, "Voltar ao panorama (Esc)", false, p).clicked() {
                        back_obra = true;
                    }
                    ui.add_space(2.0);
                }
                ui.add_space(18.0);
                for tab in TAB_ORDER {
                    let (glyph, label) = tab_face(tab);
                    if widgets::tab(ui, glyph, label, self.tab == tab, p).clicked() {
                        self.tab = tab;
                        if tab == Tab::Today {
                            self.day = today;
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if crate::kit::icon_button(ui, crate::icons::X, "Voltar à escrita (Esc)", false, p).clicked() {
                        close = true;
                    }
                    if right_toggle {
                        if crate::kit::icon_button(ui, crate::icons::PANEL_RIGHT, "Mostrar ou esconder o painel", self.show_inspector, p).clicked() {
                            toggle_inspector = true;
                        }
                    }
                    if left_toggle {
                        if crate::kit::icon_button(ui, crate::icons::PANEL_LEFT, if self.tab == Tab::Panorama { "Mostrar ou esconder as frentes" } else { "Mostrar ou esconder os hábitos" }, self.show_side, p).clicked() {
                            toggle_side = true;
                        }
                    }
                    if !self.undo.is_empty() && crate::kit::icon_button(ui, crate::icons::UNDO_2, "Desfazer (Ctrl+Z)", false, p).clicked() {
                        self.undo(vault);
                    }
                    if let Some(secs) = self.timer_seconds() {
                        let name = self.timer.as_ref().and_then(|t| self.habits.iter().find(|h| h.id == t.habit)).map(|h| h.name.clone()).unwrap_or_default();
                        let label = format!("{}  {}  {}", crate::icons::TIMER, widgets::duration_label(secs), name);
                        let r = ui.add(egui::Button::new(RichText::new(label).font(crate::kit::medium(12.0)).color(p.text)).fill(p.accent_soft).stroke(Stroke::new(1.0_f32, p.accent_strong)).corner_radius(16.0).min_size(egui::vec2(0.0, 26.0)));
                        if r.clicked() {
                            self.stop_timer(vault);
                        }
                        ctx.request_repaint_after(StdDuration::from_millis(500));
                    } else if let Some(secs) = self.project_timer_seconds() {
                        let name = self.project_timer.as_ref().and_then(|t| self.project(&t.project)).map(|p| p.name.clone()).unwrap_or_default();
                        let label = format!("{}  {}  {}", crate::icons::FOCUS, widgets::duration_label(secs), name);
                        let r = ui.add(egui::Button::new(RichText::new(label).font(crate::kit::medium(12.0)).color(p.text)).fill(p.accent_soft).stroke(Stroke::new(1.0_f32, p.accent_strong)).corner_radius(16.0).min_size(egui::vec2(0.0, 26.0)));
                        if r.clicked() {
                            self.stop_project_timer(vault);
                        }
                        ctx.request_repaint_after(StdDuration::from_millis(500));
                    }
                    if self.day != today && matches!(self.tab, Tab::Today | Tab::Week) {
                        if crate::kit::button(ui, Some(crate::icons::CALENDAR_CHECK), "Hoje", p).clicked() {
                            self.day = today;
                        }
                    }
                });
            });
        });
        if close {
            out.push(Out::Close);
        }
        if back_obra {
            self.close_obra(vault);
        }
        if toggle_side {
            self.show_side = !self.show_side;
        }
        if toggle_inspector {
            self.show_inspector = !self.show_inspector;
        }

        let in_obra = self.obra.is_some() && self.tab == Tab::Panorama;
        let inspector_visible = if in_obra {
            false
        } else if self.tab == Tab::Panorama {
            self.show_inspector && width >= 1380.0
        } else {
            self.show_inspector && very_wide
        };
        // On the board, the left panel gives way to the project inspector on
        // medium windows; both only fit comfortably on a very wide one.
        let side_visible = if in_obra {
            false
        } else if self.tab == Tab::Panorama {
            self.show_side && wide && (!inspector_visible || width >= 1620.0)
        } else {
            self.show_side && wide
        };
        let force_sheet = std::env::var("ATELIET_TRACKER_SHEET").as_deref() == Ok("1");
        if self.tab == Tab::Panorama && width >= 1380.0 && !force_sheet {
            self.project_sheet = false;
        }
        if side_visible {
            egui::Panel::left("tracker-side").exact_size(238.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(chrome_fill).inner_margin(egui::Margin { left: 12, right: 12, top: 12, bottom: 10 })).show(ui, |ui| {
                let clip = ui.clip_rect();
                ui.painter().vline(clip.right() - 0.5, clip.y_range(), Stroke::new(1.0_f32, p.border));
                if self.tab == Tab::Panorama {
                    projetos::side_ui(self, ui, vault, p, today, &mut out);
                } else {
                    self.side_ui(ui, vault, p, today, &mut out);
                }
            });
        }

        if matches!(self.tab, Tab::Today | Tab::Panorama) && inspector_visible {
            egui::Panel::right("tracker-inspector").exact_size(296.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(chrome_fill).inner_margin(egui::Margin { left: 14, right: 14, top: 12, bottom: 10 })).show(ui, |ui| {
                let clip = ui.clip_rect();
                ui.painter().vline(clip.left() + 0.5, clip.y_range(), Stroke::new(1.0_f32, p.border));
                if self.tab == Tab::Panorama {
                    projetos::inspector_ui(self, ui, vault, p, today, &mut out);
                } else {
                    self.inspector_ui(ui, vault, p, loc, &mut out);
                }
            });
        } else if self.tab == Tab::Panorama && !in_obra && self.project_sheet && self.selected_project.is_some() {
            egui::Panel::right("tracker-project-sheet").exact_size(324.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(chrome_fill).inner_margin(egui::Margin { left: 14, right: 14, top: 12, bottom: 10 })).show(ui, |ui| {
                let clip = ui.clip_rect();
                ui.painter().vline(clip.left() + 0.5, clip.y_range(), Stroke::new(1.0_f32, p.border));
                projetos::inspector_ui(self, ui, vault, p, today, &mut out);
            });
        }

        egui::CentralPanel::default().frame(egui::Frame::new().fill(page_fill)).show(ui, |ui| {
            // The work has its own scroll, per section: entering it must not
            // inherit the board's offset, and each chapter starts at its top.
            let scroll_salt = if self.tab == Tab::Panorama {
                match &self.obra {
                    Some(o) => format!("obra:{}:{:?}", o.project, o.section),
                    None => format!("tracker:{:?}", self.tab),
                }
            } else {
                format!("tracker:{:?}", self.tab)
            };
            let reset_scroll = self.tab == Tab::Panorama && self.obra.as_ref().is_some_and(|o| o.scroll_top);
            let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(scroll_salt);
            if reset_scroll {
                scroll = scroll.vertical_scroll_offset(0.0);
                if let Some(o) = &mut self.obra {
                    o.scroll_top = false;
                }
            }
            scroll.show(ui, |ui| {
                let avail = ui.available_width();
                let max_w = if self.obra.is_some() && self.tab == Tab::Panorama { 1180.0 } else if self.tab == Tab::Panorama { 1560.0 } else { 1060.0 };
                let w = (avail - 32.0).clamp(320.0, max_w);
                let side = ((avail - w) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.set_max_width(w);
                        ui.add_space(18.0);
                        match self.tab {
                            Tab::Panorama if self.obra.is_some() => obra::ui(self, ui, vault, p, today, &mut out),
                            Tab::Panorama => projetos::ui(self, ui, vault, p, loc, today, &mut out),
                            Tab::Today => hoje::ui(self, ui, vault, p, loc, today, &mut out),
                            Tab::Week => semana::ui(self, ui, vault, p, loc, today, &mut out),
                            Tab::Tasks => tarefas::ui(self, ui, vault, p, loc, today, &mut out),
                            Tab::Insights => insights::ui(self, ui, vault, p, loc, today, &mut out),
                            Tab::Habits => habitos::ui(self, ui, vault, p, loc, today, &mut out),
                        }
                        ui.add_space(30.0);
                    });
                });
            });
        });

        // editors float above the screens
        editor::habit_editor(ctx, self, vault, p, loc, &mut out);
        editor::entry_editor(ctx, self, vault, p, loc, &mut out);
        editor::project_editor(ctx, self, vault, p, loc, &mut out);
        editor::session_editor(ctx, self, vault, p, loc, &mut out);
        self.obra_tick(vault);

        if let Some((text, _)) = self.notice.take() {
            out.push(Out::Toast(text));
        }

        self.keys(ctx, vault, today, &mut out);
        out
    }

    fn keys(&mut self, ctx: &egui::Context, vault: &Vault, today: NaiveDate, out: &mut Vec<Out>) {
        if self.editor.is_some() || self.entry_editor.is_some() || self.project_editor.is_some() || self.session_editor.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.editor = None;
                self.entry_editor = None;
                self.project_editor = None;
                self.session_editor = None;
            }
            return;
        }
        if self.obra.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                let section = self.obra.as_ref().map(|o| o.section.clone()).unwrap_or(obra::Section::Home);
                let mut close = false;
                if let Some(o) = &mut self.obra {
                    if o.link_open {
                        o.link_open = false;
                    } else if o.focus_open {
                        o.focus_open = false;
                    } else if o.checkin_open {
                        o.checkin_open = false;
                    } else if o.date_edit.is_some() {
                        o.date_edit = None;
                    } else if !matches!(section, obra::Section::Home) {
                        o.section = obra::Section::Home;
                    } else {
                        close = true;
                    }
                }
                if close {
                    self.close_obra(vault);
                } else {
                    self.flush_obra(vault);
                }
                return;
            }
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            out.push(Out::Close);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
            self.undo(vault);
            return;
        }
        match self.tab {
            Tab::Panorama => {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::N)) {
                    self.new_project(today);
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::B)) {
                    self.project_view = ProjectView::Board;
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::L)) {
                    self.project_view = ProjectView::List;
                }
            }
            Tab::Today | Tab::Week => {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
                    self.day -= Duration::days(1);
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)) {
                    self.day += Duration::days(1);
                }
            }
            Tab::Tasks => {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
                    self.task_smart = match self.task_smart {
                        Smart::Today => Smart::Overdue,
                        Smart::Overdue => Smart::NoDate,
                        Smart::NoDate => Smart::Done,
                        Smart::Done => Smart::Open,
                        _ => Smart::Today,
                    };
                }
            }
            _ => {}
        }
        let _ = today;
    }

    fn side_ui(&mut self, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Hábitos").font(crate::kit::medium(crate::theme::UI_SMALL)).color(p.faint));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::kit::icon_button(ui, crate::icons::PLUS, "Novo hábito", false, p).clicked() {
                        self.new_habit(today);
                    }
                });
            });
            ui.add_space(6.0);
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Filtrar").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(8, 5)));
            ui.add_space(6.0);
            let n_all = self.habits.iter().filter(|h| !h.archived).count();
            let all_selected = self.group.is_none();
            let row = crate::kit::Row::new("Todos os hábitos").icon(crate::icons::TARGET).selected(all_selected).trailing(n_all.to_string());
            if row.show(ui, p).clicked() {
                self.group = None;
            }
            // groups
            let groups = self.groups();
            for (name, color, count) in groups {
                let selected = self.group.as_deref() == Some(name.as_str());
                let row = crate::kit::Row::new(&name).dot(color).selected(selected).trailing(count.to_string());
                if row.show(ui, p).clicked() {
                    self.group = if selected { None } else { Some(name) };
                }
            }
            if self.archived_count() > 0 {
                ui.add_space(4.0);
                let row = crate::kit::Row::new("Arquivados").icon(crate::icons::ARCHIVE).selected(self.show_archived).trailing(self.archived_count().to_string());
                if row.show(ui, p).clicked() {
                    self.show_archived = !self.show_archived;
                }
            }
            ui.add_space(10.0);
            crate::kit::hairline(ui, p);
            ui.add_space(10.0);
            let (_today_n, overdue, open) = self.task_counts(vault, today);
            let today_smart = self.tasks(vault).iter().filter(|t| Smart::Today.matches(t, today)).count();
            ui.label(RichText::new("Tarefas").font(crate::kit::medium(crate::theme::UI_SMALL)).color(p.faint));
            ui.add_space(2.0);
            if crate::kit::Row::new("Hoje").icon(crate::icons::SUN).trailing(today_smart.to_string()).show(ui, p).clicked() {
                self.tab = Tab::Tasks;
                self.task_smart = Smart::Today;
            }
            if crate::kit::Row::new("Atrasadas").icon(crate::icons::TRIANGLE_ALERT).trailing(overdue.to_string()).show(ui, p).clicked() {
                self.tab = Tab::Tasks;
                self.task_smart = Smart::Overdue;
            }
            if crate::kit::Row::new("Em aberto").icon(crate::icons::LIST_CHECKS).trailing(open.to_string()).show(ui, p).clicked() {
                self.tab = Tab::Tasks;
                self.task_smart = Smart::Open;
            }
            ui.add_space(10.0);
            crate::kit::hairline(ui, p);
            ui.add_space(10.0);
            if crate::kit::Row::new("Exportar histórico").icon(crate::icons::DOWNLOAD).show(ui, p).clicked() {
                match self.export_csv(vault) {
                    Ok(path) => {
                        self.notice = Some((format!("Histórico em {path}."), Instant::now()));
                        out.push(Out::Rescan);
                    }
                    Err(e) => self.notice = Some((format!("Não foi possível exportar: {e}"), Instant::now())),
                }
            }
            if crate::kit::Row::new("Recarregar").icon(crate::icons::REFRESH_CW).show(ui, p).clicked() {
                self.reload(vault);
                out.push(Out::Rescan);
            }
            ui.add_space(16.0);
            ui.label(RichText::new("Cada hábito é uma nota. O histórico fica na tabela ").font(egui::FontId::proportional(10.5)).color(p.faint));
            ui.label(RichText::new("Registros").font(crate::kit::medium(10.5)).color(p.muted));
            ui.label(RichText::new("de cada uma, legível no Anima.").font(egui::FontId::proportional(10.5)).color(p.faint));
        });
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, vault: &Vault, p: Palette, loc: &Locale, out: &mut Vec<Out>) {
        let today = datefmt::today().date();
        let selected = self.selected.clone().filter(|id| self.habits.iter().any(|h| &h.id == id));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // week at a glance
            ui.label(RichText::new("Sua semana").font(crate::kit::medium(crate::theme::UI_SMALL)).color(p.faint));
            ui.add_space(8.0);
            let today_for_strip = today;
            let val = |d: NaiveDate| {
                let (done, total) = (self.day_counts(d).0, self.day_counts(d).1);
                (total > 0 && done >= total, total > 0, if total == 0 { 0.0 } else { done as f32 / total as f32 })
            };
            if let Some(d) = widgets::week_strip(ui, today, today_for_strip, p.accent_strong, p, val) {
                self.day = d;
                self.tab = Tab::Today;
            }
            ui.add_space(14.0);
            crate::kit::hairline(ui, p);
            ui.add_space(14.0);
            match selected.and_then(|id| self.habits.iter().find(|h| h.id == id).cloned().map(|h| (id, h))) {
                Some((id, h)) => {
                    let st = stats::stats(&h, today);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::hover());
                        let c = widgets::color(&h.color, p.accent);
                        ui.painter().circle_filled(r.center(), 16.0, widgets::tone(c, p, 0.22));
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, widgets::habit_icon(&h.icon), crate::kit::icon_font(16.0), c);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&h.name).font(crate::kit::medium(14.0)).color(p.text));
                            ui.label(RichText::new(&h.group).font(egui::FontId::proportional(11.0)).color(p.faint));
                        });
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        widgets::ring(ui, 74.0, st.consistency, 7.0, widgets::color(&h.color, p.accent), p.bg_active, &format!("{}%", (st.consistency * 100.0).round() as u32), &format!("{} dias", st.consistency_days));
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            stat_line(ui, crate::icons::FLAME, &format!("{}", st.current), "sequência", p);
                            stat_line(ui, crate::icons::TROPHY, &format!("{}", st.longest), "recorde", p);
                            stat_line(ui, crate::icons::TARGET, &format!("{}", st.total_done), "feitos", p);
                        });
                    });
                    ui.add_space(12.0);
                    ui.label(RichText::new("Últimas 12 semanas").font(crate::kit::medium(10.5)).color(p.faint));
                    ui.add_space(6.0);
                    let color = widgets::color(&h.color, p.accent);
                    if let Some(day) = widgets::heatmap(ui, today, 12, 11.0, 3.0, color, p, |d| {
                        widgets::Heat {
                            scheduled: h.cadence.due_on(d, h.start),
                            done: h.done(d),
                            skip: h.skipped(d),
                            progress: h.progress(d),
                            future: d > today,
                        }
                    }, |d, _| {
                        let state = if h.done(d) { "feito" } else if h.skipped(d) { "pulado" } else if h.cadence.due_on(d, h.start) { "pendente" } else { "fora da cadência" };
                        format!("{} · {}", d.format("%d/%m/%Y"), state)
                    }) {
                        if let Some(h) = self.habits.iter().find(|x| x.id == id) {
                            self.entry_editor = Some(editor::EntryEditor::from_habit(h, day));
                        }
                    }
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if crate::kit::button(ui, Some(crate::icons::PEN_LINE), "Editar", p).clicked() {
                            self.edit_habit(&id);
                        }
                        if crate::kit::button(ui, Some(crate::icons::FILE_TEXT), "Nota", p).clicked() {
                            out.push(Out::Open(h.path.clone()));
                        }
                    });
                    ui.add_space(6.0);
                    if crate::kit::quiet(ui, Some(if h.archived { crate::icons::ARCHIVE } else { crate::icons::ARCHIVE }), if h.archived { "Desarquivar" } else { "Arquivar" }, p).clicked() {
                        self.archive(vault, &id);
                    }
                    let _ = loc;
                }
                None => {
                    ui.label(RichText::new("Escolha um hábito para ver o histórico.").font(egui::FontId::proportional(12.0)).color(p.muted));
                }
            }
            ui.add_space(16.0);
            crate::kit::hairline(ui, p);
            ui.add_space(14.0);
            ui.label(RichText::new("Tarefas de hoje").font(crate::kit::medium(crate::theme::UI_SMALL)).color(p.faint));
            ui.add_space(8.0);
            let tasks: Vec<Task> = self.tasks(vault).iter().filter(|t| t.is_today(today)).take(5).cloned().collect();
            if tasks.is_empty() {
                ui.label(RichText::new("Nada marcado para hoje.").font(egui::FontId::proportional(11.5)).color(p.faint));
            }
            for t in tasks {
                ui.horizontal(|ui| {
                    let mut done = t.done;
                    if ui.add(egui::Checkbox::without_text(&mut done)).clicked() {
                        out.push(Out::ToggleTask(t.path.clone(), t.line, t.status));
                    }
                    let resp = ui.add(egui::Label::new(RichText::new(&t.text).font(egui::FontId::proportional(11.5)).color(p.text)).wrap().sense(Sense::click()));
                    if resp.clicked() {
                        out.push(Out::OpenTask(t.path.clone(), t.line));
                    }
                });
            }
        });
    }
}

fn stat_line(ui: &mut egui::Ui, glyph: &str, value: &str, label: &str, p: Palette) {
    ui.horizontal(|ui| {
        ui.label(crate::kit::icon(glyph, 12.0).color(p.accent_strong));
        ui.label(RichText::new(value).font(crate::kit::bold(14.0)).color(p.text));
        ui.label(RichText::new(label).font(egui::FontId::proportional(10.5)).color(p.faint));
    });
}

/// The notice after a milestone is ticked: how far the checklist is (step n of
/// total) and what comes next, or the named finish when the last one closes.
pub fn step_notice(name: &str, done: usize, total: usize, next: Option<&str>) -> String {
    match next {
        Some(next) => format!("{name}: etapa {done} de {total} · agora, {next}."),
        None => format!("{name}: {total} de {total} etapas cumpridas."),
    }
}

/// The visual order of the tracker tabs: the day first (primacy), the
/// portfolio last (recency). The default tab is still `Panorama` on the first
/// open, but the eye lands on `Hoje` first.
pub const TAB_ORDER: [Tab; 6] = [Tab::Today, Tab::Tasks, Tab::Week, Tab::Habits, Tab::Insights, Tab::Panorama];

fn tab_face(tab: Tab) -> (&'static str, &'static str) {
    match tab {
        Tab::Today => (crate::icons::SUN, "Hoje"),
        Tab::Tasks => (crate::icons::SQUARE_CHECK, "Tarefas"),
        Tab::Week => (crate::icons::CALENDAR_RANGE, "Semana"),
        Tab::Habits => (crate::icons::LIST_CHECKS, "Hábitos"),
        Tab::Insights => (crate::icons::TRENDING_UP, "Ritmo"),
        Tab::Panorama => (crate::icons::LAYOUT_DASHBOARD, "Panorama"),
    }
}

fn is_time_unit(unit: &str) -> bool {
    matches!(model::normalize(unit).as_str(), "min" | "mins" | "minuto" | "minutos" | "h" | "hora" | "horas" | "tempo")
}

/// A suggestion for the empty state: a real habit, two minutes to start.
pub struct Suggestion {
    pub name: &'static str,
    pub group: &'static str,
    pub icon: &'static str,
    pub color: &'static str,
    pub cadence: &'static str,
    pub target: f32,
    pub unit: &'static str,
    pub step: f32,
    pub description: &'static str,
}

pub const SUGGESTIONS: &[Suggestion] = &[
    Suggestion { name: "Leitura", group: "Noite", icon: "livro", color: "#7c8f6a", cadence: "diaria", target: 20.0, unit: "páginas", step: 5.0, description: "Vinte páginas antes de dormir." },
    Suggestion { name: "Água", group: "Manhã", icon: "agua", color: "#6a8fa8", cadence: "diaria", target: 2.0, unit: "L", step: 0.25, description: "Dois litros ao longo do dia." },
    Suggestion { name: "Caminhada", group: "Tarde", icon: "caminhada", color: "#b08a5a", cadence: "diaria", target: 30.0, unit: "min", step: 5.0, description: "Trinta minutos fora de casa." },
    Suggestion { name: "Meditação", group: "Manhã", icon: "meditacao", color: "#8a7ab8", cadence: "diaria", target: 10.0, unit: "min", step: 1.0, description: "Dez minutos de respiração." },
    Suggestion { name: "Escrita", group: "Manhã", icon: "escrita", color: "#b07a7a", cadence: "diaria", target: 500.0, unit: "palavras", step: 50.0, description: "Escrever antes do dia começar." },
    Suggestion { name: "Alongamento", group: "Noite", icon: "forca", color: "#7a9a8a", cadence: "dias:1,3,5", target: 10.0, unit: "min", step: 2.0, description: "Três vezes por semana." },
];

/// Colors a task's priority dot.
pub fn priority_color(priority: Priority, p: Palette) -> Color32 {
    match priority {
        Priority::High => p.error,
        Priority::Medium => p.accent_strong,
        Priority::Low => p.faint,
        Priority::None => p.border_strong,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_is_the_atelier() {
        let t = Tracker::default();
        assert_eq!(t.tab, Tab::Panorama);
        assert_eq!(t.folder, "Rotina");
        assert_eq!(t.project_folder, "Rotina/Projetos");
        assert!(!t.loaded);
    }

    #[test]
    fn aba_hoje_vem_primeiro() {
        assert_eq!(TAB_ORDER.len(), 6);
        assert_eq!(TAB_ORDER.first(), Some(&Tab::Today));
        assert_eq!(TAB_ORDER.last(), Some(&Tab::Panorama));
        for tab in TAB_ORDER {
            let (glyph, label) = tab_face(tab);
            assert!(!glyph.is_empty());
            assert!(!label.is_empty());
        }
    }

    #[test]
    fn step_notice_counts_the_step_and_names_the_next() {
        assert_eq!(step_notice("Álbum", 1, 3, Some("Mixar")), "Álbum: etapa 1 de 3 · agora, Mixar.");
        assert_eq!(step_notice("Álbum", 3, 3, None), "Álbum: 3 de 3 etapas cumpridas.");
    }

    #[test]
    fn suggestions_have_unique_names() {
        let mut names: Vec<&str> = SUGGESTIONS.iter().map(|s| s.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), SUGGESTIONS.len());
        for s in SUGGESTIONS {
            assert!(s.target > 0.0);
            assert!(s.step > 0.0);
        }
    }

    #[test]
    fn time_units_are_recognized() {
        assert!(is_time_unit("min"));
        assert!(is_time_unit("minutos"));
        assert!(is_time_unit("horas"));
        assert!(!is_time_unit("páginas"));
    }

    #[test]
    fn a_check_in_and_a_new_habit_reach_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Rotina")).unwrap();
        let note = "---\ntracker: hábito\nid: leitura\nnome: Leitura\ngrupo: Noite\ncadencia: diaria\nmeta: 20\nunidade: páginas\ninicio: 2026-11-01\n---\n\n# Leitura\n\n## Registros\n\n| Data | Valor | Nota |\n| --- | --- | --- |\n";
        std::fs::write(dir.path().join("Rotina/Leitura.md"), note).unwrap();
        let vault = crate::vault::Vault::open(dir.path(), egui::Context::default());
        let mut t = Tracker::default();
        t.open(&vault);
        assert_eq!(t.habits.len(), 1);
        let day = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        t.toggle(&vault, "leitura", day);
        let text = std::fs::read_to_string(dir.path().join("Rotina/Leitura.md")).unwrap();
        let saved = Habit::parse("Rotina/Leitura.md", &text).unwrap();
        assert!(saved.done(day));
        // a new habit is written as a valid note and appears in the list
        t.new_habit(day);
        {
            let ed = t.editor.as_mut().unwrap();
            ed.name = "Água".into();
            ed.target = 2.0;
            ed.unit = "L".into();
            ed.step = 0.25;
        }
        assert!(t.save_editor(&vault));
        assert!(dir.path().join("Rotina/Água.md").is_file());
        assert!(t.habits.iter().any(|h| h.name == "Água"));

        // tasks from the rest of the vault are not tasks of the tracker
        std::fs::write(dir.path().join("Outra.md"), "- [ ] falsa\n").unwrap();
        std::fs::write(dir.path().join("Rotina/Tarefas.md"), "- [ ] real\n").unwrap();
        vault.index.write().unwrap().update(&["Outra.md".to_string(), "Rotina/Tarefas.md".to_string()]);
        let tasks = t.tasks(&vault);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].text, "real");
    }

    #[test]
    fn a_project_moves_logs_time_and_advances() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Rotina/Projetos")).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let mut p = Project::new("Rotina/Projetos/Teste.md", "Teste", "Música", today);
        p.add_milestone("Primeira");
        p.add_milestone("Segunda");
        std::fs::write(dir.path().join("Rotina/Projetos/Teste.md"), p.render()).unwrap();
        let vault = crate::vault::Vault::open(dir.path(), egui::Context::default());
        let mut t = Tracker::default();
        t.open(&vault);
        assert_eq!(t.projects.len(), 1);
        assert_eq!(t.selected_project.as_deref(), Some("teste"));

        t.move_project(&vault, "teste", Stage::Building);
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        assert!(text.contains("construindo"));
        assert_eq!(t.project("teste").unwrap().stage, Stage::Building);

        t.add_session(&vault, "teste", today, 45, "Uma sessão");
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        assert!(text.contains("| 2026-12-03 | 45 | Uma sessão |"));
        assert_eq!(t.project("teste").unwrap().minutes_total(), 45);

        t.finish_step(&vault, "teste");
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        assert!(text.contains("- [x] Primeira"));
        assert_eq!(t.project("teste").unwrap().progress_percent(), 50);

        t.add_milestone(&vault, "teste", "Terceira");
        assert_eq!(t.project("teste").unwrap().milestones.len(), 3);

        let csv = t.export_projects_csv(&vault).unwrap();
        assert_eq!(csv, "Rotina/projetos.csv");
        let data = std::fs::read_to_string(dir.path().join(&csv)).unwrap();
        assert!(data.contains("Teste"));
        assert!(data.contains("Música"));

        let review = t.write_project_review(&vault, today).unwrap();
        assert_eq!(review, "Rotina/Revisões/2026-12-atelie.md");
        let review_text = std::fs::read_to_string(dir.path().join(&review)).unwrap();
        assert!(review_text.contains("tracker: revisão"));
        assert!(review_text.contains("| Teste | Música |"));
        assert!(review_text.contains("Segunda"));
    }

    #[test]
    fn entering_a_work_writes_and_promotes_a_stage() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Rotina/Projetos")).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let mut p = Project::new("Rotina/Projetos/Teste.md", "Teste", "Música", today);
        p.add_milestone("Primeira");
        p.set_stage_body("Primeira", "Um texto sobre a etapa.");
        std::fs::write(dir.path().join("Rotina/Projetos/Teste.md"), p.render()).unwrap();
        let vault = crate::vault::Vault::open(dir.path(), egui::Context::default());
        let mut t = Tracker::default();
        t.open(&vault);
        t.open_obra(&vault, "teste");
        t.obra_open_stage(&vault, "Primeira");
        assert_eq!(t.obra.as_ref().unwrap().stage_body, "Um texto sobre a etapa.");
        t.obra.as_mut().unwrap().stage_body = "Um texto maior sobre a etapa.".into();
        t.obra_stage_changed();
        t.flush_obra(&vault);
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        assert!(text.contains("### Primeira"));
        assert!(text.contains("Um texto maior"));

        t.obra_promote_stage(&vault);
        let stage_path = dir.path().join("Rotina/Projetos/Teste/Primeira.md");
        assert!(stage_path.is_file());
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        assert!(text.contains("[[Rotina/Projetos/Teste/Primeira|Primeira]]"));
        assert_eq!(std::fs::read_to_string(stage_path).unwrap(), "Um texto maior sobre a etapa.");

        t.obra_open_stage(&vault, "Primeira");
        assert!(t.obra.as_ref().unwrap().stage_note.is_some());
        assert_eq!(t.obra.as_ref().unwrap().stage_body, "Um texto maior sobre a etapa.");
        t.obra_add_task(&vault, Some("Primeira"), "Reservar o estúdio");
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        let parsed = Project::parse("Rotina/Projetos/Teste.md", &text).unwrap();
        assert_eq!(parsed.tasks.len(), 1);
        assert_eq!(parsed.tasks[0].stage.as_deref(), Some("Primeira"));
    }

    #[test]
    fn the_workspace_writes_tasks_materials_decisions_and_checkins() {
        use ateliet_core::tracker::projects::{CheckInState, Material};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Rotina/Projetos")).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let mut p = Project::new("Rotina/Projetos/Teste.md", "Teste", "Música", today);
        p.add_milestone("Primeira");
        std::fs::write(dir.path().join("Rotina/Projetos/Teste.md"), p.render()).unwrap();
        let vault = crate::vault::Vault::open(dir.path(), egui::Context::default());
        let mut t = Tracker::default();
        t.open(&vault);
        t.open_obra(&vault, "teste");
        t.obra_add_task(&vault, Some("Primeira"), "Reservar o estúdio");
        t.obra_add_material(&vault, Material::note("Referências/Noite", "Noite"));
        t.obra_add_decision(&vault, "", "Gravar em fita", "O calor importa");
        t.obra_add_question(&vault, "Fita ou digital?");
        t.obra_add_checkin(&vault, CheckInState::Attention, "O estúdio atrasou");
        t.flush_obra(&vault);
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        let parsed = Project::parse("Rotina/Projetos/Teste.md", &text).unwrap();
        assert_eq!(parsed.tasks.len(), 1);
        assert_eq!(parsed.tasks[0].stage.as_deref(), Some("Primeira"));
        assert_eq!(parsed.materials.len(), 1);
        assert_eq!(parsed.decisions.len(), 1);
        assert_eq!(parsed.questions, vec!["Fita ou digital?".to_string()]);
        assert_eq!(parsed.checkins.len(), 1);
        assert_eq!(parsed.checkins[0].state, CheckInState::Attention);
    }

    #[test]
    fn a_template_project_is_created_from_the_form() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Rotina/Projetos")).unwrap();
        let vault = crate::vault::Vault::open(dir.path(), egui::Context::default());
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let mut t = Tracker::default();
        t.open(&vault);
        t.new_project_from_template(today, "pcb");
        {
            let ed = t.project_editor.as_mut().unwrap();
            ed.name = "Placa do Sintetizador".into();
            ed.description = "Uma voz para o modular.".into();
        }
        assert!(t.save_project_editor(&vault));
        assert!(dir.path().join("Rotina/Projetos/Placa do Sintetizador.md").is_file());
        assert_eq!(t.projects.len(), 1);
        let p = t.project("placa-do-sintetizador").unwrap();
        assert_eq!(p.area, "Eletrônica");
        assert_eq!(p.milestones.len(), 8);
        assert_eq!(p.stage, Stage::Idea);
        assert_eq!(p.description, "Uma voz para o modular.");
    }

    #[test]
    fn the_lenses_answer_the_portfolio_questions() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let mut a = Project::new("Rotina/Projetos/A.md", "A", "Música", today - Duration::days(30));
        a.stage = Stage::Building;
        for text in ["um", "dois", "três", "quatro"] {
            a.add_milestone(text);
        }
        for m in a.milestones.iter_mut().take(3) {
            m.done = true;
        }
        a.add_session(today - Duration::days(20), 60, "");
        let mut b = Project::new("Rotina/Projetos/B.md", "B", "Jogos", today);
        b.stage = Stage::Shipping;
        b.explicit_progress = Some(90.0);
        let mut c = Project::new("Rotina/Projetos/C.md", "C", "Escrita", today);
        c.stage = Stage::Paused;
        let mut t = Tracker::default();
        t.projects = vec![a, b, c];
        t.project_lens = ProjectLens::Active;
        let active = t.filtered_projects(today);
        assert_eq!(active.len(), 2);
        t.project_lens = ProjectLens::Nearly;
        assert_eq!(t.filtered_projects(today), vec!["a".to_string(), "b".to_string()]);
        t.project_lens = ProjectLens::Paused;
        assert_eq!(t.filtered_projects(today), vec!["c".to_string()]);
        assert!(t.project("a").unwrap().needs_attention(today));
        // the focus list puts the stale, nearly finished project first
        t.project_lens = ProjectLens::Active;
        let focus = t.project_focus(today, 2);
        assert_eq!(focus.first().map(String::as_str), Some("a"));
    }

    #[test]
    fn tasks_can_be_detailed_renamed_and_reordered_from_the_workspace() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Rotina/Projetos")).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let mut p = Project::new("Rotina/Projetos/Teste.md", "Teste", "Música", today);
        p.add_milestone("Primeira");
        std::fs::write(dir.path().join("Rotina/Projetos/Teste.md"), p.render()).unwrap();
        let vault = crate::vault::Vault::open(dir.path(), egui::Context::default());
        let mut t = Tracker::default();
        t.open(&vault);
        t.open_obra(&vault, "teste");
        for text in ["cd sheet Andromeda", "cd sheet Percy", "cd sheet Eris"] {
            t.obra_add_task(&vault, Some("Primeira"), text);
        }

        // Detalhes: abre o editor da tarefa e o buffer é salvo pelo flush.
        t.obra_toggle_task_details(&vault, 0);
        assert_eq!(t.obra.as_ref().unwrap().task_open, Some(0));
        t.obra.as_mut().unwrap().task_detail = "Estudar as armaduras\n\nUsar referências do Pinterest.".into();
        let body = t.obra.as_ref().unwrap().task_detail.clone();
        t.obra_task_details_changed(0, &body);
        t.flush_obra(&vault);
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        let parsed = Project::parse("Rotina/Projetos/Teste.md", &text).unwrap();
        assert_eq!(parsed.tasks[0].details, "Estudar as armaduras\n\nUsar referências do Pinterest.");

        // Renomear: mantém etapa e detalhes.
        t.obra_start_task_rename(&vault, 1);
        t.obra_rename_task(&vault, 1, "cd sheet Percy Jackson");
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        let parsed = Project::parse("Rotina/Projetos/Teste.md", &text).unwrap();
        assert_eq!(parsed.tasks[1].text, "cd sheet Percy Jackson");
        assert_eq!(parsed.tasks[1].stage.as_deref(), Some("Primeira"));

        // Ordem: sobe a terceira tarefa dentro da mesma etapa; os detalhes vão com a tarefa.
        assert!(t.obra_move_task(&vault, 2, -1));
        let text = std::fs::read_to_string(dir.path().join("Rotina/Projetos/Teste.md")).unwrap();
        let parsed = Project::parse("Rotina/Projetos/Teste.md", &text).unwrap();
        let names: Vec<&str> = parsed.tasks.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(names, vec!["cd sheet Andromeda", "cd sheet Eris", "cd sheet Percy Jackson"]);
        assert!(parsed.tasks[0].details.contains("Usar referências do Pinterest."));
        assert!(!t.obra_move_task(&vault, 0, -1), "a primeira não sobe");
        assert!(!t.obra_move_task(&vault, 2, 1), "a última não desce");

        t.obra_toggle_task_details(&vault, 0);
        assert_eq!(t.obra.as_ref().unwrap().task_open, None);
    }
}
