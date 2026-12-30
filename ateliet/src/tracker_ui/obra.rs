//! The work, entered: a project opens as a quiet desk with its stages,
//! its current action, and a writing surface. The portfolio stays outside;
//! here the person works on one thing at a time and can still see the whole
//! shape of the work before zooming into a stage.

use super::widgets;
use super::{Out, Tracker};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette, UI_SMALL};
use crate::vault::Vault;
use ateliet_core::tracker::model;
use ateliet_core::tracker::projects::{self, CheckInState, Material, Milestone, Project, ProjectTask};
use ateliet_core::tracker::tasks::Priority;
use chrono::NaiveDate;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};
use std::time::{Duration as StdDuration, Instant};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Section {
    Home,
    Stage(String),
    Brief,
    Tasks,
    Materials,
    Decisions,
    Questions,
    Sessions,
}

impl Section {
    fn stage(&self) -> Option<&str> {
        match self {
            Section::Stage(s) => Some(s),
            _ => None,
        }
    }
}

/// Everything the workspace keeps between frames: the open section, the
/// writing buffers, and the small forms. The project itself is the note.
pub struct Obra {
    pub project: String,
    pub section: Section,
    /// The next frame starts this section at the top (a new chapter should
    /// not inherit the previous scroll).
    pub scroll_top: bool,
    /// The last chapter opened, so the desk remembers where the person was.
    pub last_stage: Option<String>,
    pub brief_body: String,
    pub stage_body: String,
    pub stage_note: Option<String>,
    pub dirty_project: bool,
    pub dirty_stage: bool,
    pub last_edit: Instant,
    pub saved_at: Option<Instant>,
    pub editor: crate::editor::HighlightCache,
    pub link_open: bool,
    pub link_query: String,
    pub link_stage: Option<String>,
    pub link_first: bool,
    pub task_text: String,
    pub task_stage: Option<String>,
    /// Inline rename of one task: (index in pr.tasks, draft).
    pub task_rename: Option<(usize, String)>,
    pub task_rename_focus: bool,
    /// The task whose details editor is open.
    pub task_open: Option<usize>,
    pub task_detail: String,
    pub task_detail_focus: bool,
    pub decision_date: String,
    pub decision_text: String,
    pub decision_why: String,
    pub question_text: String,
    pub checkin_open: bool,
    pub checkin_state: CheckInState,
    pub checkin_note: String,
    pub focus_open: bool,
    pub focus_stage: Option<String>,
    pub focus_intention: String,
    pub date_edit: Option<String>,
}

impl Obra {
    pub fn new(project: &str) -> Obra {
        Obra {
            project: project.to_string(),
            section: Section::Home,
            scroll_top: true,
            last_stage: None,
            brief_body: String::new(),
            stage_body: String::new(),
            stage_note: None,
            dirty_project: false,
            dirty_stage: false,
            last_edit: Instant::now(),
            saved_at: None,
            editor: Default::default(),
            link_open: false,
            link_query: String::new(),
            link_stage: None,
            link_first: true,
            task_text: String::new(),
            task_stage: None,
            task_rename: None,
            task_rename_focus: false,
            task_open: None,
            task_detail: String::new(),
            task_detail_focus: false,
            decision_date: String::new(),
            decision_text: String::new(),
            decision_why: String::new(),
            question_text: String::new(),
            checkin_open: false,
            checkin_state: CheckInState::OnTrack,
            checkin_note: String::new(),
            focus_open: false,
            focus_stage: None,
            focus_intention: String::new(),
            date_edit: None,
        }
    }
}

impl Tracker {
    // ── entering and leaving ───────────────────────────────────────────────

    pub fn open_obra(&mut self, vault: &Vault, id: &str) {
        if self.obra.as_ref().is_some_and(|o| o.project == id) {
            return;
        }
        self.flush_obra(vault);
        if self.index_project_ro(id).is_none() {
            return;
        }
        self.selected_project = Some(id.to_string());
        self.project_sheet = false;
        self.obra = Some(Obra::new(id));
    }

    pub fn close_obra(&mut self, vault: &Vault) {
        self.flush_obra(vault);
        self.obra = None;
        self.project_sheet = false;
    }

    pub fn obra_project(&self) -> Option<&Project> {
        self.obra.as_ref().and_then(|o| self.project(&o.project))
    }

    /// Write whatever the person is typing, now. Called when changing
    /// sections, leaving the work, or after a short pause.
    pub fn flush_obra(&mut self, vault: &Vault) {
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        if o.dirty_stage {
            self.save_obra_stage(vault);
        }
        let dirty_project = self.obra.as_ref().is_some_and(|o| o.dirty_project);
        if dirty_project && self.save_project(vault, &id) {
            if let Some(o) = &mut self.obra {
                o.dirty_project = false;
                o.saved_at = Some(Instant::now());
            }
        }
    }

    pub fn obra_tick(&mut self, vault: &Vault) {
        let Some(o) = &self.obra else { return };
        if !(o.dirty_project || o.dirty_stage) {
            return;
        }
        if o.last_edit.elapsed() >= StdDuration::from_millis(650) {
            self.flush_obra(vault);
        }
    }

    fn save_obra_stage(&mut self, vault: &Vault) -> bool {
        let Some(o) = &self.obra else { return false };
        let Some(path) = o.stage_note.clone() else { return false };
        let text = o.stage_body.clone();
        match vault.write(&path, &text) {
            Ok(()) => {
                if let Some(ix) = vault.index.write().ok().as_mut() {
                    ix.update(&[path]);
                }
                if let Some(o) = &mut self.obra {
                    o.dirty_stage = false;
                    o.saved_at = Some(Instant::now());
                }
                true
            }
            Err(e) => {
                self.notice = Some((format!("Não foi possível salvar a etapa: {e}"), Instant::now()));
                false
            }
        }
    }

    fn touch_project(&mut self) {
        if let Some(o) = &mut self.obra {
            o.dirty_project = true;
            o.last_edit = Instant::now();
        }
    }

    fn touch_stage(&mut self) {
        if let Some(o) = &mut self.obra {
            o.dirty_stage = true;
            o.last_edit = Instant::now();
        }
    }

    // ── opening sections ───────────────────────────────────────────────────

    fn clear_task_edit(&mut self) {
        if let Some(o) = &mut self.obra {
            o.task_rename = None;
            o.task_rename_focus = false;
            o.task_open = None;
            o.task_detail.clear();
            o.task_detail_focus = false;
        }
    }

    pub fn obra_home(&mut self, vault: &Vault) {
        self.flush_obra(vault);
        self.clear_task_edit();
        if let Some(o) = &mut self.obra {
            o.section = Section::Home;
            o.scroll_top = true;
            o.date_edit = None;
        }
    }

    pub fn obra_open_brief(&mut self, vault: &Vault) {
        self.flush_obra(vault);
        self.clear_task_edit();
        let Some(pr) = self.obra_project().cloned() else { return };
        if let Some(o) = &mut self.obra {
            o.section = Section::Brief;
            o.scroll_top = true;
            o.brief_body = pr.brief;
            o.editor = Default::default();
            o.date_edit = None;
        }
    }

    pub fn obra_open_section(&mut self, vault: &Vault, section: Section) {
        self.flush_obra(vault);
        self.clear_task_edit();
        if let Some(o) = &mut self.obra {
            o.section = section;
            o.scroll_top = true;
            o.date_edit = None;
        }
    }

    pub fn obra_open_stage(&mut self, vault: &Vault, stage: &str) {
        self.flush_obra(vault);
        self.clear_task_edit();
        let Some(pr) = self.obra_project().cloned() else { return };
        let Some(m) = pr.milestones.iter().find(|m| model::normalize(&m.text) == model::normalize(stage)).cloned() else { return };
        let mut body = pr.stage_body(&m.text);
        let mut note_path = None;
        if let Some(target) = &m.note {
            match vault.resolve(target, &pr.path) {
                Some(path) => match std::fs::read_to_string(vault.abs(&path)) {
                    Ok(text) => {
                        body = text;
                        note_path = Some(path);
                    }
                    Err(e) => self.notice = Some((format!("Não foi possível abrir a nota da etapa: {e}"), Instant::now())),
                },
                None => self.notice = Some((format!("A nota da etapa não foi encontrada: {target}"), Instant::now())),
            }
        }
        if let Some(o) = &mut self.obra {
            o.section = Section::Stage(m.text.clone());
            o.scroll_top = true;
            o.last_stage = Some(m.text.clone());
            o.stage_body = body;
            o.stage_note = note_path;
            o.editor = Default::default();
            o.date_edit = None;
        }
    }

    // ── editing the buffers ────────────────────────────────────────────────

    pub fn obra_brief_changed(&mut self) {
        let Some(o) = &self.obra else { return };
        let body = o.brief_body.clone();
        let id = o.project.clone();
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].brief = body;
        }
        self.touch_project();
    }

    pub fn obra_stage_changed(&mut self) {
        let Some(o) = &self.obra else { return };
        let Some(stage) = o.section.stage().map(str::to_string) else { return };
        let body = o.stage_body.clone();
        if o.stage_note.is_some() {
            self.touch_stage();
        } else {
            let id = o.project.clone();
            if let Some(i) = self.index_project_ro(&id) {
                self.projects[i].set_stage_body(&stage, &body);
            }
            self.touch_project();
        }
    }

    /// Turn an inline stage into a note of its own, keeping the text.
    pub fn obra_promote_stage(&mut self, vault: &Vault) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let Some(stage) = o.section.stage().map(str::to_string) else { return };
        if o.stage_note.is_some() {
            return;
        }
        let body = o.stage_body.clone();
        if body.trim().is_empty() {
            self.notice = Some(("Escreva algo na etapa antes de aprofundar.".into(), Instant::now()));
            return;
        }
        let id = o.project.clone();
        let Some(pr) = self.project(&id).cloned() else { return };
        let Some(index) = pr.stage_index(&stage) else { return };
        let safe = safe_name(&stage);
        let stem = pr.path.strip_suffix(".md").unwrap_or(&pr.path);
        let path = vault.available_path(&format!("{stem}/{safe}"), "md");
        if let Err(e) = vault.write(&path, &body) {
            self.notice = Some((format!("Não foi possível criar a nota da etapa: {e}"), Instant::now()));
            return;
        }
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].milestones[index].note = Some(path.clone());
            self.projects[i].set_stage_body(&stage, "");
            self.save_project(vault, &id);
        }
        if let Some(ix) = vault.index.write().ok().as_mut() {
            ix.update(&[path.clone()]);
        }
        if let Some(o) = &mut self.obra {
            o.stage_note = Some(path);
            o.dirty_stage = false;
            o.dirty_project = false;
            o.saved_at = Some(Instant::now());
        }
        self.notice = Some(("Etapa aprofundada em nota própria.".into(), Instant::now()));
    }

    // ── structural edits ───────────────────────────────────────────────────

    pub fn obra_add_stage(&mut self, vault: &Vault, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].add_milestone(text);
            self.save_project(vault, &id);
        }
        if let Some(o) = &mut self.obra {
            o.saved_at = Some(Instant::now());
        }
    }

    pub fn obra_toggle_stage(&mut self, vault: &Vault, stage: &str) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        let Some(pr) = self.project(&id).cloned() else { return };
        let Some(index) = pr.stage_index(stage) else { return };
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].toggle_milestone(index);
            self.save_project(vault, &id);
        }
    }

    pub fn obra_remove_stage(&mut self, vault: &Vault, stage: &str) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        let Some(pr) = self.project(&id).cloned() else { return };
        let Some(index) = pr.stage_index(stage) else { return };
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].remove_milestone(index);
            self.save_project(vault, &id);
        }
        if let Some(o) = &mut self.obra {
            o.section = Section::Home;
            o.scroll_top = true;
            o.date_edit = None;
        }
    }

    pub fn obra_set_stage_date(&mut self, vault: &Vault, stage: &str, text: &str) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        let Some(pr) = self.project(&id).cloned() else { return };
        let Some(index) = pr.stage_index(stage) else { return };
        let date = if text.trim().is_empty() { None } else { model::parse_date(text.trim()) };
        if !text.trim().is_empty() && date.is_none() {
            self.notice = Some(("Use uma data AAAA-MM-DD.".into(), Instant::now()));
            return;
        }
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].milestones[index].date = date;
            self.save_project(vault, &id);
        }
        if let Some(o) = &mut self.obra {
            o.date_edit = None;
        }
    }

    pub fn obra_add_task(&mut self, vault: &Vault, stage: Option<&str>, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].add_task(text, stage);
            self.save_project(vault, &id);
        }
        if let Some(o) = &mut self.obra {
            o.saved_at = Some(Instant::now());
        }
    }

    pub fn obra_toggle_task(&mut self, vault: &Vault, index: usize) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].toggle_task(index);
            self.save_project(vault, &id);
        }
    }

    pub fn obra_remove_task(&mut self, vault: &Vault, index: usize) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].remove_task(index);
            self.save_project(vault, &id);
        }
        if let Some(o) = &mut self.obra {
            if let Some((ri, draft)) = o.task_rename.take() {
                if ri == index {
                    o.task_rename_focus = false;
                } else {
                    o.task_rename = Some((if ri > index { ri - 1 } else { ri }, draft));
                }
            }
            match o.task_open {
                Some(x) if x == index => {
                    o.task_open = None;
                    o.task_detail.clear();
                    o.task_detail_focus = false;
                }
                Some(x) if x > index => o.task_open = Some(x - 1),
                _ => {}
            }
        }
    }

    pub fn obra_rename_task(&mut self, vault: &Vault, index: usize, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            if let Some(o) = &mut self.obra {
                o.task_rename = None;
                o.task_rename_focus = false;
            }
            return;
        }
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        let Some(pr) = self.project(&id).cloned() else { return };
        let Some(current) = pr.tasks.get(index) else { return };
        if current.text != text {
            self.push_project_undo(&id);
            if let Some(i) = self.index_project_ro(&id) {
                self.projects[i].set_task_text(index, text);
                self.save_project(vault, &id);
            }
            if let Some(o) = &mut self.obra {
                o.saved_at = Some(Instant::now());
            }
        }
        if let Some(o) = &mut self.obra {
            o.task_rename = None;
            o.task_rename_focus = false;
        }
    }

    pub fn obra_start_task_rename(&mut self, vault: &Vault, index: usize) {
        self.flush_obra(vault);
        let Some(pr) = self.obra_project().cloned() else { return };
        let Some(task) = pr.tasks.get(index) else { return };
        if let Some(o) = &mut self.obra {
            o.task_rename = Some((index, task.text.clone()));
            o.task_rename_focus = true;
        }
    }

    pub fn obra_toggle_task_details(&mut self, vault: &Vault, index: usize) {
        self.flush_obra(vault);
        let Some(pr) = self.obra_project().cloned() else { return };
        let Some(task) = pr.tasks.get(index) else { return };
        let already = self.obra.as_ref().is_some_and(|o| o.task_open == Some(index));
        if let Some(o) = &mut self.obra {
            if already {
                o.task_open = None;
                o.task_detail.clear();
                o.task_detail_focus = false;
            } else {
                o.task_open = Some(index);
                o.task_detail = task.details.clone();
                o.task_detail_focus = true;
                o.task_rename = None;
                o.task_rename_focus = false;
            }
        }
    }

    /// Live edits of the open task's details: in memory now, saved by the
    /// same 650 ms debounce as the brief and the stage notebook.
    pub fn obra_task_details_changed(&mut self, index: usize, text: &str) {
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].set_task_details(index, text);
        }
        self.touch_project();
    }

    /// Reorder a task inside its stage group; keeps the details open on the
    /// same task and pushes one undo snapshot for the move.
    pub fn obra_move_task(&mut self, vault: &Vault, index: usize, dir: isize) -> bool {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return false };
        let id = o.project.clone();
        let Some(i) = self.index_project_ro(&id) else { return false };
        let Some(target) = self.projects[i].task_neighbor(index, dir) else { return false };
        self.push_project_undo(&id);
        let moved = {
            let Some(i) = self.index_project_ro(&id) else { return false };
            self.projects[i].move_task(index, dir)
        };
        if moved.is_none() {
            return false;
        }
        self.save_project(vault, &id);
        if let Some(o) = &mut self.obra {
            o.saved_at = Some(Instant::now());
            o.task_open = match o.task_open {
                Some(x) if x == index => Some(target),
                Some(x) if x == target => Some(index),
                other => other,
            };
            if let Some((ri, draft)) = o.task_rename.take() {
                let ri = if ri == index {
                    target
                } else if ri == target {
                    index
                } else {
                    ri
                };
                o.task_rename = Some((ri, draft));
            }
        }
        true
    }

    pub fn obra_add_material(&mut self, vault: &Vault, material: Material) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].add_material(material);
            self.save_project(vault, &id);
        }
        if let Some(o) = &mut self.obra {
            o.link_open = false;
            o.link_query.clear();
            o.saved_at = Some(Instant::now());
        }
    }

    pub fn obra_remove_material(&mut self, vault: &Vault, index: usize) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].remove_material(index);
            self.save_project(vault, &id);
        }
    }

    pub fn obra_add_decision(&mut self, vault: &Vault, date_text: &str, text: &str, why: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        let date = if date_text.trim().is_empty() { Some(today_date()) } else { model::parse_date(date_text.trim()) };
        if !date_text.trim().is_empty() && date.is_none() {
            self.notice = Some(("Use uma data AAAA-MM-DD.".into(), Instant::now()));
            return;
        }
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].add_decision(date, text, why);
            self.save_project(vault, &id);
        }
        if let Some(o) = &mut self.obra {
            o.decision_text.clear();
            o.decision_why.clear();
            o.saved_at = Some(Instant::now());
        }
    }

    pub fn obra_remove_decision(&mut self, vault: &Vault, index: usize) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].remove_decision(index);
            self.save_project(vault, &id);
        }
    }

    pub fn obra_add_question(&mut self, vault: &Vault, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].add_question(text);
            self.save_project(vault, &id);
        }
        if let Some(o) = &mut self.obra {
            o.question_text.clear();
            o.saved_at = Some(Instant::now());
        }
    }

    pub fn obra_remove_question(&mut self, vault: &Vault, index: usize) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].remove_question(index);
            self.save_project(vault, &id);
        }
    }

    pub fn obra_add_checkin(&mut self, vault: &Vault, state: CheckInState, note: &str) {
        self.flush_obra(vault);
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        self.push_project_undo(&id);
        if let Some(i) = self.index_project_ro(&id) {
            self.projects[i].add_checkin(today_date(), state, note);
            self.save_project(vault, &id);
        }
        if let Some(o) = &mut self.obra {
            o.checkin_open = false;
            o.checkin_note.clear();
            o.saved_at = Some(Instant::now());
        }
    }

    // ── focus ──────────────────────────────────────────────────────────────

    pub fn obra_start_focus(&mut self, vault: &Vault) {
        let Some(o) = &self.obra else { return };
        let id = o.project.clone();
        let stage = o.focus_stage.clone();
        let intention = o.focus_intention.clone();
        self.start_project_timer(vault, &id, stage.as_deref(), &intention);
        if let Some(o) = &mut self.obra {
            o.focus_open = false;
        }
    }

    pub fn obra_open_link(&mut self, stage: Option<String>) {
        if let Some(o) = &mut self.obra {
            o.link_open = true;
            o.link_query.clear();
            o.link_stage = stage;
            o.link_first = true;
        }
    }
}

fn today_date() -> NaiveDate {
    ateliet_core::datefmt::today().date()
}

fn safe_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '#' | '[' | ']' | '^') { '-' } else { c })
        .collect();
    let safe = safe.trim().trim_matches('.').trim();
    if safe.is_empty() { "Etapa".to_string() } else { safe.to_string() }
}

// ── the page ────────────────────────────────────────────────────────────────

#[derive(Clone, PartialEq, Eq)]
enum Nav {
    None,
    Board,
    Home,
    Stage(String),
    Brief,
    Tasks,
    Materials,
    Decisions,
    Questions,
    Sessions,
}

pub fn ui(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
    let Some(pr) = t.obra_project().cloned() else {
        t.obra = None;
        return;
    };
    let mut nav = Nav::None;
    breadcrumb(t, ui, &pr, p, &mut nav);
    ui.add_space(6.0);
    let section = t.obra.as_ref().map(|o| o.section.clone()).unwrap_or(Section::Home);
    let fade = ui.ctx().animate_bool_with_time(egui::Id::unique(("obra-fade", format!("{:?}", section))), true, 0.10);
    ui.set_opacity(fade);
    if !matches!(section, Section::Home) {
        if kit::quiet(ui, Some(icons::ARROW_LEFT), "Voltar à obra", p).clicked() {
            nav = Nav::Home;
        }
        ui.add_space(2.0);
    }
    match section {
        Section::Home => overview(t, ui, vault, p, today, &pr, &mut nav, out),
        Section::Stage(stage) => column(ui, 820.0, |ui| stage_page(t, ui, vault, p, today, &pr, &stage, &mut nav, out)),
        Section::Brief => column(ui, 820.0, |ui| brief_page(t, ui, p, &pr)),
        Section::Tasks => column(ui, 880.0, |ui| tasks_page(t, ui, vault, p, &pr)),
        Section::Materials => column(ui, 880.0, |ui| materials_page(t, ui, vault, p, &pr, out)),
        Section::Decisions => column(ui, 880.0, |ui| decisions_page(t, ui, vault, p, &pr)),
        Section::Questions => column(ui, 880.0, |ui| questions_page(t, ui, vault, p, &pr)),
        Section::Sessions => column(ui, 880.0, |ui| sessions_page(t, ui, vault, p, today, &pr)),
    }
    if let Some(o) = &mut t.obra {
        o.section = match &nav {
            Nav::Stage(s) => Section::Stage(s.clone()),
            Nav::Brief => Section::Brief,
            Nav::Tasks => Section::Tasks,
            Nav::Materials => Section::Materials,
            Nav::Decisions => Section::Decisions,
            Nav::Questions => Section::Questions,
            Nav::Sessions => Section::Sessions,
            _ => o.section.clone(),
        };
    }
    match nav {
        Nav::Board => t.close_obra(vault),
        Nav::Home => t.obra_home(vault),
        Nav::Stage(stage) => t.obra_open_stage(vault, &stage),
        Nav::Brief => t.obra_open_brief(vault),
        Nav::Tasks => t.obra_open_section(vault, Section::Tasks),
        Nav::Materials => t.obra_open_section(vault, Section::Materials),
        Nav::Decisions => t.obra_open_section(vault, Section::Decisions),
        Nav::Questions => t.obra_open_section(vault, Section::Questions),
        Nav::Sessions => t.obra_open_section(vault, Section::Sessions),
        Nav::None => {}
    }
    link_picker(t, ui, vault, p, &pr);
    focus_dialog(t, ui, vault, p, &pr);
}

/// A page column: a chapter is a note, so it sits in a readable measure
/// instead of stretching to the width of the window.
fn column(ui: &mut egui::Ui, max: f32, add: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width().min(max);
    let side = ((ui.available_width() - width) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            add(ui);
        });
    });
}

fn breadcrumb(t: &mut Tracker, ui: &mut egui::Ui, pr: &Project, p: Palette, nav: &mut Nav) {
    let here = t.obra.as_ref().map(|o| o.section.clone()).unwrap_or(Section::Home);
    ui.horizontal(|ui| {
        if crumb(ui, "Ateliê", false, p) {
            *nav = Nav::Board;
        }
        crumb_sep(ui, p);
        if crumb(ui, &pr.name, !matches!(here, Section::Home), p) {
            *nav = Nav::Home;
        }
        match &here {
            Section::Stage(stage) => {
                crumb_sep(ui, p);
                crumb(ui, stage, true, p);
            }
            Section::Brief => {
                crumb_sep(ui, p);
                crumb(ui, "Brief", true, p);
            }
            Section::Tasks => {
                crumb_sep(ui, p);
                crumb(ui, "Tarefas", true, p);
            }
            Section::Materials => {
                crumb_sep(ui, p);
                crumb(ui, "Materiais", true, p);
            }
            Section::Decisions => {
                crumb_sep(ui, p);
                crumb(ui, "Decisões", true, p);
            }
            Section::Questions => {
                crumb_sep(ui, p);
                crumb(ui, "Questões", true, p);
            }
            Section::Sessions => {
                crumb_sep(ui, p);
                crumb(ui, "Sessões", true, p);
            }
            Section::Home => {}
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let saved = t.obra.as_ref().is_some_and(|o| o.dirty_project || o.dirty_stage);
            if saved {
                ui.label(RichText::new("salvando…").font(FontId::proportional(9.5)).color(p.faint));
            } else if t.obra.as_ref().and_then(|o| o.saved_at).is_some() {
                ui.label(RichText::new("salvo").font(FontId::proportional(9.5)).color(p.faint));
            }
        });
    });
}

fn crumb(ui: &mut egui::Ui, text: &str, current: bool, p: Palette) -> bool {
    let color = if current { p.text } else { p.muted };
    ui.add(egui::Label::new(RichText::new(text).font(if current { kit::medium(11.0) } else { FontId::proportional(11.0) }).color(color)).sense(Sense::click())).clicked()
}

fn crumb_sep(ui: &mut egui::Ui, p: Palette) {
    ui.label(RichText::new(icons::CHEVRON_RIGHT).font(kit::icon_font(10.0)).color(p.faint));
}

// ── overview ────────────────────────────────────────────────────────────────

fn overview(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, pr: &Project, nav: &mut Nav, out: &mut Vec<Out>) {
    let color = widgets::color(&pr.color, p.accent);
    project_header(t, ui, vault, p, today, pr, color, out);
    ui.add_space(14.0);
    let current = current_stage(t, pr);
    agora(t, ui, vault, p, pr, color, nav, current);
    ui.add_space(18.0);
    stages(t, ui, vault, p, today, pr, color, nav, current);
    ui.add_space(16.0);
    mesa(ui, p, today, pr, nav);
    ui.add_space(14.0);
    brief_excerpt(ui, p, pr, nav);
    ui.add_space(10.0);
    checkin_strip(t, ui, vault, p, today, pr);
}

fn project_header(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, pr: &Project, color: Color32, out: &mut Vec<Out>) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 22.0, widgets::tone(color, p, 0.18));
        ui.painter().text(r.center(), Align2::CENTER_CENTER, widgets::project_icon(&pr.icon), kit::icon_font(20.0), color);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&pr.name).font(kit::bold(25.0)).color(p.text));
                if pr.stage == projects::Stage::Paused {
                    ui.label(RichText::new("em pausa").font(kit::medium(9.0)).color(p.faint));
                }
            });
            let mut meta = format!("{} · {}", pr.area, pr.stage.label());
            if let Some(d) = pr.due {
                meta.push_str(&format!(" · prazo {}", widgets::date_short(d)));
            }
            if pr.needs_attention(today) {
                meta.push_str(&format!(" · sem sessão há {} dias", pr.quiet_days(today)));
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(meta).font(FontId::proportional(10.5)).color(if pr.needs_attention(today) { p.accent_strong } else { p.faint }));
                if let Some(c) = pr.last_checkin() {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.0, state_color(c.state, p));
                    ui.label(RichText::new(c.state.label()).font(FontId::proportional(9.5)).color(state_color(c.state, p)));
                }
            });
            if !pr.description.trim().is_empty() {
                ui.label(RichText::new(&pr.description).font(FontId::proportional(11.0)).color(p.muted));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            menu(t, ui, vault, p, pr, out);
            if let Some(secs) = t.project_timer_seconds().filter(|_| t.project_timer_running(&pr.id)) {
                let label = format!("FOCUS  {}", widgets::duration_label(secs));
                if kit::button(ui, Some(icons::PAUSE), &label, p).clicked() {
                    t.stop_project_timer(vault);
                }
                ui.ctx().request_repaint_after(StdDuration::from_millis(500));
            } else {
                if kit::button(ui, Some(icons::TIMER), "Registrar", p).clicked() {
                    t.session_editor = Some(super::editor::SessionEditor::new(pr, today));
                }
                if kit::button(ui, Some(icons::FOCUS), "Focar", p).clicked() {
                    let current = current_stage(t, pr);
                    let stage = current.map(|i| pr.milestones[i].text.clone()).or_else(|| pr.next_step().map(|(_, m)| m.text.clone()));
                    let intention = current
                        .and_then(|i| pr.tasks_for_stage(&pr.milestones[i].text).into_iter().find(|t| t.is_open()).map(|t| t.text.clone()))
                        .or_else(|| pr.next_action().and_then(|(_, _, task)| task.map(|t| t.text.clone())))
                        .or_else(|| stage.clone())
                        .unwrap_or_default();
                    if let Some(o) = &mut t.obra {
                        o.focus_stage = stage;
                        o.focus_intention = intention;
                        o.focus_open = true;
                    }
                }
            }
        });
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        widgets::ring(ui, 58.0, pr.progress(), 5.0, color, p.bg_active, &format!("{}%", pr.progress_percent()), if pr.milestones.is_empty() { "manual" } else { "etapas" });
        ui.add_space(12.0);
        let done = pr.done_milestones();
        let total = pr.milestones.len();
        let mut meta = format!("{done}/{total} etapas");
        if pr.minutes_total() > 0 {
            meta.push_str(&format!(" · {} de trabalho", super::projetos::minutes_label(pr.minutes_total())));
        }
        if let Some(d) = pr.last_worked() {
            meta.push_str(&format!(" · última sessão {}", widgets::relative(d, today)));
        }
        ui.label(RichText::new(meta).font(FontId::proportional(10.5)).color(p.muted));
    });
}

fn current_stage(t: &Tracker, pr: &Project) -> Option<usize> {
    if t.project_timer_running(&pr.id) {
        if let Some(stage) = t.project_timer_stage() {
            if let Some(index) = pr.stage_index(stage) {
                return Some(index);
            }
        }
    }
    if let Some(stage) = t.obra.as_ref().and_then(|o| o.last_stage.as_deref()) {
        if let Some(index) = pr.stage_index(stage) {
            if pr.milestones.get(index).is_some_and(|m| !m.done) {
                return Some(index);
            }
        }
    }
    pr.next_step().map(|(index, _)| index)
}

fn agora(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, pr: &Project, color: Color32, nav: &mut Nav, current: Option<usize>) {
    let next = match current {
        Some(index) if index < pr.milestones.len() => {
            let m = &pr.milestones[index];
            let task = pr.tasks_for_stage(&m.text).into_iter().find(|t| t.is_open());
            Some((index, m.text.clone(), task.map(|t| t.text.clone())))
        }
        _ => pr.next_action().map(|(i, m, task)| (i, m.text.clone(), task.map(|t| t.text.clone()))),
    };
    egui::Frame::new()
        .fill(widgets::tone(color, p, 0.09))
        .stroke(Stroke::new(1.0_f32, widgets::tone(color, p, 0.24)))
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("AGORA").font(kit::medium(8.5)).color(mix(color, p.text, 0.35)));
                if let Some((index, _, _)) = &next {
                    ui.label(RichText::new(format!("etapa {}", index + 1)).font(FontId::proportional(9.0)).color(p.faint));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((_, stage, _)) = &next {
                        if kit::quiet(ui, Some(icons::ARROW_RIGHT), "Abrir etapa", p).clicked() {
                            *nav = Nav::Stage(stage.clone());
                        }
                        if kit::primary_icon(ui, icons::FOCUS, "Focar nesta etapa", p).clicked() {
                            if let Some(o) = &mut t.obra {
                                o.focus_stage = Some(stage.clone());
                                o.focus_intention = next.as_ref().and_then(|(_, _, task)| task.clone()).unwrap_or_else(|| stage.clone());
                                o.focus_open = true;
                            }
                        }
                    }
                });
            });
            ui.add_space(3.0);
            match &next {
                Some((_, stage, task)) => {
                    ui.label(RichText::new(stage).font(kit::bold(19.0)).color(p.text));
                    if let Some(task) = task {
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
                            ui.painter().circle_stroke(r.center(), 4.0, Stroke::new(1.1_f32, color));
                            ui.label(RichText::new(task).font(FontId::proportional(13.0)).color(p.muted));
                        });
                    } else {
                        ui.add_space(2.0);
                        ui.label(RichText::new("Abra a etapa para definir a primeira tarefa.").font(FontId::proportional(11.0)).color(p.faint));
                    }
                }
                None if pr.milestones.is_empty() => {
                    ui.label(RichText::new("Esta obra ainda não tem etapas.").font(kit::bold(18.0)).color(p.text));
                    ui.label(RichText::new("Comece por uma lista curta do que precisa existir.").font(FontId::proportional(11.0)).color(p.muted));
                }
                None => {
                    ui.label(RichText::new("Todas as etapas estão cumpridas.").font(kit::bold(18.0)).color(p.text));
                    ui.label(RichText::new("É hora de encerrar, revisar e pôr no mundo.").font(FontId::proportional(11.0)).color(p.muted));
                }
            }
            if t.project_timer_running(&pr.id) {
                if let Some(secs) = t.project_timer_seconds() {
                    ui.add_space(6.0);
                    let intention = t.project_timer_intention().map(str::to_string).unwrap_or_else(|| "em foco".into());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icons::FOCUS).font(kit::icon_font(11.0)).color(color));
                        ui.label(RichText::new(format!("{} · {}", widgets::duration_label(secs), intention)).font(FontId::proportional(10.5)).color(p.text));
                        if kit::quiet(ui, Some(icons::PAUSE), "Parar", p).clicked() {
                            t.stop_project_timer(vault);
                        }
                    });
                    ui.ctx().request_repaint_after(StdDuration::from_millis(500));
                }
            }
        });
}

fn stages(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, pr: &Project, color: Color32, nav: &mut Nav, current: Option<usize>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Etapas").font(kit::medium(UI_SMALL)).color(p.faint));
        ui.label(RichText::new(format!("{} · {} feitas", pr.milestones.len(), pr.done_milestones())).font(FontId::proportional(9.5)).color(p.faint));
    });
    ui.add_space(6.0);
    let w = ui.available_width();
    let cols = if w >= 760.0 { 2 } else { 1 };
    let gap = 10.0;
    let card_w = (w - gap * (cols - 1) as f32) / cols as f32;
    for (row_index, row) in pr.milestones.chunks(cols).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (col, m) in row.iter().enumerate() {
                let index = row_index * cols + col;
                stage_card(t, ui, vault, p, today, pr, m, index, card_w, color, nav, current);
            }
        });
        ui.add_space(gap);
    }
    let add = ui.add(egui::TextEdit::singleline(&mut t.new_milestone).hint_text("Nova etapa…").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 5)));
    let enter = add.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if enter && !t.new_milestone.trim().is_empty() {
        let value = t.new_milestone.clone();
        t.obra_add_stage(vault, &value);
        t.new_milestone.clear();
        add.request_focus();
    }
}

fn stage_card(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, pr: &Project, m: &Milestone, index: usize, width: f32, color: Color32, nav: &mut Nav, current_index: Option<usize>) {
    let current = current_index == Some(index);
    let tasks = pr.tasks_for_stage(&m.text);
    let done_tasks = tasks.iter().filter(|t| t.done).count();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 80.0), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("stage-hover", pr.id.clone(), index)), hovered, 0.06);
    let fill = mix(p.bg_secondary, p.bg_hover, hover);
    let border = if current { Stroke::new(1.4_f32, mix(p.border, color, 0.7)) } else { Stroke::new(1.0_f32, mix(p.border, p.border_strong, hover)) };
    ui.painter().rect_filled(rect, 10.0, fill);
    ui.painter().rect_stroke(rect, 10.0, border, egui::StrokeKind::Inside);
    if current {
        let pill = egui::Rect::from_min_size(egui::pos2(rect.right() - 58.0, rect.top() + 9.0), egui::vec2(48.0, 15.0));
        ui.painter().rect_filled(pill, 7.0, widgets::tone(color, p, 0.16));
        ui.painter().text(pill.center(), Align2::CENTER_CENTER, "AGORA", kit::medium(7.5), color);
    }
    let left = rect.left() + 12.0;
    let status = egui::pos2(left + 6.0, rect.top() + 19.0);
    if m.done {
        ui.painter().circle_filled(status, 7.0, color);
        ui.painter().text(status, Align2::CENTER_CENTER, icons::CHECK, kit::icon_font(8.0), p.on_accent);
    } else if current {
        ui.painter().circle_stroke(status, 7.0, Stroke::new(1.5_f32, color));
        ui.painter().circle_filled(status, 2.5, color);
    } else {
        ui.painter().circle_stroke(status, 7.0, Stroke::new(1.2_f32, p.border_strong));
    }
    let title_x = left + 20.0;
    let title_w = (rect.right() - title_x - if current { 66.0 } else { 12.0 }).max(20.0);
    let galley = ui.painter().layout_no_wrap(m.text.clone(), kit::medium(12.5), if m.done { p.faint } else { p.text });
    ui.painter().with_clip_rect(egui::Rect::from_min_size(egui::pos2(title_x, rect.top() + 9.0), egui::vec2(title_w, 20.0))).galley(egui::pos2(title_x, rect.top() + 11.0), galley, if m.done { p.faint } else { p.text });
    let preview = if m.done {
        "concluída".to_string()
    } else if let Some(task) = tasks.iter().find(|t| !t.done) {
        task.text.clone()
    } else {
        let body = pr.stage_body(&m.text);
        if body.trim().is_empty() { "clique para escrever".to_string() } else { first_lines(&body, 1, 90) }
    };
    let preview_color = if m.done { p.faint } else if tasks.iter().any(|t| !t.done) { p.muted } else { p.faint };
    let preview_galley = ui.painter().layout(preview, FontId::proportional(9.5), preview_color, title_w);
    ui.painter().with_clip_rect(egui::Rect::from_min_size(egui::pos2(title_x, rect.top() + 29.0), egui::vec2(title_w, 22.0))).galley(egui::pos2(title_x, rect.top() + 30.0), preview_galley, preview_color);
    let mut meta: Vec<(String, Color32)> = Vec::new();
    if let Some(d) = m.date {
        let late = !m.done && d < today;
        meta.push((d.format("%d/%m").to_string(), if late { p.error } else { p.faint }));
    }
    if !tasks.is_empty() {
        meta.push((format!("{}/{} tarefas", done_tasks, tasks.len()), p.faint));
    }
    if m.note.is_some() {
        meta.push(("nota própria".to_string(), p.faint));
    }
    let mut x = left;
    let y = rect.bottom() - 16.0;
    for (text, c) in meta {
        let g = ui.painter().layout_no_wrap(text, FontId::proportional(9.0), c);
        if x + g.size().x > rect.right() - 10.0 {
            break;
        }
        ui.painter().galley(egui::pos2(x, y), g.clone(), c);
        x += g.size().x + 10.0;
    }
    if !tasks.is_empty() {
        let bar = egui::Rect::from_min_size(egui::pos2(left, rect.bottom() - 6.0), egui::vec2((rect.width() - 24.0).max(20.0), 3.0));
        ui.painter().rect_filled(bar, 1.5, mix(p.bg, p.border, 0.55));
        let frac = done_tasks as f32 / tasks.len() as f32;
        if frac > 0.0 {
            ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * frac, 3.0)), 1.5, color);
        }
    }
    if resp.clicked() {
        *nav = Nav::Stage(m.text.clone());
    }
    resp.context_menu(|ui| {
        if kit::menu_item(ui, icons::NOTEBOOK_PEN, "Abrir etapa", p) {
            *nav = Nav::Stage(m.text.clone());
            ui.close();
        }
        if kit::menu_item(ui, icons::CHECK, if m.done { "Reabrir etapa" } else { "Marcar como feita" }, p) {
            t.obra_toggle_stage(vault, &m.text);
            ui.close();
        }
        if kit::menu_item(ui, icons::TRASH_2, "Remover etapa", p) {
            t.obra_remove_stage(vault, &m.text);
            ui.close();
        }
    });
    let _ = color;
}

// ── the desk: brief, materials, decisions, questions, sessions ─────────────

fn mesa(ui: &mut egui::Ui, p: Palette, today: NaiveDate, pr: &Project, nav: &mut Nav) {
    ui.label(RichText::new("Mesa").font(kit::medium(UI_SMALL)).color(p.faint));
    ui.add_space(6.0);
    let w = ui.available_width();
    let cols = if w >= 1120.0 { 5 } else if w >= 760.0 { 3 } else if w >= 560.0 { 2 } else { 1 };
    let gap = 10.0;
    let card_w = (w - gap * (cols - 1) as f32) / cols as f32;
    let open_tasks = pr.tasks.iter().filter(|t| !t.done).count();
    let cards: Vec<(&str, String, String, String, Nav)> = vec![
        (
            icons::LINK_2,
            format!("{}", pr.materials.len()),
            "Materiais".into(),
            pr.materials.iter().take(2).map(|m| m.label.as_str()).collect::<Vec<_>>().join(" · "),
            Nav::Materials,
        ),
        (
            icons::LIST_CHECKS,
            format!("{open_tasks}"),
            "Tarefas".into(),
            pr.tasks.iter().find(|t| !t.done).map(|t| t.text.clone()).unwrap_or_default(),
            Nav::Tasks,
        ),
        (
            icons::MESSAGE_SQUARE_QUOTE,
            format!("{}", pr.decisions.len()),
            "Decisões".into(),
            pr.decisions.first().map(|d| d.text.clone()).unwrap_or_default(),
            Nav::Decisions,
        ),
        (
            icons::CIRCLE_HELP,
            format!("{}", pr.questions.len()),
            "Questões".into(),
            pr.questions.first().cloned().unwrap_or_default(),
            Nav::Questions,
        ),
        (
            icons::TIMER,
            super::projetos::minutes_label(pr.minutes_total()),
            "Sessões".into(),
            pr.last_worked().map(|d| format!("última {}", widgets::relative(d, today))).unwrap_or_else(|| "sem sessões".into()),
            Nav::Sessions,
        ),
    ];
    for row in cards.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (icon, value, label, preview, target) in row {
                mesa_card(ui, p, icon, value.as_str(), label.as_str(), preview.as_str(), card_w, target.clone(), nav);
            }
        });
        ui.add_space(gap);
    }
}

#[allow(clippy::too_many_arguments)]
fn mesa_card(ui: &mut egui::Ui, p: Palette, icon: &str, value: &str, label: &str, preview: &str, width: f32, target: Nav, nav: &mut Nav) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 78.0), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    let hover = ui.ctx().animate_bool_with_time(egui::Id::unique(("mesa-hover", label, value)), hovered, 0.06);
    ui.painter().rect_filled(rect, 10.0, mix(p.bg_secondary, p.bg_hover, hover));
    ui.painter().rect_stroke(rect, 10.0, Stroke::new(1.0_f32, mix(p.border, p.border_strong, hover)), egui::StrokeKind::Inside);
    let left = rect.left() + 12.0;
    ui.painter().text(egui::pos2(left, rect.top() + 12.0), Align2::LEFT_TOP, icon, kit::icon_font(13.0), p.muted);
    let value_galley = ui.painter().layout_no_wrap(value.to_string(), kit::medium(15.0), p.text);
    ui.painter().galley(egui::pos2(left + 22.0, rect.top() + 8.0), value_galley, p.text);
    ui.painter().text(egui::pos2(left, rect.top() + 34.0), Align2::LEFT_TOP, label, kit::medium(9.0), p.faint);
    if !preview.is_empty() {
        let galley = ui.painter().layout(preview.to_string(), FontId::proportional(9.5), p.muted, (width - 24.0).max(20.0));
        let y = rect.top() + 48.0;
        ui.painter().with_clip_rect(rect.shrink(6.0)).galley(egui::pos2(left, y), galley, p.muted);
    }
    if resp.clicked() {
        *nav = target;
    }
}

fn brief_excerpt(ui: &mut egui::Ui, p: Palette, pr: &Project, nav: &mut Nav) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 70.0), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    ui.painter().rect_filled(rect, 10.0, if hovered { p.bg_hover } else { p.bg_secondary });
    ui.painter().rect_stroke(rect, 10.0, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
    let left = rect.left() + 12.0;
    ui.painter().text(egui::pos2(left, rect.top() + 11.0), Align2::LEFT_TOP, "BRIEF", kit::medium(8.5), p.faint);
    let text = if pr.brief.trim().is_empty() {
        "Escreva o que esta obra é, para quem e como você saberá que ela ficou pronta.".to_string()
    } else {
        first_lines(&pr.brief, 2, 220)
    };
    let color = if pr.brief.trim().is_empty() { p.muted } else { p.text };
    let galley = ui.painter().layout(text, FontId::proportional(11.0), color, (rect.width() - 24.0).max(20.0));
    ui.painter().with_clip_rect(rect.shrink(4.0)).galley(egui::pos2(left, rect.top() + 27.0), galley, color);
    if resp.clicked() {
        *nav = Nav::Brief;
    }
}

fn checkin_strip(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, pr: &Project) {
    let open = t.obra.as_ref().is_some_and(|o| o.checkin_open);
    if open {
        let mut state = t.obra.as_ref().map(|o| o.checkin_state).unwrap_or(CheckInState::OnTrack);
        let mut note = t.obra.as_ref().map(|o| o.checkin_note.clone()).unwrap_or_default();
        egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Check-in").font(kit::medium(UI_SMALL)).color(p.faint));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::quiet(ui, None, "Cancelar", p).clicked() {
                        if let Some(o) = &mut t.obra {
                            o.checkin_open = false;
                        }
                    }
                    if kit::primary(ui, "Registrar", p).clicked() {
                        let note = note.clone();
                        t.obra_add_checkin(vault, state, &note);
                    }
                });
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                for (s, label) in [(CheckInState::OnTrack, "Em dia"), (CheckInState::Attention, "Atenção"), (CheckInState::Blocked, "Travado")] {
                    if widgets::chip(ui, label, state == s, p).clicked() {
                        state = s;
                    }
                }
            });
            ui.add_space(5.0);
            ui.add(egui::TextEdit::multiline(&mut note).hint_text("Como a obra está indo? O que mudou?").desired_rows(2).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 6)));
        });
        if let Some(o) = &mut t.obra {
            o.checkin_state = state;
            o.checkin_note = note;
        }
        return;
    }
    let last = pr.last_checkin();
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
        if let Some(c) = last {
            ui.painter().circle_filled(r.center(), 3.5, state_color(c.state, p));
        } else {
            ui.painter().circle_stroke(r.center(), 3.5, Stroke::new(1.0_f32, p.border_strong));
        }
        if let Some(c) = last {
            ui.label(RichText::new(format!("{} · {}", c.state.label(), widgets::relative(c.date, today))).font(FontId::proportional(9.5)).color(p.muted));
            if !c.note.is_empty() {
                ui.label(RichText::new(format!("— {}", c.note)).font(FontId::proportional(9.5)).color(p.faint));
            }
        } else {
            ui.label(RichText::new("Sem check-ins ainda. Um por semana já dá ritmo.").font(FontId::proportional(9.5)).color(p.faint));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::quiet(ui, Some(icons::MESSAGE_SQUARE_TEXT), "Check-in", p).clicked() {
                if let Some(o) = &mut t.obra {
                    o.checkin_open = true;
                    o.checkin_state = last.map(|c| c.state).unwrap_or(CheckInState::OnTrack);
                    o.checkin_note.clear();
                }
            }
        });
    });
}

// ── stage page ──────────────────────────────────────────────────────────────

fn stage_page(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, pr: &Project, stage: &str, nav: &mut Nav, out: &mut Vec<Out>) {
    let Some(index) = pr.stage_index(stage) else {
        ui.label(RichText::new("Esta etapa não existe mais.").font(FontId::proportional(12.0)).color(p.muted));
        if kit::button(ui, Some(icons::ARROW_LEFT), "Voltar à obra", p).clicked() {
            *nav = Nav::Home;
        }
        return;
    };
    let m = &pr.milestones[index];
    let color = widgets::color(&pr.color, p.accent);
    let note = t.obra.as_ref().and_then(|o| o.stage_note.clone());
    let mut date_edit = t.obra.as_ref().and_then(|o| o.date_edit.clone());
    ui.horizontal(|ui| {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::click());
        if m.done {
            ui.painter().circle_filled(r.center(), 9.5, color);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHECK, kit::icon_font(10.0), p.on_accent);
        } else {
            ui.painter().circle_stroke(r.center(), 9.5, Stroke::new(1.5_f32, color));
        }
        if resp.clicked() {
            t.obra_toggle_stage(vault, stage);
        }
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(&m.text).font(kit::bold(24.0)).color(if m.done { p.faint } else { p.text }));
            let mut meta = format!("{} · etapa {} de {}", pr.name, index + 1, pr.milestones.len());
            if let Some(d) = m.date {
                meta.push_str(&format!(" · {}", widgets::date_short(d)));
            }
            if let Some(path) = &note {
                meta.push_str(&format!(" · nota própria: {}", path));
            }
            ui.label(RichText::new(meta).font(FontId::proportional(9.5)).color(if m.date.is_some_and(|d| !m.done && d < today) { p.error } else { p.faint }));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.menu_button(RichText::new(icons::ELLIPSIS).font(kit::icon_font(15.0)), |ui| {
                if kit::menu_item(ui, icons::CALENDAR, "Definir o prazo", p) {
                    date_edit = Some(m.date.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default());
                    ui.close();
                }
                if note.is_none() && t.obra.as_ref().is_some_and(|o| !o.stage_body.trim().is_empty()) {
                    if kit::menu_item(ui, icons::NOTEBOOK_PEN, "Aprofundar em nota própria", p) {
                        t.obra_promote_stage(vault);
                        ui.close();
                    }
                } else if note.is_some() && kit::menu_item(ui, icons::FILE_TEXT, "Abrir nota da etapa", p) {
                    if let Some(path) = &note {
                        out.push(Out::Open(path.clone()));
                    }
                    ui.close();
                }
                ui.separator();
                if kit::menu_item(ui, icons::TRASH_2, "Remover etapa", p) {
                    t.obra_remove_stage(vault, stage);
                    *nav = Nav::Home;
                    ui.close();
                }
            });
            if kit::primary_icon(ui, icons::FOCUS, "Focar nesta etapa", p).clicked() {
                if let Some(o) = &mut t.obra {
                    o.focus_stage = Some(stage.to_string());
                    o.focus_intention = pr.tasks_for_stage(stage).into_iter().find(|t| t.is_open()).map(|t| t.text.clone()).unwrap_or_else(|| stage.to_string());
                    o.focus_open = true;
                }
            }
            if index + 1 < pr.milestones.len() {
                if kit::icon_button(ui, icons::CHEVRON_RIGHT, "Próxima etapa", false, p).clicked() {
                    *nav = Nav::Stage(pr.milestones[index + 1].text.clone());
                }
            }
            if index > 0 {
                if kit::icon_button(ui, icons::CHEVRON_LEFT, "Etapa anterior", false, p).clicked() {
                    *nav = Nav::Stage(pr.milestones[index - 1].text.clone());
                }
            }
        });
    });
    ui.add_space(8.0);
    if let Some(text) = date_edit.clone() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Prazo desta etapa").font(FontId::proportional(10.0)).color(p.faint));
            let mut text = text;
            let resp = ui.add(egui::TextEdit::singleline(&mut text).hint_text("AAAA-MM-DD").desired_width(120.0).margin(egui::Margin::symmetric(8, 5)));
            if resp.changed() {
                date_edit = Some(text.clone());
            }
            if kit::primary(ui, "Guardar", p).clicked() {
                t.obra_set_stage_date(vault, stage, &text);
                date_edit = None;
            }
            if kit::quiet(ui, None, "Limpar", p).clicked() {
                t.obra_set_stage_date(vault, stage, "");
                date_edit = None;
            }
            if kit::quiet(ui, None, "Cancelar", p).clicked() {
                date_edit = None;
            }
        });
        ui.add_space(4.0);
    } else if !m.done {
        if kit::quiet(ui, Some(icons::CALENDAR), if m.date.is_some() { "Mudar o prazo" } else { "Definir um prazo" }, p).clicked() {
            date_edit = Some(m.date.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default());
        }
    }
    if let Some(o) = &mut t.obra {
        o.date_edit = date_edit;
    }
    ui.add_space(6.0);
    kit::hairline(ui, p);
    ui.add_space(8.0);

    // The writing surface. A calm column, the same live editor as the notes.
    let w = ui.available_width();
    ui.vertical(|ui| {
        ui.set_width(w);
            let empty = t.obra.as_ref().is_some_and(|o| o.stage_body.trim().is_empty());
            if empty {
                ui.label(RichText::new("Escreva sobre esta etapa — use ### para subtítulos. Para textos longos, aprofunde em nota própria.").font(FontId::proportional(11.0)).color(p.faint));
                ui.add_space(3.0);
            }
            let id = egui::Id::unique(("obra-stage-editor", pr.id.clone(), stage.to_string()));
            let mut body = t.obra.as_mut().map(|o| std::mem::take(&mut o.stage_body)).unwrap_or_default();
            let mut cache = t.obra.as_mut().map(|o| std::mem::take(&mut o.editor)).unwrap_or_default();
            let styles = crate::editor::Styles::live(15.5, p);
            let resp = ui.add(crate::editor::editor_widget(&mut body, id, &mut cache, &styles, 7));
            let changed = resp.changed();
            if let Some(o) = &mut t.obra {
                o.stage_body = body;
                o.editor = cache;
            }
            if changed {
                t.obra_stage_changed();
            }
            ui.add_space(8.0);
            let words = t.obra.as_ref().map(|o| o.stage_body.split_whitespace().count()).unwrap_or(0);
            let status = if t.obra.as_ref().is_some_and(|o| o.dirty_project || o.dirty_stage) { "salvando…" } else { "salvo sozinho" };
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{words} palavras · {status}")).font(FontId::proportional(9.0)).color(p.faint));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if note.is_some() {
                        if kit::quiet(ui, Some(icons::FILE_TEXT), "Abrir nota da etapa", p).clicked() {
                            if let Some(path) = &note {
                                out.push(Out::Open(path.clone()));
                            }
                        }
                    } else {
                        let has_text = t.obra.as_ref().is_some_and(|o| !o.stage_body.trim().is_empty());
                        if has_text && kit::quiet(ui, Some(icons::NOTEBOOK_PEN), "Aprofundar em nota própria", p).clicked() {
                            t.obra_promote_stage(vault);
                        }
                    }
                });
            });
        });
    ui.add_space(12.0);
    kit::hairline(ui, p);
    ui.add_space(10.0);

    // Tasks of this stage.
    let tasks: Vec<(usize, ProjectTask)> = pr.tasks.iter().cloned().enumerate().filter(|(_, t)| t.stage.as_deref().is_some_and(|s| model::normalize(s) == model::normalize(stage))).collect();
    ui.horizontal(|ui| {
        section_head_inline(ui, "Tarefas desta etapa", &format!("{}/{}", tasks.iter().filter(|(_, t)| t.done).count(), tasks.len()), p);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::quiet(ui, Some(icons::ARROW_RIGHT), "Ver todas", p).clicked() {
                *nav = Nav::Tasks;
            }
        });
    });
    if tasks.is_empty() {
        ui.label(RichText::new("Nenhuma tarefa ainda. Uma etapa grande fica menor quando vira uma lista curta.").font(FontId::proportional(10.5)).color(p.muted));
    }
    let task_count = tasks.len();
    for (pos, (task_index, task)) in tasks.iter().enumerate() {
        task_row(t, ui, vault, p, task, *task_index, color, pos > 0, pos + 1 < task_count);
    }
    let mut task_text = t.obra.as_ref().map(|o| o.task_text.clone()).unwrap_or_default();
    let add = ui.add(egui::TextEdit::singleline(&mut task_text).hint_text("Nova tarefa nesta etapa…").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 5)));
    if let Some(o) = &mut t.obra {
        o.task_text = task_text.clone();
    }
    let enter = add.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if enter && !task_text.trim().is_empty() {
        t.obra_add_task(vault, Some(stage), &task_text);
        if let Some(o) = &mut t.obra {
            o.task_text.clear();
        }
        add.request_focus();
    }
    ui.add_space(12.0);

    // Materials of this stage.
    let mats: Vec<(usize, Material)> = pr.materials.iter().cloned().enumerate().filter(|(_, m)| m.stage.as_deref().is_some_and(|s| model::normalize(s) == model::normalize(stage))).collect();
    ui.horizontal(|ui| {
        section_head_inline(ui, "Materiais", &format!("{}", mats.len()), p);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::quiet(ui, Some(icons::PLUS), "Adicionar", p).clicked() {
                t.obra_open_link(Some(stage.to_string()));
            }
            if kit::quiet(ui, Some(icons::ARROW_RIGHT), "Ver todos", p).clicked() {
                *nav = Nav::Materials;
            }
        });
    });
    if mats.is_empty() {
        ui.label(RichText::new("Nenhuma referência nesta etapa. Pendure uma nota, um storyboard ou um link.").font(FontId::proportional(10.5)).color(p.muted));
    }
    for (index, m) in &mats {
        material_row(t, ui, vault, p, pr, m, *index, out);
    }
    ui.add_space(12.0);

    // Decisions and sessions, quietly.
    if !pr.decisions.is_empty() {
        ui.horizontal(|ui| {
            section_head_inline(ui, "Decisões da obra", &format!("{}", pr.decisions.len()), p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::quiet(ui, Some(icons::ARROW_RIGHT), "Ver todas", p).clicked() {
                    *nav = Nav::Decisions;
                }
            });
        });
        for d in pr.decisions.iter().take(2) {
            let mut line = d.text.clone();
            if !d.why.is_empty() {
                line.push_str(&format!(" · {}", d.why));
            }
            ui.label(RichText::new(line).font(FontId::proportional(10.5)).color(p.muted));
        }
        ui.add_space(8.0);
    }
    let stage_minutes: u32 = pr.sessions.iter().filter(|s| s.stage.as_deref().is_some_and(|x| model::normalize(x) == model::normalize(stage))).map(|s| s.minutes).sum();
    ui.horizontal(|ui| {
        ui.label(RichText::new(icons::TIMER).font(kit::icon_font(10.0)).color(p.faint));
        if stage_minutes > 0 {
            ui.label(RichText::new(format!("{} nesta etapa", super::projetos::minutes_label(stage_minutes))).font(FontId::proportional(10.0)).color(p.muted));
            if kit::quiet(ui, Some(icons::ARROW_RIGHT), "Sessões", p).clicked() {
                *nav = Nav::Sessions;
            }
        } else {
            ui.label(RichText::new("sem tempo nesta etapa").font(FontId::proportional(10.0)).color(p.faint));
        }
        if kit::quiet(ui, Some(icons::PLUS), "+30 min", p).clicked() {
            t.add_session_on(vault, &pr.id, today, 30, Some(stage), "");
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if kit::button(ui, Some(icons::ARROW_LEFT), "Voltar à obra", p).clicked() {
            *nav = Nav::Home;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if index + 1 < pr.milestones.len() {
                if kit::quiet(ui, Some(icons::ARROW_RIGHT), &format!("Próxima: {}", pr.milestones[index + 1].text), p).clicked() {
                    *nav = Nav::Stage(pr.milestones[index + 1].text.clone());
                }
            }
        });
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TaskRowAct {
    Toggle,
    Rename,
    Details,
    Up,
    Down,
    Remove,
}

#[allow(clippy::too_many_arguments)]
fn task_row(
    t: &mut Tracker,
    ui: &mut egui::Ui,
    vault: &Vault,
    p: Palette,
    task: &ProjectTask,
    index: usize,
    color: Color32,
    can_up: bool,
    can_down: bool,
) {
    let renaming = t.obra.as_ref().and_then(|o| match &o.task_rename {
        Some((i, text)) if *i == index => Some(text.clone()),
        _ => None,
    });
    let open = t.obra.as_ref().is_some_and(|o| o.task_open == Some(index));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::hover());
    if ui.rect_contains_pointer(rect) {
        ui.painter().rect_filled(rect, 6.0, p.bg_hover);
    }
    let mut act: Option<TaskRowAct> = None;
    let cy = rect.center().y;
    let c = egui::pos2(rect.left() + 12.0, cy);
    let cb = ui.interact(
        egui::Rect::from_center_size(c, egui::vec2(22.0, 22.0)),
        ui.id().with(("obra-task-check", index)),
        Sense::click(),
    );
    if task.done {
        ui.painter().circle_filled(c, 7.0, color);
        ui.painter().text(c, Align2::CENTER_CENTER, icons::CHECK, kit::icon_font(8.0), p.on_accent);
    } else {
        ui.painter().circle_stroke(c, 7.0, Stroke::new(1.2_f32, mix(p.border_strong, color, 0.25)));
    }
    if cb.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if cb.clicked() {
        act = Some(TaskRowAct::Toggle);
    }

    let right = rect.right() - 4.0;
    let down_rect = egui::Rect::from_center_size(egui::pos2(right - 10.0, cy), egui::vec2(22.0, 22.0));
    let up_rect = egui::Rect::from_center_size(egui::pos2(right - 32.0, cy), egui::vec2(22.0, 22.0));
    let details_rect = egui::Rect::from_center_size(egui::pos2(right - 58.0, cy), egui::vec2(24.0, 24.0));
    let mut text_right = right - 74.0;
    if let Some(d) = task.due {
        ui.painter().text(egui::pos2(text_right, cy), Align2::RIGHT_CENTER, d.format("%d/%m").to_string(), FontId::proportional(9.0), p.faint);
        text_right -= 34.0;
    }
    if task.priority != Priority::None {
        let pc = match task.priority {
            Priority::High => p.error,
            Priority::Medium => Color32::from_rgb(176, 138, 90),
            Priority::Low => p.muted,
            Priority::None => p.faint,
        };
        ui.painter().circle_filled(egui::pos2(text_right - 4.0, cy), 3.0, pc);
        text_right -= 14.0;
    }
    let text_x = rect.left() + 24.0;
    let text_w = (text_right - text_x).max(40.0);

    if let Some(mut draft) = renaming {
        let edit_rect = egui::Rect::from_min_max(egui::pos2(text_x, rect.top() + 2.0), egui::pos2(text_x + text_w, rect.bottom() - 2.0));
        let edit = ui.put(
            edit_rect,
            egui::TextEdit::singleline(&mut draft)
                .desired_width(text_w)
                .margin(egui::Margin::symmetric(5, 2))
                .font(FontId::proportional(11.0)),
        );
        let focus_now = t.obra.as_ref().is_some_and(|o| o.task_rename_focus);
        if focus_now {
            edit.request_focus();
            if let Some(o) = &mut t.obra {
                o.task_rename_focus = false;
            }
        }
        if edit.changed() {
            if let Some(o) = &mut t.obra {
                if let Some((i, d)) = &mut o.task_rename {
                    if *i == index {
                        *d = draft.clone();
                    }
                }
            }
        }
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let lost = edit.lost_focus();
        if esc {
            if let Some(o) = &mut t.obra {
                o.task_rename = None;
                o.task_rename_focus = false;
            }
        } else if (lost || enter) && !draft.trim().is_empty() {
            t.obra_rename_task(vault, index, &draft);
        }
    } else {
        let text_rect = egui::Rect::from_min_size(egui::pos2(text_x, rect.top()), egui::vec2(text_w, rect.height()));
        let text_resp = ui.interact(text_rect, ui.id().with(("obra-task-text", index)), Sense::click());
        let mut job = egui::text::LayoutJob::single_section(
            task.text.clone(),
            egui::TextFormat {
                font_id: FontId::proportional(11.0),
                color: if task.done { p.faint } else { p.text },
                ..Default::default()
            },
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
        let g = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter().galley(egui::pos2(text_x, cy - g.size().y / 2.0), g, if task.done { p.faint } else { p.text });
        if text_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if text_resp.clicked() {
            act = Some(TaskRowAct::Toggle);
        }
        text_resp.context_menu(|ui| {
            if kit::menu_item(ui, icons::NOTEBOOK_PEN, if open { "Recolher detalhes" } else { "Escrever detalhes" }, p) {
                act = Some(TaskRowAct::Details);
                ui.close();
            }
            if kit::menu_item(ui, icons::PEN_LINE, "Renomear tarefa", p) {
                act = Some(TaskRowAct::Rename);
                ui.close();
            }
            if can_up && kit::menu_item(ui, icons::ARROW_UP, "Mover para cima", p) {
                act = Some(TaskRowAct::Up);
                ui.close();
            }
            if can_down && kit::menu_item(ui, icons::ARROW_DOWN, "Mover para baixo", p) {
                act = Some(TaskRowAct::Down);
                ui.close();
            }
            ui.separator();
            if kit::menu_item(ui, icons::TRASH_2, "Remover tarefa", p) {
                act = Some(TaskRowAct::Remove);
                ui.close();
            }
        });
    }

    if can_up {
        if ui
            .put(up_rect, egui::Button::new(RichText::new(icons::ARROW_UP).font(kit::icon_font(11.5)).color(p.muted)).frame(false))
            .on_hover_text("Mover para cima")
            .clicked()
        {
            act = Some(TaskRowAct::Up);
        }
    }
    if can_down {
        if ui
            .put(down_rect, egui::Button::new(RichText::new(icons::ARROW_DOWN).font(kit::icon_font(11.5)).color(p.muted)).frame(false))
            .on_hover_text("Mover para baixo")
            .clicked()
        {
            act = Some(TaskRowAct::Down);
        }
    }
    let detail_glyph = if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT };
    let detail_color = if open { p.accent_strong } else if !task.details.is_empty() { p.muted } else { p.faint };
    let detail_tip = if open { "Recolher detalhes" } else if task.details.is_empty() { "Escrever detalhes" } else { "Ver detalhes" };
    if ui
        .put(details_rect, egui::Button::new(RichText::new(detail_glyph).font(kit::icon_font(12.0)).color(detail_color)).frame(false))
        .on_hover_text(detail_tip)
        .clicked()
    {
        act = Some(TaskRowAct::Details);
    }

    if open {
        let want_focus = t.obra.as_ref().is_some_and(|o| o.task_detail_focus);
        let mut detail = t.obra.as_ref().map(|o| o.task_detail.clone()).unwrap_or_default();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 4.0).max(120.0));
                egui::Frame::new()
                    .fill(p.bg_secondary)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(9, 7))
                    .show(ui, |ui| {
                        let rows = detail.lines().count().clamp(3, 10);
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut detail)
                                .hint_text(RichText::new("Escreva sobre esta tarefa… (markdown)").color(p.faint))
                                .desired_rows(rows)
                                .desired_width(f32::INFINITY)
                                .frame(egui::Frame::NONE)
                                .margin(egui::Margin::symmetric(2, 1)),
                        );
                        if want_focus {
                            resp.request_focus();
                        }
                        changed = resp.changed();
                    });
            });
        });
        if want_focus {
            if let Some(o) = &mut t.obra {
                o.task_detail_focus = false;
            }
        }
        if changed {
            if let Some(o) = &mut t.obra {
                o.task_detail = detail.clone();
            }
            t.obra_task_details_changed(index, &detail);
        }
        ui.add_space(2.0);
    }

    match act {
        Some(TaskRowAct::Toggle) => t.obra_toggle_task(vault, index),
        Some(TaskRowAct::Rename) => t.obra_start_task_rename(vault, index),
        Some(TaskRowAct::Details) => t.obra_toggle_task_details(vault, index),
        Some(TaskRowAct::Up) => {
            let _ = t.obra_move_task(vault, index, -1);
        }
        Some(TaskRowAct::Down) => {
            let _ = t.obra_move_task(vault, index, 1);
        }
        Some(TaskRowAct::Remove) => t.obra_remove_task(vault, index),
        None => {}
    }
}

// ── brief ───────────────────────────────────────────────────────────────────

fn brief_page(t: &mut Tracker, ui: &mut egui::Ui, p: Palette, pr: &Project) {
    let color = widgets::color(&pr.color, p.accent);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 17.0, widgets::tone(color, p, 0.16));
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::FILE_TEXT, kit::icon_font(15.0), color);
        ui.vertical(|ui| {
            ui.label(RichText::new("Brief").font(kit::bold(22.0)).color(p.text));
            ui.label(RichText::new("O que é, para quem, por que agora — e como você saberá que ficou pronto.").font(FontId::proportional(10.5)).color(p.faint));
        });
    });
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        for prompt in ["Problema", "Público", "Pronto quando", "Fora do escopo"] {
            if widgets::chip(ui, prompt, false, p).clicked() {
                if let Some(o) = &mut t.obra {
                    if !o.brief_body.trim().is_empty() && !o.brief_body.ends_with('\n') {
                        o.brief_body.push('\n');
                    }
                    o.brief_body.push_str(&format!("\n### {prompt}\n\n"));
                }
                t.obra_brief_changed();
            }
        }
    });
    ui.add_space(8.0);
    let w = ui.available_width();
    ui.vertical(|ui| {
        ui.set_width(w);
            if t.obra.as_ref().is_some_and(|o| o.brief_body.trim().is_empty()) {
                ui.label(RichText::new("Comece pelo problema. Uma frase basta para começar.").font(FontId::proportional(11.0)).color(p.faint));
                ui.add_space(3.0);
            }
            let id = egui::Id::unique(("obra-brief-editor", pr.id.clone()));
            let mut body = t.obra.as_mut().map(|o| std::mem::take(&mut o.brief_body)).unwrap_or_default();
            let mut cache = t.obra.as_mut().map(|o| std::mem::take(&mut o.editor)).unwrap_or_default();
            let styles = crate::editor::Styles::live(15.0, p);
            let resp = ui.add(crate::editor::editor_widget(&mut body, id, &mut cache, &styles, 12));
            let changed = resp.changed();
            if let Some(o) = &mut t.obra {
                o.brief_body = body;
                o.editor = cache;
            }
            if changed {
                t.obra_brief_changed();
            }
        });
    ui.add_space(4.0);
}

// ── tasks ───────────────────────────────────────────────────────────────────

fn tasks_page(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, pr: &Project) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Tarefas").font(kit::bold(22.0)).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let open = pr.tasks.iter().filter(|t| !t.done).count();
            ui.label(RichText::new(format!("{} abertas · {} no total", open, pr.tasks.len())).font(FontId::proportional(9.5)).color(p.faint));
        });
    });
    ui.label(RichText::new("O que precisa ser feito, etapa por etapa. Marque aqui; a nota guarda a linha.").font(FontId::proportional(10.5)).color(p.faint));
    ui.add_space(8.0);
    let mut text = t.obra.as_ref().map(|o| o.task_text.clone()).unwrap_or_default();
    let mut stage = t.obra.as_ref().and_then(|o| o.task_stage.clone());
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let w = ui.available_width();
            let field_w = (w - 170.0 - 104.0 - 16.0).max(140.0);
            let add = ui.add(egui::TextEdit::singleline(&mut text).hint_text("Nova tarefa…").desired_width(field_w).margin(egui::Margin::symmetric(9, 5)));
            let selected = stage.clone().unwrap_or_else(|| "Sem etapa".into());
            egui::ComboBox::from_id_salt("obra-task-stage").selected_text(selected).width(170.0).show_ui(ui, |ui| {
                if ui.selectable_label(stage.is_none(), "Sem etapa").clicked() {
                    stage = None;
                }
                for m in &pr.milestones {
                    if ui.selectable_label(stage.as_deref() == Some(m.text.as_str()), &m.text).clicked() {
                        stage = Some(m.text.clone());
                    }
                }
            });
            let enter = add.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (kit::primary(ui, "Adicionar", p).clicked() || enter) && !text.trim().is_empty() {
                t.obra_add_task(vault, stage.as_deref(), &text);
                text.clear();
            }
        });
    });
    if let Some(o) = &mut t.obra {
        o.task_text = text;
        o.task_stage = stage;
    }
    ui.add_space(10.0);
    if pr.tasks.is_empty() {
        empty_state(ui, p, icons::LIST_CHECKS, "Nenhuma tarefa ainda.", "Uma obra grande é uma pilha de coisas pequenas.");
    }
    let mut shown = std::collections::HashSet::new();
    for m in &pr.milestones {
        let tasks: Vec<(usize, &ProjectTask)> = pr.tasks.iter().enumerate().filter(|(_, t)| t.stage.as_deref().is_some_and(|s| model::normalize(s) == model::normalize(&m.text))).collect();
        if tasks.is_empty() {
            continue;
        }
        for (i, _) in &tasks {
            shown.insert(*i);
        }
        let done = tasks.iter().filter(|(_, t)| t.done).count();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 2.5, if m.done { p.accent_strong } else { widgets::color(&pr.color, p.accent) });
            ui.label(RichText::new(&m.text).font(kit::medium(10.5)).color(if m.done { p.faint } else { p.text }));
            ui.label(RichText::new(format!("{done}/{}", tasks.len())).font(FontId::proportional(9.0)).color(p.faint));
        });
        ui.add_space(2.0);
        let color = widgets::color(&pr.color, p.accent);
        let count = tasks.len();
        for (pos, (index, task)) in tasks.into_iter().enumerate() {
            task_row(t, ui, vault, p, task, index, color, pos > 0, pos + 1 < count);
        }
        ui.add_space(8.0);
    }
    let loose: Vec<(usize, &ProjectTask)> = pr.tasks.iter().enumerate().filter(|(i, t)| !shown.contains(i) && t.stage.is_none()).collect();
    if !loose.is_empty() {
        ui.label(RichText::new("Sem etapa").font(kit::medium(10.5)).color(p.faint));
        ui.add_space(2.0);
        let color = widgets::color(&pr.color, p.accent);
        let count = loose.len();
        for (pos, (index, task)) in loose.into_iter().enumerate() {
            task_row(t, ui, vault, p, task, index, color, pos > 0, pos + 1 < count);
        }
    }
}

// ── materials ───────────────────────────────────────────────────────────────

fn materials_page(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, pr: &Project, out: &mut Vec<Out>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Materiais").font(kit::bold(22.0)).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::primary_icon(ui, icons::PLUS, "Adicionar material", p).clicked() {
                t.obra_open_link(None);
            }
        });
    });
    ui.label(RichText::new("Referências, notas, storyboards, quadros, imagens e links — a matéria-prima da obra.").font(FontId::proportional(10.5)).color(p.faint));
    ui.add_space(10.0);
    if pr.materials.is_empty() {
        empty_state(ui, p, icons::LINK_2, "Nada pendurado ainda.", "Busque um arquivo do cofre ou cole um link.");
    }
    for (index, m) in pr.materials.iter().enumerate() {
        material_row(t, ui, vault, p, pr, m, index, out);
    }
}

fn material_row(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, pr: &Project, m: &Material, index: usize, out: &mut Vec<Out>) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::hover());
    if ui.rect_contains_pointer(rect) {
        ui.painter().rect_filled(rect, 8.0, p.bg_hover);
    }
    let icon = material_icon(m);
    ui.painter().text(egui::pos2(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, icon, kit::icon_font(13.0), p.muted);
    ui.painter().text(egui::pos2(rect.left() + 32.0, rect.center().y - 5.0), Align2::LEFT_CENTER, &m.label, FontId::proportional(11.0), p.text);
    let sub = if m.external && m.label == m.target { "link externo".to_string() } else if m.target.is_empty() { "sem link".to_string() } else { m.target.clone() };
    ui.painter().text(egui::pos2(rect.left() + 32.0, rect.center().y + 7.0), Align2::LEFT_CENTER, sub, FontId::proportional(8.5), p.faint);
    if let Some(stage) = &m.stage {
        let g = ui.painter().layout_no_wrap(stage.clone(), FontId::proportional(8.5), p.muted);
        let r = egui::Rect::from_min_size(egui::pos2(rect.right() - g.size().x - 14.0, rect.center().y - 6.0), egui::vec2(g.size().x + 8.0, 14.0));
        ui.painter().rect_filled(r, 7.0, p.bg_active);
        ui.painter().galley(r.center() - g.size() / 2.0, g, p.muted);
    }
    if resp.clicked() {
        if m.external {
            out.push(Out::OpenUrl(m.target.clone()));
        } else if let Some(path) = vault.resolve(&m.target, &pr.path) {
            out.push(Out::Open(path));
        } else {
            out.push(Out::Open(m.target.clone()));
        }
    }
    resp.context_menu(|ui| {
        if kit::menu_item(ui, icons::EXTERNAL_LINK, "Abrir", p) {
            if m.external {
                out.push(Out::OpenUrl(m.target.clone()));
            } else if let Some(path) = vault.resolve(&m.target, &pr.path) {
                out.push(Out::Open(path));
            }
            ui.close();
        }
        if kit::menu_item(ui, icons::TRASH_2, "Remover material", p) {
            t.obra_remove_material(vault, index);
            ui.close();
        }
    });
}

fn material_icon(m: &Material) -> &'static str {
    if m.external {
        return icons::EXTERNAL_LINK;
    }
    let lower = m.target.to_lowercase();
    if lower.ends_with(".storyboard") {
        icons::FILM
    } else if lower.ends_with(".excalidraw") || lower.ends_with(".excalidraw.md") {
        icons::KANBAN
    } else if [".png", ".jpg", ".jpeg", ".webp", ".gif", ".avif"].iter().any(|e| lower.ends_with(e)) {
        icons::IMAGE
    } else if [".mp4", ".mov", ".webm", ".m4v"].iter().any(|e| lower.ends_with(e)) {
        icons::FILM
    } else if lower.ends_with(".pdf") {
        icons::FILE_TEXT
    } else {
        icons::FILE_TEXT
    }
}

// ── decisions ───────────────────────────────────────────────────────────────

fn decisions_page(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, pr: &Project) {
    ui.label(RichText::new("Decisões").font(kit::bold(22.0)).color(p.text));
    ui.label(RichText::new("O que foi decidido, quando e por quê. A memória que evita decidir duas vezes.").font(FontId::proportional(10.5)).color(p.faint));
    ui.add_space(8.0);
    let mut date = t.obra.as_ref().map(|o| o.decision_date.clone()).unwrap_or_default();
    let mut text = t.obra.as_ref().map(|o| o.decision_text.clone()).unwrap_or_default();
    let mut why = t.obra.as_ref().map(|o| o.decision_why.clone()).unwrap_or_default();
    let mut added = false;
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let w = ui.available_width();
            let why_w = (w - 104.0 - 250.0 - 100.0 - 24.0).max(120.0);
            ui.add(egui::TextEdit::singleline(&mut date).hint_text("AAAA-MM-DD").desired_width(104.0).margin(egui::Margin::symmetric(8, 5)));
            ui.add(egui::TextEdit::singleline(&mut text).hint_text("O que foi decidido?").desired_width(250.0).margin(egui::Margin::symmetric(8, 5)));
            ui.add(egui::TextEdit::singleline(&mut why).hint_text("Por quê?").desired_width(why_w).margin(egui::Margin::symmetric(8, 5)));
            if kit::primary(ui, "Registrar", p).clicked() && !text.trim().is_empty() {
                t.obra_add_decision(vault, &date, &text, &why);
                added = true;
            }
        });
    });
    if added {
        text.clear();
        why.clear();
    }
    if let Some(o) = &mut t.obra {
        o.decision_date = date;
        o.decision_text = text;
        o.decision_why = why;
    }
    ui.add_space(8.0);
    if pr.decisions.is_empty() {
        empty_state(ui, p, icons::MESSAGE_SQUARE_QUOTE, "Nenhuma decisão registrada.", "Quando escolher entre dois caminhos, escreva o porquê aqui.");
    }
    for (index, d) in pr.decisions.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 48.0), Sense::hover());
        if ui.rect_contains_pointer(rect) {
            ui.painter().rect_filled(rect, 8.0, p.bg_hover);
        }
        let date = d.date.map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_else(|| "—".into());
        ui.painter().text(egui::pos2(rect.left() + 4.0, rect.center().y), Align2::LEFT_CENTER, date, FontId::proportional(9.0), p.faint);
        ui.painter().text(egui::pos2(rect.left() + 84.0, rect.center().y - 7.0), Align2::LEFT_CENTER, &d.text, FontId::proportional(11.0), p.text);
        if !d.why.is_empty() {
            ui.painter().text(egui::pos2(rect.left() + 84.0, rect.center().y + 7.0), Align2::LEFT_CENTER, &d.why, FontId::proportional(9.0), p.faint);
        }
        resp.context_menu(|ui| {
            if kit::menu_item(ui, icons::TRASH_2, "Remover decisão", p) {
                t.obra_remove_decision(vault, index);
                ui.close();
            }
        });
    }
}

// ── questions ───────────────────────────────────────────────────────────────

fn questions_page(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, pr: &Project) {
    ui.label(RichText::new("Questões abertas").font(kit::bold(22.0)).color(p.text));
    ui.label(RichText::new("O que ainda não está respondido. Uma pergunta escrita é metade de uma decisão.").font(FontId::proportional(10.5)).color(p.faint));
    ui.add_space(8.0);
    let mut text = t.obra.as_ref().map(|o| o.question_text.clone()).unwrap_or_default();
    ui.horizontal(|ui| {
        let field_w = (ui.available_width() - 104.0).max(140.0);
        let add = ui.add(egui::TextEdit::singleline(&mut text).hint_text("O que ainda precisa de resposta?").desired_width(field_w).margin(egui::Margin::symmetric(9, 6)));
        let clicked = kit::primary(ui, "Adicionar", p).clicked();
        let enter = add.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (clicked || enter) && !text.trim().is_empty() {
            t.obra_add_question(vault, &text);
            text.clear();
            add.request_focus();
        }
    });
    if let Some(o) = &mut t.obra {
        o.question_text = text.clone();
    }
    ui.add_space(6.0);
    if pr.questions.is_empty() {
        empty_state(ui, p, icons::CIRCLE_HELP, "Nenhuma pergunta em aberto.", "Melhor uma pergunta honesta do que uma certeza falsa.");
    }
    for (index, q) in pr.questions.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), Sense::hover());
        if ui.rect_contains_pointer(rect) {
            ui.painter().rect_filled(rect, 6.0, p.bg_hover);
        }
        ui.painter().text(egui::pos2(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, icons::CIRCLE_HELP, kit::icon_font(11.0), p.faint);
        ui.painter().text(egui::pos2(rect.left() + 26.0, rect.center().y), Align2::LEFT_CENTER, q, FontId::proportional(11.0), p.text);
        resp.context_menu(|ui| {
            if kit::menu_item(ui, icons::TRASH_2, "Remover pergunta", p) {
                t.obra_remove_question(vault, index);
                ui.close();
            }
        });
    }
}

// ── sessions ────────────────────────────────────────────────────────────────

fn sessions_page(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, pr: &Project) {
    let color = widgets::color(&pr.color, p.accent);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Sessões").font(kit::bold(22.0)).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::primary_icon(ui, icons::PLUS, "Registrar sessão", p).clicked() {
                t.session_editor = Some(super::editor::SessionEditor::new(pr, today));
            }
        });
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(super::projetos::minutes_label(pr.minutes_total())).font(kit::bold(20.0)).color(p.text));
        ui.label(RichText::new("no total").font(FontId::proportional(10.0)).color(p.faint));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{} sessões", pr.sessions.len())).font(FontId::proportional(9.5)).color(p.faint));
        });
    });
    ui.add_space(5.0);
    let values = pr.activity(today, 12);
    super::projetos::mini_pulse(ui, &values, ui.available_width(), 32.0, color, p);
    ui.add_space(10.0);
    if pr.sessions.is_empty() {
        empty_state(ui, p, icons::TIMER, "Nenhuma sessão registrada.", "O tempo é sinal, não cobrança: registre quando trabalhar.");
    }
    for (index, s) in pr.sessions.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), Sense::hover());
        if ui.rect_contains_pointer(rect) {
            ui.painter().rect_filled(rect, 6.0, p.bg_hover);
        }
        ui.painter().text(egui::pos2(rect.left() + 4.0, rect.center().y), Align2::LEFT_CENTER, s.date.format("%d/%m").to_string(), FontId::proportional(9.5), p.faint);
        ui.painter().text(egui::pos2(rect.left() + 42.0, rect.center().y), Align2::LEFT_CENTER, format!("{} min", s.minutes), kit::medium(9.5), p.muted);
        let mut x = rect.left() + 92.0;
        if let Some(stage) = &s.stage {
            let g = ui.painter().layout_no_wrap(stage.clone(), FontId::proportional(8.5), p.muted);
            let r = egui::Rect::from_min_size(egui::pos2(x, rect.center().y - 6.0), egui::vec2(g.size().x + 8.0, 14.0));
            ui.painter().rect_filled(r, 7.0, p.bg_active);
            ui.painter().galley(r.center() - g.size() / 2.0, g, p.muted);
            x += r.width() + 8.0;
        }
        let note = if s.note.is_empty() { "—".to_string() } else { s.note.clone() };
        ui.painter().with_clip_rect(rect.shrink(2.0)).text(egui::pos2(x, rect.center().y), Align2::LEFT_CENTER, note, FontId::proportional(9.5), p.faint);
        resp.context_menu(|ui| {
            if kit::menu_item(ui, icons::TRASH_2, "Remover sessão", p) {
                t.remove_session(vault, &pr.id, index);
                ui.close();
            }
        });
    }
}

// ── link picker ─────────────────────────────────────────────────────────────

fn link_picker(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, pr: &Project) {
    let Some(o) = &t.obra else { return };
    if !o.link_open {
        return;
    }
    let mut query = o.link_query.clone();
    let mut close = false;
    let stage = o.link_stage.clone();
    kit::scrim(ui.ctx(), p);
    egui::Window::new(RichText::new("Adicionar material").font(kit::bold(15.0)))
        .id(egui::Id::unique("obra-link-picker"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(520.0)
        .frame(egui::Frame::window(&ui.ctx().global_style()).fill(p.bg).stroke(Stroke::new(1.0_f32, p.border_strong)).corner_radius(12).inner_margin(egui::Margin::symmetric(18, 14)))
        .show(ui.ctx(), |ui| {
            ui.set_width(480.0);
            ui.label(RichText::new("Busque um arquivo do cofre ou cole um link.").font(FontId::proportional(10.5)).color(p.faint));
            ui.add_space(5.0);
            let resp = ui.add(egui::TextEdit::singleline(&mut query).hint_text("Nome do arquivo, [[nota]] ou https://…").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 6)));
            if t.obra.as_ref().is_some_and(|o| o.link_first) {
                resp.request_focus();
                if let Some(o) = &mut t.obra {
                    o.link_first = false;
                }
            }
            ui.add_space(6.0);
            let q = model::normalize(query.trim().trim_start_matches("[[").trim_end_matches("]]").trim());
            let mut files: Vec<&ateliet_core::vault::Entry> = vault.files.iter().filter(|e| !e.folder && !e.path.starts_with('.')).collect();
            if q.is_empty() {
                files.sort_by_key(|e| std::cmp::Reverse(e.mtime));
            } else {
                files.retain(|e| model::normalize(&e.path).contains(&q));
                files.sort_by_key(|e| (model::normalize(&e.path).find(&q).unwrap_or(usize::MAX), e.path.len()));
            }
            let mut shown = 0;
            for e in files.into_iter().take(8) {
                let mut label = e.path.rsplit('/').next().unwrap_or(&e.path).to_string();
                if let Some(stem) = label.strip_suffix(".md") {
                    label = stem.to_string();
                }
                let parent = e.path.rsplit_once('/').map(|(a, _)| a.to_string()).unwrap_or_default();
                let m = Material { label, target: e.path.clone(), external: false, stage: stage.clone() };
                if material_pick_row(ui, p, material_icon(&m), &m.label, &parent) {
                    t.obra_add_material(vault, m);
                    close = true;
                    break;
                }
                shown += 1;
            }
            if shown == 0 && !q.is_empty() {
                ui.label(RichText::new("Nenhum arquivo encontrado.").font(FontId::proportional(10.0)).color(p.faint));
            }
            let url = query.trim();
            if url.starts_with("http://") || url.starts_with("https://") {
                ui.add_space(4.0);
                let m = Material { label: url.to_string(), target: url.to_string(), external: true, stage: stage.clone() };
                if material_pick_row(ui, p, icons::EXTERNAL_LINK, "Adicionar este link", url) {
                    t.obra_add_material(vault, m);
                    close = true;
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if kit::quiet(ui, None, "Cancelar", p).clicked() {
                    close = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(stage) = &stage {
                        ui.label(RichText::new(format!("em {}", stage)).font(FontId::proportional(9.0)).color(p.faint));
                    }
                });
            });
        });
    if let Some(o) = &mut t.obra {
        o.link_query = query;
        if close {
            o.link_open = false;
            o.link_query.clear();
        }
    }
    let _ = pr;
}

fn material_pick_row(ui: &mut egui::Ui, p: Palette, icon: &str, label: &str, sub: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), Sense::click());
    if ui.rect_contains_pointer(rect) {
        ui.painter().rect_filled(rect, 6.0, p.bg_hover);
    }
    ui.painter().text(egui::pos2(rect.left() + 6.0, rect.center().y), Align2::LEFT_CENTER, icon, kit::icon_font(12.0), p.muted);
    ui.painter().text(egui::pos2(rect.left() + 26.0, rect.center().y - 5.0), Align2::LEFT_CENTER, label, FontId::proportional(11.0), p.text);
    ui.painter().text(egui::pos2(rect.left() + 26.0, rect.center().y + 7.0), Align2::LEFT_CENTER, sub, FontId::proportional(8.5), p.faint);
    resp.clicked()
}

// ── focus ───────────────────────────────────────────────────────────────────

fn focus_dialog(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, pr: &Project) {
    let Some(o) = &t.obra else { return };
    if !o.focus_open {
        return;
    }
    let stage = o.focus_stage.clone();
    let mut intention = o.focus_intention.clone();
    let mut close = false;
    let mut start = false;
    let color = widgets::color(&pr.color, p.accent);
    kit::scrim(ui.ctx(), p);
    egui::Window::new(RichText::new("Focar").font(kit::bold(16.0)))
        .id(egui::Id::unique("obra-focus-dialog"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .frame(egui::Frame::window(&ui.ctx().global_style()).fill(p.bg).stroke(Stroke::new(1.0_f32, p.border_strong)).corner_radius(12).inner_margin(egui::Margin::symmetric(20, 16)))
        .show(ui.ctx(), |ui| {
            ui.set_width(420.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 17.0, widgets::tone(color, p, 0.18));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::FOCUS, kit::icon_font(15.0), color);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&pr.name).font(kit::medium(14.0)).color(p.text));
                    ui.label(RichText::new(stage.clone().unwrap_or_else(|| "a obra inteira".into())).font(FontId::proportional(10.5)).color(p.faint));
                });
            });
            ui.add_space(12.0);
            ui.label(RichText::new("O que você vai fazer nesta sessão?").font(kit::medium(UI_SMALL)).color(p.faint));
            ui.add_space(4.0);
            let resp = ui.add(egui::TextEdit::multiline(&mut intention).hint_text("Uma frase concreta: gravar a base, revisar o capítulo, fechar o layout…").desired_rows(2).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 7)));
            if intention.trim().is_empty() {
                resp.request_focus();
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if kit::primary(ui, "Começar", p).clicked() {
                    start = true;
                }
                if kit::button(ui, None, "Cancelar", p).clicked() {
                    close = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("O tempo entra como sessão ao parar.").font(FontId::proportional(9.0)).color(p.faint));
                });
            });
        });
    if let Some(o) = &mut t.obra {
        o.focus_intention = intention;
        if close {
            o.focus_open = false;
        }
    }
    if start {
        t.obra_start_focus(vault);
    }
}

// ── small shared pieces ─────────────────────────────────────────────────────

fn menu(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, pr: &Project, out: &mut Vec<Out>) {
    ui.menu_button(RichText::new(icons::ELLIPSIS).font(kit::icon_font(16.0)), |ui| {
        if kit::menu_item(ui, icons::PEN_LINE, "Editar projeto…", p) {
            t.edit_project(&pr.id);
            ui.close();
        }
        if kit::menu_item(ui, icons::FILE_TEXT, "Abrir nota", p) {
            out.push(Out::Open(pr.path.clone()));
            ui.close();
        }
        if kit::menu_item(ui, icons::TIMER, "Registrar sessão…", p) {
            t.session_editor = Some(super::editor::SessionEditor::new(pr, today_date()));
            ui.close();
        }
        if kit::menu_item(ui, icons::MESSAGE_SQUARE_TEXT, "Check-in…", p) {
            if let Some(o) = &mut t.obra {
                o.checkin_open = true;
            }
            ui.close();
        }
        ui.separator();
        if pr.stage == projects::Stage::Paused {
            if kit::menu_item(ui, icons::PLAY, "Retomar", p) {
                t.move_project(vault, &pr.id, projects::Stage::Building);
                ui.close();
            }
        } else if pr.stage.is_active() {
            if kit::menu_item(ui, icons::PAUSE, "Pausar", p) {
                t.move_project(vault, &pr.id, projects::Stage::Paused);
                ui.close();
            }
        }
        if pr.stage != projects::Stage::Done {
            if kit::menu_item(ui, icons::CHECK, "Concluir", p) {
                t.move_project(vault, &pr.id, projects::Stage::Done);
                ui.close();
            }
        }
        if kit::menu_item(ui, icons::ARCHIVE, if pr.archived { "Desarquivar" } else { "Arquivar" }, p) {
            t.archive_project(vault, &pr.id);
            t.close_obra(vault);
            ui.close();
        }
    });
}

fn section_head_inline(ui: &mut egui::Ui, title: &str, right: &str, p: Palette) {
    ui.label(RichText::new(title).font(kit::medium(UI_SMALL)).color(p.faint));
    ui.label(RichText::new(right).font(FontId::proportional(9.0)).color(p.faint));
}

fn empty_state(ui: &mut egui::Ui, p: Palette, icon: &str, title: &str, hint: &str) {
    ui.add_space(14.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(icon).font(kit::icon_font(20.0)).color(p.faint));
        ui.add_space(4.0);
        ui.label(RichText::new(title).font(kit::medium(12.0)).color(p.muted));
        ui.label(RichText::new(hint).font(FontId::proportional(10.0)).color(p.faint));
    });
    ui.add_space(14.0);
}

fn first_lines(text: &str, lines: usize, max: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(line);
        used += 1;
        if out.chars().count() >= max || used >= lines {
            break;
        }
    }
    if out.chars().count() > max {
        out = out.chars().take(max).collect::<String>() + "…";
    }
    out
}

fn state_color(state: CheckInState, p: Palette) -> Color32 {
    match state {
        CheckInState::OnTrack => Color32::from_rgb(124, 143, 106),
        CheckInState::Attention => Color32::from_rgb(176, 138, 90),
        CheckInState::Blocked => p.error,
    }
}



