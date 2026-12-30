//! Projects: the works a polymath keeps in the air at once.
//!
//! A project is one markdown note. The frontmatter holds what it is and where
//! it stands; `## Etapas` is the checklist that gives progress a shape, and
//! `## Sessões` is the log of the time actually spent on it. The note stays
//! readable (and editable) in Anima, and the tracker only rewrites its own
//! keys, its checklist and its table.

use chrono::{Datelike, Duration, NaiveDate};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::BTreeMap;

use super::model::{fmt_number, fm_bool, fm_date, fm_f32, fm_str, frontmatter_yaml, normalize, parse_date, set_first_heading, set_frontmatter, slug, yaml_string};
use super::tasks::Priority;

pub const PROJECT_KIND: &str = "projeto";
/// Where new projects go when the tracker creates them. Existing notes can
/// live anywhere: the kind is in the frontmatter, not the folder.
pub const PROJECT_FOLDER: &str = "Rotina/Projetos";

/// The stage a project is in. The first five are the working board; paused
/// and done are kept out of the way until the user asks for them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stage {
    #[default]
    Idea,
    Exploring,
    Building,
    Polishing,
    Shipping,
    Paused,
    Done,
}

impl Stage {
    pub const BOARD: [Stage; 5] = [Stage::Idea, Stage::Exploring, Stage::Building, Stage::Polishing, Stage::Shipping];

    pub fn parse(text: &str) -> Stage {
        match normalize(text).replace(['_', ' '], "-").as_str() {
            "ideia" | "idea" | "semente" | "seed" | "backlog" => Stage::Idea,
            "explorando" | "explorar" | "exploring" | "pesquisa" | "research" | "prototipo" | "protótipo" => Stage::Exploring,
            "construindo" | "em-obra" | "obra" | "building" | "producao" | "produção" | "production" | "fazendo" => Stage::Building,
            "polindo" | "polimento" | "polishing" | "revisao" | "revisão" | "review" | "quase-la" | "quase-lá" => Stage::Polishing,
            "publicando" | "lancando" | "lançando" | "shipping" | "release" | "lancamento" | "lançamento" | "entregando" => Stage::Shipping,
            "pausado" | "pausa" | "paused" | "parado" | "espera" | "on-hold" => Stage::Paused,
            "concluido" | "concluído" | "done" | "finished" | "finalizado" | "arquivado" | "arquivada" => Stage::Done,
            _ => Stage::Idea,
        }
    }

    pub fn field(self) -> &'static str {
        match self {
            Stage::Idea => "ideia",
            Stage::Exploring => "explorando",
            Stage::Building => "construindo",
            Stage::Polishing => "polindo",
            Stage::Shipping => "publicando",
            Stage::Paused => "pausado",
            Stage::Done => "concluido",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Stage::Idea => "Ideia",
            Stage::Exploring => "Explorando",
            Stage::Building => "Em obra",
            Stage::Polishing => "Polindo",
            Stage::Shipping => "Lançando",
            Stage::Paused => "Pausado",
            Stage::Done => "Concluído",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Stage::Idea => "ainda uma semente",
            Stage::Exploring => "referências e protótipo",
            Stage::Building => "o corpo do trabalho",
            Stage::Polishing => "fechando as pontas",
            Stage::Shipping => "quase no mundo",
            Stage::Paused => "guardado com carinho",
            Stage::Done => "no mundo",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Stage::Idea | Stage::Exploring | Stage::Building | Stage::Polishing | Stage::Shipping)
    }

    pub fn order(self) -> u8 {
        match self {
            Stage::Idea => 0,
            Stage::Exploring => 1,
            Stage::Building => 2,
            Stage::Polishing => 3,
            Stage::Shipping => 4,
            Stage::Paused => 5,
            Stage::Done => 6,
        }
    }

    /// The next stage in the normal flow, if there is one.
    pub fn next(self) -> Option<Stage> {
        match self {
            Stage::Idea => Some(Stage::Exploring),
            Stage::Exploring => Some(Stage::Building),
            Stage::Building => Some(Stage::Polishing),
            Stage::Polishing => Some(Stage::Shipping),
            Stage::Shipping => Some(Stage::Done),
            _ => None,
        }
    }
}

/// One line of `## Etapas`: a checkpoint on the way to done. A stage may
/// carry a date (`📅 2027-01-15`) and a link to its own note, where the long
/// writing lives.
#[derive(Clone, Debug, PartialEq)]
pub struct Milestone {
    pub text: String,
    pub done: bool,
    pub date: Option<NaiveDate>,
    /// The stage note's target, as written in the checklist (`[[target|label]]`).
    pub note: Option<String>,
}

impl Milestone {
    pub fn new(text: impl Into<String>) -> Milestone {
        Milestone { text: text.into().trim().to_string(), done: false, date: None, note: None }
    }

    pub fn due(&self) -> Option<NaiveDate> {
        self.date
    }
}

/// One line of `## Tarefas`: a concrete action, optionally tied to a stage.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectTask {
    pub text: String,
    pub done: bool,
    pub stage: Option<String>,
    pub due: Option<NaiveDate>,
    pub priority: Priority,
    /// Free writing about the task. Stored as indented continuation lines
    /// under the checklist item, so the project note stays readable Markdown.
    pub details: String,
}

impl ProjectTask {
    pub fn new(text: impl Into<String>) -> ProjectTask {
        ProjectTask { text: text.into().trim().to_string(), done: false, stage: None, due: None, priority: Priority::None, details: String::new() }
    }

    pub fn is_open(&self) -> bool {
        !self.done
    }
}

/// A reference, note, storyboard or URL kept with the work.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub label: String,
    pub target: String,
    pub external: bool,
    pub stage: Option<String>,
}

impl Material {
    pub fn note(target: impl Into<String>, label: impl Into<String>) -> Material {
        Material { label: label.into(), target: target.into(), external: false, stage: None }
    }

    pub fn url(target: impl Into<String>, label: impl Into<String>) -> Material {
        Material { label: label.into(), target: target.into(), external: true, stage: None }
    }
}

/// One line of the decisions log: what was decided and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub date: Option<NaiveDate>,
    pub text: String,
    pub why: String,
}

/// The temperature of a check-in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckInState {
    #[default]
    OnTrack,
    Attention,
    Blocked,
}

impl CheckInState {
    pub fn parse(text: &str) -> CheckInState {
        match normalize(text).replace(['_', ' '], "-").as_str() {
            "atencao" | "atenção" | "attention" | "amarelo" | "yellow" | "cuidado" => CheckInState::Attention,
            "travado" | "blocked" | "vermelho" | "red" | "parado" => CheckInState::Blocked,
            _ => CheckInState::OnTrack,
        }
    }

    pub fn field(self) -> &'static str {
        match self {
            CheckInState::OnTrack => "em-dia",
            CheckInState::Attention => "atencao",
            CheckInState::Blocked => "travado",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CheckInState::OnTrack => "Em dia",
            CheckInState::Attention => "Atenção",
            CheckInState::Blocked => "Travado",
        }
    }
}

/// A dated note on how the work is going.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckIn {
    pub date: NaiveDate,
    pub state: CheckInState,
    pub note: String,
}

/// One line of `## Sessões`: minutes spent on a day.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub date: NaiveDate,
    pub minutes: u32,
    pub stage: Option<String>,
    pub note: String,
}

/// A project note, parsed.
#[derive(Clone, Debug)]
pub struct Project {
    pub path: String,
    pub id: String,
    pub name: String,
    pub area: String,
    pub stage: Stage,
    pub color: String,
    pub icon: String,
    pub priority: Priority,
    pub due: Option<NaiveDate>,
    pub created: NaiveDate,
    pub archived: bool,
    pub description: String,
    /// Used only when there are no milestones; 0–100.
    pub explicit_progress: Option<f32>,
    /// The long-form brief, under `## Brief`.
    pub brief: String,
    /// The notebook body, under `## Caderno`. Each stage can have a `###`
    /// section here until it grows into a note of its own.
    pub caderno: String,
    pub milestones: Vec<Milestone>,
    pub tasks: Vec<ProjectTask>,
    pub materials: Vec<Material>,
    pub decisions: Vec<Decision>,
    pub questions: Vec<String>,
    pub checkins: Vec<CheckIn>,
    pub sessions: Vec<Session>,
    pub source: String,
}

impl Project {
    /// Parse a note. `None` when it is not a project note.
    pub fn parse(path: impl Into<String>, text: &str) -> Option<Project> {
        let path = path.into();
        let yaml = frontmatter_yaml(text)?;
        let map: serde_yaml::Value = serde_yaml::from_str(yaml).ok()?;
        let map = map.as_mapping()?;
        let kind = normalize(&fm_str(map, &["tracker", "tipo", "kind"]).unwrap_or_default());
        if !matches!(kind.as_str(), "projeto" | "projetos" | "project") {
            return None;
        }
        let name = fm_str(map, &["nome", "name", "titulo", "title"]).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
            let base = path.rsplit('/').next().unwrap_or(&path);
            base.strip_suffix(".md").unwrap_or(base).to_string()
        });
        let id = fm_str(map, &["id", "identificador"]).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| slug(&name));
        let area = fm_str(map, &["frente", "area", "área", "categoria", "category"]).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Geral".into());
        let stage = fm_str(map, &["estagio", "estágio", "etapa", "stage", "status", "fase"]).map(|s| Stage::parse(&s)).unwrap_or_default();
        let color = fm_str(map, &["cor", "color"]).unwrap_or_else(|| area_color(&area));
        let icon = fm_str(map, &["icone", "ícone", "icon"]).unwrap_or_else(|| area_icon(&area).to_string());
        let priority = fm_str(map, &["prioridade", "priority"]).map(|s| Priority::parse(&s)).unwrap_or_default();
        let due = fm_date(map, &["prazo", "due", "deadline", "entrega"]);
        let created = fm_date(map, &["criado", "created", "inicio", "início"]).unwrap_or_else(|| crate::datefmt::today().date());
        let archived = fm_bool(map, &["arquivado", "archived"]).unwrap_or(false);
        let description = fm_str(map, &["descricao", "descrição", "description", "resumo"]).unwrap_or_default();
        let explicit_progress = fm_f32(map, &["progresso", "progress", "percentual"]).map(|v| v.clamp(0.0, 100.0));
        let brief = parse_brief(text);
        let caderno = parse_caderno(text);
        let milestones = parse_milestones(text);
        let tasks = parse_tasks(text);
        let materials = parse_materials(text);
        let decisions = parse_decisions(text);
        let questions = parse_questions(text);
        let checkins = parse_checkins(text);
        let sessions = parse_sessions(text);
        Some(Project {
            path,
            id,
            name,
            area,
            stage,
            color,
            icon,
            priority,
            due,
            created,
            archived,
            description,
            explicit_progress,
            brief,
            caderno,
            milestones,
            tasks,
            materials,
            decisions,
            questions,
            checkins,
            sessions,
            source: text.to_string(),
        })
    }

    /// A brand-new, empty project note.
    pub fn new(path: impl Into<String>, name: &str, area: &str, today: NaiveDate) -> Project {
        let name = name.trim().to_string();
        let area = if area.trim().is_empty() { "Geral".to_string() } else { area.trim().to_string() };
        let id = {
            let s = slug(&name);
            if s.is_empty() { "projeto".to_string() } else { s }
        };
        let mut p = Project {
            path: path.into(),
            id,
            name,
            color: area_color(&area),
            icon: area_icon(&area).to_string(),
            area,
            stage: Stage::Idea,
            priority: Priority::None,
            due: None,
            created: today,
            archived: false,
            description: String::new(),
            explicit_progress: None,
            brief: String::new(),
            caderno: String::new(),
            milestones: Vec::new(),
            tasks: Vec::new(),
            materials: Vec::new(),
            decisions: Vec::new(),
            questions: Vec::new(),
            checkins: Vec::new(),
            sessions: Vec::new(),
            source: String::new(),
        };
        p.source = p.render();
        p
    }

    /// A project with the milestones of one of the built-in templates.
    pub fn from_template(path: impl Into<String>, name: &str, template: &ProjectTemplate, today: NaiveDate) -> Project {
        let mut p = Project::new(path, name, template.area, today);
        p.icon = template.icon.to_string();
        p.color = template.color.to_string();
        p.milestones = template.steps.iter().map(|s| Milestone::new(*s)).collect();
        p.source = p.render();
        p
    }

    pub fn done_milestones(&self) -> usize {
        self.milestones.iter().filter(|m| m.done).count()
    }

    pub fn next_step(&self) -> Option<(usize, &Milestone)> {
        self.milestones.iter().enumerate().find(|(_, m)| !m.done)
    }

    /// The percentage complete: the checklist when there is one, otherwise
    /// the number the user typed.
    pub fn progress(&self) -> f32 {
        if self.milestones.is_empty() {
            self.explicit_progress.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0
        } else {
            self.done_milestones() as f32 / self.milestones.len() as f32
        }
    }

    pub fn progress_percent(&self) -> u32 {
        (self.progress() * 100.0).round() as u32
    }

    pub fn toggle_milestone(&mut self, index: usize) {
        if let Some(m) = self.milestones.get_mut(index) {
            m.done = !m.done;
        }
    }

    pub fn add_milestone(&mut self, text: &str) {
        let text = text.trim();
        if !text.is_empty() {
            self.milestones.push(Milestone::new(text));
        }
    }

    pub fn remove_milestone(&mut self, index: usize) {
        if index < self.milestones.len() {
            self.milestones.remove(index);
        }
    }

    pub fn stage_index(&self, text: &str) -> Option<usize> {
        let key = normalize(text);
        self.milestones.iter().position(|m| normalize(&m.text) == key)
    }

    /// The open tasks of one stage, in the order they were written.
    pub fn tasks_for_stage(&self, stage: &str) -> Vec<&ProjectTask> {
        let key = normalize(stage);
        self.tasks.iter().filter(|t| t.stage.as_deref().is_some_and(|s| normalize(s) == key)).collect()
    }

    /// The first open task of a stage, else the stage itself.
    pub fn next_action(&self) -> Option<(usize, &Milestone, Option<&ProjectTask>)> {
        let (index, milestone) = self.next_step()?;
        let task = self.tasks_for_stage(&milestone.text).into_iter().find(|t| t.is_open());
        Some((index, milestone, task))
    }

    pub fn add_task(&mut self, text: &str, stage: Option<&str>) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let mut task = ProjectTask::new(text);
        task.stage = stage.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        self.tasks.push(task);
    }

    pub fn toggle_task(&mut self, index: usize) {
        if let Some(t) = self.tasks.get_mut(index) {
            t.done = !t.done;
        }
    }

    /// Rename a task keeping its stage, date, priority and details.
    pub fn set_task_text(&mut self, index: usize, text: &str) {
        let text = text.trim().replace('\n', " ");
        if text.is_empty() {
            return;
        }
        if let Some(t) = self.tasks.get_mut(index) {
            t.text = text;
        }
    }

    /// Write the task's own notes. Surrounding lines in the kind of normalized
    /// LF text the editor produces are kept; trailing blank lines are trimmed.
    pub fn set_task_details(&mut self, index: usize, details: &str) {
        if let Some(t) = self.tasks.get_mut(index) {
            t.details = details.replace("\r\n", "\n").replace('\r', "\n").trim_end().to_string();
        }
    }

    fn same_task_stage(a: Option<&str>, b: Option<&str>) -> bool {
        match (a, b) {
            (Some(x), Some(y)) => normalize(x) == normalize(y),
            (None, None) => true,
            _ => false,
        }
    }

    /// The previous/next task in the same visible group (same stage, or both
    /// without a stage), skipping tasks of other stages in the checklist.
    pub fn task_neighbor(&self, index: usize, delta: isize) -> Option<usize> {
        if delta == 0 {
            return None;
        }
        let current = self.tasks.get(index)?;
        let step = if delta < 0 { -1 } else { 1 };
        let mut i = index as isize + step;
        while i >= 0 && (i as usize) < self.tasks.len() {
            let j = i as usize;
            if Self::same_task_stage(current.stage.as_deref(), self.tasks[j].stage.as_deref()) {
                return Some(j);
            }
            i += step;
        }
        None
    }

    pub fn can_move_task(&self, index: usize, delta: isize) -> bool {
        self.task_neighbor(index, delta).is_some()
    }

    /// Swap a task with its neighbor in the same group; returns its new index.
    pub fn move_task(&mut self, index: usize, delta: isize) -> Option<usize> {
        let other = self.task_neighbor(index, delta)?;
        self.tasks.swap(index, other);
        Some(other)
    }

    pub fn remove_task(&mut self, index: usize) {
        if index < self.tasks.len() {
            self.tasks.remove(index);
        }
    }

    pub fn add_material(&mut self, mut material: Material) {
        material.label = material.label.trim().to_string();
        material.target = material.target.trim().to_string();
        if material.label.is_empty() && material.target.is_empty() {
            return;
        }
        if material.label.is_empty() {
            material.label = material.target.clone();
        }
        self.materials.push(material);
    }

    pub fn remove_material(&mut self, index: usize) {
        if index < self.materials.len() {
            self.materials.remove(index);
        }
    }

    pub fn add_decision(&mut self, date: Option<NaiveDate>, text: &str, why: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.decisions.push(Decision { date, text: text.to_string(), why: why.trim().to_string() });
    }

    pub fn remove_decision(&mut self, index: usize) {
        if index < self.decisions.len() {
            self.decisions.remove(index);
        }
    }

    pub fn add_question(&mut self, text: &str) {
        let text = text.trim();
        if !text.is_empty() {
            self.questions.push(text.to_string());
        }
    }

    pub fn remove_question(&mut self, index: usize) {
        if index < self.questions.len() {
            self.questions.remove(index);
        }
    }

    pub fn add_checkin(&mut self, date: NaiveDate, state: CheckInState, note: &str) {
        self.checkins.push(CheckIn { date, state, note: note.trim().to_string() });
        self.checkins.sort_by(|a, b| b.date.cmp(&a.date));
    }

    pub fn last_checkin(&self) -> Option<&CheckIn> {
        self.checkins.first()
    }

    /// The inline notebook text of a stage, when it has not grown into its
    /// own note yet.
    pub fn stage_body(&self, stage: &str) -> String {
        caderno_section(&self.caderno, stage).unwrap_or_default()
    }

    pub fn set_stage_body(&mut self, stage: &str, body: &str) {
        self.caderno = set_caderno_section(&self.caderno, stage, body);
    }

    /// Mark a milestone done and return the next one's text.
    pub fn complete_step(&mut self, index: usize) -> Option<String> {
        if let Some(m) = self.milestones.get_mut(index) {
            m.done = true;
        }
        self.next_step().map(|(_, m)| m.text.clone())
    }

    pub fn add_session(&mut self, date: NaiveDate, minutes: u32, note: &str) {
        self.add_session_on(date, minutes, None, note);
    }

    pub fn add_session_on(&mut self, date: NaiveDate, minutes: u32, stage: Option<&str>, note: &str) {
        if minutes == 0 {
            return;
        }
        self.sessions.push(Session {
            date,
            minutes,
            stage: stage.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
            note: note.trim().to_string(),
        });
        self.sessions.sort_by(|a, b| b.date.cmp(&a.date));
    }

    pub fn remove_session(&mut self, index: usize) {
        if index < self.sessions.len() {
            self.sessions.remove(index);
        }
    }

    /// The last day with a session.
    pub fn last_worked(&self) -> Option<NaiveDate> {
        self.sessions.iter().map(|s| s.date).max()
    }

    /// How many days since the last session (or since the project was
    /// created, when it has none). Never negative.
    pub fn quiet_days(&self, today: NaiveDate) -> i64 {
        let since = self.last_worked().unwrap_or(self.created);
        (today - since).num_days().max(0)
    }

    /// Two weeks without a session is a project asking to be picked up again.
    pub fn needs_attention(&self, today: NaiveDate) -> bool {
        self.stage.is_active() && !self.archived && self.quiet_days(today) >= 14
    }

    pub fn minutes_total(&self) -> u32 {
        self.sessions.iter().map(|s| s.minutes).sum()
    }

    /// Minutes in the `days` days ending today (inclusive).
    pub fn minutes_recent(&self, today: NaiveDate, days: i64) -> u32 {
        let start = today - Duration::days(days.max(1) - 1);
        self.sessions.iter().filter(|s| s.date >= start && s.date <= today).map(|s| s.minutes).sum()
    }

    /// One bucket per week (Monday), oldest first, for the last `weeks`
    /// weeks including the current one.
    pub fn activity(&self, today: NaiveDate, weeks: usize) -> Vec<u32> {
        let weeks = weeks.max(1);
        let last_monday = week_start(today);
        let mut out = vec![0; weeks];
        for s in &self.sessions {
            if s.date > today {
                continue;
            }
            let monday = week_start(s.date);
            let back = (last_monday - monday).num_days() / 7;
            if back >= 0 && (back as usize) < weeks {
                out[weeks - 1 - back as usize] += s.minutes;
            }
        }
        out
    }

    /// Replace a stage without touching the rest.
    pub fn set_stage(&mut self, stage: Stage) {
        self.stage = stage;
    }

    /// The note with the current fields, checklist and session table.
    pub fn render(&self) -> String {
        let mut text = if self.source.trim().is_empty() { format!("---\ntracker: {}\n---\n\n# {}\n", yaml_string(PROJECT_KIND), self.name) } else { self.source.clone() };
        let quoted = |s: &str| yaml_string(s);
        let priority = match self.priority {
            Priority::High => "alta",
            Priority::Medium => "media",
            Priority::Low => "baixa",
            Priority::None => "nenhuma",
        };
        let pairs = vec![
            ("tracker", yaml_string(PROJECT_KIND)),
            ("id", quoted(&self.id)),
            ("nome", quoted(&self.name)),
            ("frente", quoted(&self.area)),
            ("estagio", yaml_string(self.stage.field())),
            ("cor", quoted(&self.color)),
            ("icone", quoted(&self.icon)),
            ("prioridade", yaml_string(priority)),
            ("prazo", self.due.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()),
            ("progresso", self.explicit_progress.map(fmt_number).unwrap_or_default()),
            ("criado", self.created.format("%Y-%m-%d").to_string()),
            ("arquivado", if self.archived { "true".into() } else { "false".into() }),
            ("descricao", quoted(&self.description)),
        ];
        text = set_frontmatter(&text, &pairs);
        text = set_first_heading(&text, &self.name);
        text = if self.brief.trim().is_empty() {
            remove_section(&text, &BRIEF_HEADING)
        } else {
            replace_section_body(&text, &BRIEF_HEADING, "## Brief", &self.brief)
        };
        text = if self.caderno.trim().is_empty() {
            remove_section(&text, &CADERNO_HEADING)
        } else {
            replace_section_body(&text, &CADERNO_HEADING, "## Caderno", &self.caderno)
        };
        text = rewrite_section(&text, &MILESTONE_HEADING, "## Etapas", &milestone_block(&self.milestones), true);
        text = if self.tasks.is_empty() && !has_section(&text, &TASK_HEADING) {
            text
        } else {
            rewrite_list_section(&text, &TASK_HEADING, "## Tarefas", &task_block(&self.tasks), true, false)
        };
        text = if self.materials.is_empty() && !has_section(&text, &MATERIAL_HEADING) {
            text
        } else {
            rewrite_list_section(&text, &MATERIAL_HEADING, "## Materiais", &material_block(&self.materials), false, false)
        };
        text = if self.decisions.is_empty() && !has_section(&text, &DECISION_HEADING) {
            text
        } else {
            rewrite_list_section(&text, &DECISION_HEADING, "## Decisões", &decision_block(&self.decisions), false, true)
        };
        text = if self.questions.is_empty() && !has_section(&text, &QUESTION_HEADING) {
            text
        } else {
            rewrite_list_section(&text, &QUESTION_HEADING, "## Questões abertas", &question_block(&self.questions), false, false)
        };
        text = rewrite_section(&text, &SESSION_HEADING, "## Sessões", &session_block(&self.sessions), false);
        text = if self.checkins.is_empty() && !has_section(&text, &CHECKIN_HEADING) {
            text
        } else {
            rewrite_list_section(&text, &CHECKIN_HEADING, "## Check-ins", &checkin_block(&self.checkins), false, true)
        };
        text
    }
}

pub fn week_start(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

// ── templates and areas ────────────────────────────────────────────────────

pub struct ProjectTemplate {
    pub key: &'static str,
    pub name: &'static str,
    pub hint: &'static str,
    pub area: &'static str,
    pub icon: &'static str,
    pub color: &'static str,
    pub steps: &'static [&'static str],
}

pub const TEMPLATES: &[ProjectTemplate] = &[
    ProjectTemplate {
        key: "album",
        name: "Álbum",
        hint: "compor, gravar, mixar, lançar",
        area: "Música",
        icon: "musica",
        color: "#b07a7a",
        steps: &["Definir o conceito", "Compor o repertório", "Pré-produção", "Gravar", "Mixar", "Masterizar", "Lançar"],
    },
    ProjectTemplate {
        key: "jogo",
        name: "Jogo",
        hint: "do protótipo à demo",
        area: "Jogos",
        icon: "jogo",
        color: "#7a8fb0",
        steps: &["Conceito e referências", "Protótipo jogável", "Sistemas principais", "Arte e som", "Níveis e conteúdo", "Polimento", "Demo e lançamento"],
    },
    ProjectTemplate {
        key: "pcb",
        name: "Placa (PCB)",
        hint: "esquema, layout, fabricação",
        area: "Eletrônica",
        icon: "eletronica",
        color: "#6f9a8a",
        steps: &["Esquema elétrico", "Escolher componentes", "Layout da placa", "Revisão do layout", "Fabricar", "Montar e soldar", "Firmware", "Testar e validar"],
    },
    ProjectTemplate {
        key: "livro",
        name: "Livro",
        hint: "da estrutura à publicação",
        area: "Escrita",
        icon: "escrita",
        color: "#b08a5a",
        steps: &["Estrutura e pesquisa", "Primeiro rascunho", "Revisão estrutural", "Edição linha a linha", "Leitura crítica", "Capa e diagramação", "Publicar"],
    },
    ProjectTemplate {
        key: "software",
        name: "Software",
        hint: "problema, núcleo, interface",
        area: "Software",
        icon: "software",
        color: "#8a7ab8",
        steps: &["Definir o problema", "Protótipo", "Núcleo funcionando", "Interface", "Testes e correções", "Documentação", "Publicar"],
    },
    ProjectTemplate {
        key: "pesquisa",
        name: "Pesquisa",
        hint: "pergunta, método, resultado",
        area: "Pesquisa",
        icon: "pesquisa",
        color: "#6a8fa8",
        steps: &["Pergunta e hipótese", "Levantamento", "Método", "Coleta", "Análise", "Escrever", "Publicar"],
    },
];

pub fn template(key: &str) -> Option<&'static ProjectTemplate> {
    let key = normalize(key);
    TEMPLATES.iter().find(|t| t.key == key || normalize(t.name) == key)
}

pub struct AreaStyle {
    pub name: &'static str,
    pub color: &'static str,
    pub icon: &'static str,
}

pub const AREAS: &[AreaStyle] = &[
    AreaStyle { name: "Música", color: "#b07a7a", icon: "musica" },
    AreaStyle { name: "Jogos", color: "#7a8fb0", icon: "jogo" },
    AreaStyle { name: "Eletrônica", color: "#6f9a8a", icon: "eletronica" },
    AreaStyle { name: "Escrita", color: "#b08a5a", icon: "escrita" },
    AreaStyle { name: "Software", color: "#8a7ab8", icon: "software" },
    AreaStyle { name: "Pesquisa", color: "#6a8fa8", icon: "pesquisa" },
    AreaStyle { name: "Arte", color: "#a06a8a", icon: "arte" },
    AreaStyle { name: "Vídeo", color: "#a0785a", icon: "video" },
    AreaStyle { name: "Curso", color: "#8a9a5a", icon: "curso" },
    AreaStyle { name: "Pessoal", color: "#7a8290", icon: "casa" },
];

const AREA_FALLBACK: &[&str] = &["#7c8f6a", "#8a7ab8", "#6a8fa8", "#b07a7a", "#b08a5a", "#6f9a8a", "#a06a8a", "#7a8290"];

pub fn area_color(area: &str) -> String {
    let key = normalize(area);
    if key.is_empty() || key == "geral" {
        return "#7c8f6a".into();
    }
    if let Some(a) = AREAS.iter().find(|a| normalize(a.name) == key) {
        return a.color.into();
    }
    let mut hash: u32 = 0;
    for b in key.bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(b as u32);
    }
    AREA_FALLBACK[(hash as usize) % AREA_FALLBACK.len()].into()
}

pub fn area_icon(area: &str) -> &'static str {
    let key = normalize(area);
    AREAS.iter().find(|a| normalize(a.name) == key).map(|a| a.icon).unwrap_or("alvo")
}

// ── portfolio arithmetic ────────────────────────────────────────────────────

/// Minutes per area between two dates, inclusive.
pub fn minutes_by_area(projects: &[Project], from: NaiveDate, to: NaiveDate) -> BTreeMap<String, u32> {
    let mut out: BTreeMap<String, u32> = BTreeMap::new();
    for p in projects {
        for s in &p.sessions {
            if s.date >= from && s.date <= to {
                *out.entry(p.area.clone()).or_insert(0) += s.minutes;
            }
        }
    }
    out
}

/// A small CSV of the portfolio, for backup and for spreadsheets.
pub fn csv(projects: &[Project]) -> String {
    fn esc(s: &str) -> String {
        format!("\"{}\"", s.replace('"', "\"\""))
    }
    let mut out = String::from("projeto,frente,estagio,prioridade,progresso,etapas_feitas,etapas,minutos,ultima_sessao,prazo,arquivado\n");
    for p in projects {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{}\n",
            esc(&p.name),
            esc(&p.area),
            p.stage.field(),
            match p.priority {
                Priority::High => "alta",
                Priority::Medium => "media",
                Priority::Low => "baixa",
                Priority::None => "",
            },
            p.progress_percent(),
            p.done_milestones(),
            p.milestones.len(),
            p.minutes_total(),
            p.last_worked().map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            p.due.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            if p.archived { "sim" } else { "nao" },
        ));
    }
    out
}

/// A monthly review note: the whole atelier on one page, with room to think.
pub fn review_note(projects: &[Project], today: NaiveDate) -> String {
    const MONTHS: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
    let month = MONTHS[today.month0() as usize];
    let start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
    let end = if today.month() == 12 {
        NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).unwrap_or(today)
    } else {
        NaiveDate::from_ymd_opt(today.year(), today.month() + 1, 1).unwrap_or(today)
    } - Duration::days(1);
    let active: Vec<&Project> = projects.iter().filter(|p| !p.archived && p.stage.is_active()).collect();
    let paused: Vec<&Project> = projects.iter().filter(|p| !p.archived && p.stage == Stage::Paused).collect();
    let minutes: u32 = active.iter().map(|p| p.minutes_recent(today, 30)).sum();
    let mut stalled: Vec<&Project> = active.iter().copied().filter(|p| p.needs_attention(today)).collect();
    stalled.extend(paused.iter().copied());
    stalled.sort_by_key(|p| std::cmp::Reverse(p.quiet_days(today)));

    let mut out = String::new();
    out.push_str(&format!(
        "---\ntracker: revisão\ntipo: ateliê\nmes: {}-{:02}\ninicio: {}\nfim: {}\n---\n\n# Ateliê — {month} de {}\n\n",
        today.year(),
        today.month(),
        start.format("%Y-%m-%d"),
        end.format("%Y-%m-%d"),
        today.year()
    ));
    out.push_str(&format!("{} projetos ativos · {} em pausa · {} em 30 dias\n\n", active.len(), paused.len(), fmt_minutes(minutes)));
    out.push_str("## O retrato do mês\n\n| Projeto | Frente | Estágio | Progresso | Tempo | Última sessão |\n| --- | --- | --- | --- | --- | --- |\n");
    let mut sorted = projects.iter().filter(|p| !p.archived).collect::<Vec<_>>();
    sorted.sort_by_key(|p| (p.stage.order(), std::cmp::Reverse(p.minutes_recent(today, 30))));
    for p in sorted {
        let last = p.last_worked().map(|d| d.format("%d/%m").to_string()).unwrap_or_else(|| "—".into());
        out.push_str(&format!(
            "| {} | {} | {} | {}% | {} | {} |\n",
            p.name.replace('|', "\\|"),
            p.area,
            p.stage.label(),
            p.progress_percent(),
            fmt_minutes(p.minutes_recent(today, 30)),
            last
        ));
    }
    out.push_str("\n## O que avançou\n\n- \n\n## O que está parado\n\n");
    if stalled.is_empty() {
        out.push_str("- Nada pedindo atenção há duas semanas.\n");
    } else {
        for p in &stalled {
            let state = if p.stage == Stage::Paused { "em pausa" } else { "sem sessões há dois semanas" };
            out.push_str(&format!(
                "- **{}** — {}, há {} dias. Próximo passo: {}.\n",
                p.name,
                state,
                p.quiet_days(today),
                p.next_step().map(|(_, m)| m.text.as_str()).unwrap_or("definir as etapas")
            ));
        }
    }
    out.push_str("\n## Próximo passo de cada projeto\n\n");
    for p in active.iter().filter(|p| p.next_step().is_some()) {
        out.push_str(&format!("- **{}** — {}\n", p.name, p.next_step().unwrap().1.text));
    }
    out.push_str("\n## O que entra no próximo mês\n\n- \n\n## O que sai da fila\n\n- \n");
    out
}

fn fmt_minutes(minutes: u32) -> String {
    if minutes < 60 {
        format!("{minutes} min")
    } else if minutes % 60 == 0 {
        format!("{} h", minutes / 60)
    } else {
        format!("{}h{:02}", minutes / 60, minutes % 60)
    }
}

/// Total minutes per week (Monday), oldest first./// Total minutes per week (Monday), oldest first.
pub fn minutes_by_week(projects: &[Project], today: NaiveDate, weeks: usize) -> Vec<u32> {
    let weeks = weeks.max(1);
    let mut out = vec![0; weeks];
    for p in projects {
        for (i, m) in p.activity(today, weeks).iter().enumerate() {
            out[i] += m;
        }
    }
    out
}

// ── sections ──────────────────────────────────────────────────────────────

static MILESTONE_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{2,3}\s*(etapas?|marcos?|milestones?|passos?|checklist)\s*$").unwrap());
static SESSION_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{2,3}\s*(sess\w*|trabalho|horas|time|log)\s*$").unwrap());
static BRIEF_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{2,3}\s*(brief|briefing|sobre|objetivo|resumo|descrição longa|descricao longa)\s*$").unwrap());
static CADERNO_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{2,3}\s*(caderno|notas?|di[áa]rio|documento)\s*$").unwrap());
static TASK_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{2,3}\s*(tarefas?|tasks?|afazeres|pr[óo]ximas a[çc][õo]es|pr[óo]ximos passos)\s*$").unwrap());
static MATERIAL_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{2,3}\s*(materiais?|material|refer[êe]ncias?|links?|recursos?)\s*$").unwrap());
static DECISION_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{2,3}\s*(decis[õo]es?|decisions?|registro de decis[õo]es)\s*$").unwrap());
static QUESTION_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{2,3}\s*(quest[õo]es abertas|quest[õo]es|d[úu]vidas?|perguntas?|open questions)\s*$").unwrap());
static CHECKIN_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{2,3}\s*(check-?ins?|atualiza[çc][õo]es|status)\s*$").unwrap());
static CHECKBOX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[-*+]\s+\[( |x|X)\]\s+(.+?)\s*$").unwrap());
static TASK_CHECKBOX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\s*[-*+]\s+\[( |x|X)\]\s+(.+?)\s*$").unwrap());
static INLINE_FIELD: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[\s*([^\[\]\n]{1,60}?)\s*::\s*([^\]\n]*)\]").unwrap());
static WIKILINK: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[\[([^\[\]\n]+?)\]\]").unwrap());
static MD_LINK: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\[([^\]]+)\]\(([^)]+)\)").unwrap());
static EMOJI_DATE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?:\u{1F4C5}|\u{2705}|\u{1F6EB}|\u{23F3})\u{FE0F}?\s*(\d{4}-\d{2}-\d{2})").unwrap());

fn section(lines: &[&str], heading: &Regex) -> Option<(usize, usize)> {
    // A stage heading inside `## Caderno` is `###`, but a tracker section is
    // `##`: when both names exist, the top-level one is the section. A `###`
    // section outside the notebook is still read for older notes.
    let top = |l: &&str| {
        let t = l.trim_start();
        t.starts_with("## ") && !t.starts_with("### ")
    };
    let caderno = lines.iter().position(|l| {
        let t = l.trim_start();
        t.starts_with("## ") && !t.starts_with("### ") && CADERNO_HEADING.is_match(t)
    });
    let caderno_end = caderno
        .and_then(|h| {
            lines
                .iter()
                .enumerate()
                .skip(h + 1)
                .find(|(_, l)| l.trim_start().starts_with("## "))
                .map(|(i, _)| i)
        })
        .unwrap_or(lines.len());
    let outside_caderno = |i: usize| caderno.is_none_or(|h| i <= h || i >= caderno_end);
    let mut fallback = None;
    let mut head = None;
    for (i, l) in lines.iter().enumerate() {
        if heading.is_match(l.trim()) {
            if top(l) {
                head = Some(i);
                break;
            }
            if fallback.is_none() && outside_caderno(i) {
                fallback = Some(i);
            }
        }
    }
    let head = head.or(fallback)?;
    let end = lines
        .iter()
        .enumerate()
        .skip(head + 1)
        .find(|(_, l)| l.trim_start().starts_with("## "))
        .map(|(i, _)| i)
        .unwrap_or(lines.len());
    Some((head, end))
}

fn section_body(text: &str, heading: &Regex) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let (head, end) = section(&lines, heading)?;
    Some(lines[head + 1..end].join("\n").trim_matches('\n').to_string())
}

fn has_section(text: &str, heading: &Regex) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    section(&lines, heading).is_some()
}

fn parse_brief(text: &str) -> String {
    section_body(text, &BRIEF_HEADING).unwrap_or_default()
}

fn parse_caderno(text: &str) -> String {
    section_body(text, &CADERNO_HEADING).unwrap_or_default()
}

/// A `[key:: value]` inline field, ignoring wikilinks.
fn field(raw: &str, keys: &[&str]) -> Option<String> {
    for c in INLINE_FIELD.captures_iter(raw) {
        let key = normalize(&c[1]).replace(['_', ' '], "-");
        if keys.iter().any(|k| normalize(k).replace(['_', ' '], "-") == key) {
            let value = c[2].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn emoji_date(raw: &str) -> Option<NaiveDate> {
    EMOJI_DATE.captures_iter(raw).find_map(|c| parse_date(&c[1]))
}

/// Remove inline fields and date tokens, keeping `[[links]]` and `#tags`.
fn clean_text(raw: &str) -> String {
    let no_fields = INLINE_FIELD.replace_all(raw, " ");
    let no_dates = EMOJI_DATE.replace_all(&no_fields, " ");
    no_dates.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn field_safe(value: &str) -> String {
    value.replace(['[', ']', '|'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn note_label(target: &str) -> String {
    let base = target.rsplit('/').next().unwrap_or(target);
    base.strip_suffix(".md").unwrap_or(base).to_string()
}

/// Separate a wikilink from the text around it. The link is the stage note;
/// the label (or the text outside it) is what the checklist shows.
fn split_stage_link(raw: &str) -> (String, Option<String>) {
    let Some(c) = WIKILINK.captures(raw) else { return (raw.to_string(), None) };
    let (target, alias) = crate::syntax::split_wikilink(&c[1]);
    let mut rest = String::new();
    rest.push_str(&raw[..c.get(0).unwrap().start()]);
    rest.push_str(&raw[c.get(0).unwrap().end()..]);
    // A link is the stage's own note only when it is the whole line (dates
    // and inline fields aside). "Ler [[O Hobbit]]" is a milestone about a
    // book, not a link to the stage.
    let leftover = clean_text(&rest);
    if !leftover.is_empty() {
        return (raw.to_string(), None);
    }
    let text = alias.map(str::to_string).unwrap_or_else(|| note_label(target));
    (text, Some(target.to_string()))
}

fn parse_milestones(text: &str) -> Vec<Milestone> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = section(&lines, &MILESTONE_HEADING) else { return Vec::new() };
    let mut out = Vec::new();
    for line in &lines[head + 1..end] {
        let Some(c) = CHECKBOX.captures(line) else { continue };
        let raw = c[2].trim();
        let (raw_text, note) = split_stage_link(raw);
        let date = field(raw, &["due", "prazo", "data"]).and_then(|v| parse_date(&v)).or_else(|| emoji_date(raw));
        let text = clean_text(&raw_text);
        if text.is_empty() {
            continue;
        }
        out.push(Milestone { text, done: !c[1].trim().is_empty(), date, note });
    }
    out
}

fn parse_tasks(text: &str) -> Vec<ProjectTask> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = section(&lines, &TASK_HEADING) else { return Vec::new() };
    let mut out = Vec::new();
    let mut i = head + 1;
    while i < end {
        let line = lines[i];
        let Some(c) = TASK_CHECKBOX.captures(line) else {
            i += 1;
            continue;
        };
        let raw = c[2].trim();
        let stage = field(raw, &["etapa", "stage", "fase"]);
        let due = field(raw, &["due", "prazo", "data"]).and_then(|v| parse_date(&v)).or_else(|| emoji_date(raw));
        let priority = field(raw, &["prioridade", "priority"]).map(|v| Priority::parse(&v)).unwrap_or_default();
        let text = clean_text(raw);
        // Continuation lines are indented by four spaces (or a tab): free
        // writing under the task, including blank lines and nested lists.
        let mut details_lines: Vec<&str> = Vec::new();
        let mut j = i + 1;
        while j < end {
            let l = lines[j];
            if let Some(rest) = l.strip_prefix("    ").or_else(|| l.strip_prefix('\t')) {
                details_lines.push(rest.trim_end_matches('\r'));
                j += 1;
            } else {
                break;
            }
        }
        let details = details_lines.join("\n").trim_end().to_string();
        if !text.is_empty() {
            out.push(ProjectTask { text, done: !c[1].trim().is_empty(), stage, due, priority, details });
        }
        i = j;
    }
    out
}

fn parse_materials(text: &str) -> Vec<Material> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = section(&lines, &MATERIAL_HEADING) else { return Vec::new() };
    let mut out = Vec::new();
    for line in &lines[head + 1..end] {
        let trimmed = line.trim();
        let Some(raw) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")).or_else(|| trimmed.strip_prefix("+ ")) else { continue };
        let raw = raw.trim();
        let stage = field(raw, &["etapa", "stage", "fase"]);
        let raw = INLINE_FIELD.replace_all(raw, " ").trim().to_string();
        if raw.is_empty() {
            continue;
        }
        if let Some(c) = WIKILINK.captures(&raw) {
            let (target, alias) = crate::syntax::split_wikilink(&c[1]);
            let mut rest = String::new();
            rest.push_str(&raw[..c.get(0).unwrap().start()]);
            rest.push_str(&raw[c.get(0).unwrap().end()..]);
            let rest = rest.trim();
            let label = if rest.is_empty() { alias.map(str::to_string).unwrap_or_else(|| note_label(target)) } else { rest.to_string() };
            out.push(Material { label, target: target.to_string(), external: false, stage });
        } else if let Some(c) = MD_LINK.captures(&raw) {
            out.push(Material { label: c[1].trim().to_string(), target: c[2].trim().to_string(), external: true, stage });
        } else if raw.starts_with("http://") || raw.starts_with("https://") {
            out.push(Material { label: raw.clone(), target: raw, external: true, stage });
        } else {
            out.push(Material { label: raw, target: String::new(), external: false, stage });
        }
    }
    out
}

fn parse_decisions(text: &str) -> Vec<Decision> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = section(&lines, &DECISION_HEADING) else { return Vec::new() };
    let mut out = Vec::new();
    for line in &lines[head + 1..end] {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cells = split_row(trimmed);
        if cells.is_empty() {
            continue;
        }
        let first = cells[0].trim();
        if normalize(first) == "data" || first.chars().all(|c| matches!(c, '-' | ':' | ' ')) {
            continue;
        }
        let (date, text, why) = if cells.len() >= 3 {
            (parse_date(first), cells[1].replace("\\|", "|"), cells[2].replace("\\|", "|"))
        } else if cells.len() == 2 && parse_date(first).is_some() {
            (parse_date(first), cells[1].replace("\\|", "|"), String::new())
        } else if cells.len() == 2 {
            (None, cells[0].replace("\\|", "|"), cells[1].replace("\\|", "|"))
        } else {
            (parse_date(first), cells[0].replace("\\|", "|"), String::new())
        };
        let text = text.trim().to_string();
        if !text.is_empty() {
            out.push(Decision { date, text, why: why.trim().to_string() });
        }
    }
    out
}

fn parse_questions(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = section(&lines, &QUESTION_HEADING) else { return Vec::new() };
    let mut out = Vec::new();
    for line in &lines[head + 1..end] {
        let trimmed = line.trim();
        let Some(raw) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")).or_else(|| trimmed.strip_prefix("+ ")) else { continue };
        let raw = raw.trim();
        let text = if let Some(c) = TASK_CHECKBOX.captures(trimmed) { c[2].trim().to_string() } else { raw.to_string() };
        if !text.is_empty() {
            out.push(text);
        }
    }
    out
}

fn parse_checkins(text: &str) -> Vec<CheckIn> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = section(&lines, &CHECKIN_HEADING) else { return Vec::new() };
    let mut out = Vec::new();
    for line in &lines[head + 1..end] {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cells = split_row(trimmed);
        if cells.len() < 2 {
            continue;
        }
        let first = cells[0].trim();
        if normalize(first) == "data" || first.chars().all(|c| matches!(c, '-' | ':' | ' ')) {
            continue;
        }
        let Some(date) = parse_date(first) else { continue };
        let state = CheckInState::parse(&cells[1]);
        let note = cells.get(2).map(|s| s.replace("\\|", "|").trim().to_string()).unwrap_or_default();
        out.push(CheckIn { date, state, note });
    }
    out.sort_by(|a, b| b.date.cmp(&a.date));
    out
}

fn parse_sessions(text: &str) -> Vec<Session> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = section(&lines, &SESSION_HEADING) else { return Vec::new() };
    let mut out = Vec::new();
    let mut date_col = 0usize;
    let mut min_col = 1usize;
    let mut note_col = 2usize;
    let mut stage_col: Option<usize> = None;
    let mut header_seen = false;
    for line in &lines[head + 1..end] {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cells = split_row(trimmed);
        if cells.len() < 2 {
            continue;
        }
        let first = cells[0].trim();
        if !header_seen && normalize(first) == "data" {
            header_seen = true;
            for (i, cell) in cells.iter().enumerate() {
                match normalize(cell).as_str() {
                    "data" | "date" | "dia" => date_col = i,
                    "min" | "mins" | "minutos" | "tempo" | "horas" => min_col = i,
                    "etapa" | "stage" | "fase" => stage_col = Some(i),
                    "nota" | "note" | "notas" => note_col = i,
                    _ => {}
                }
            }
            continue;
        }
        if first.chars().all(|c| matches!(c, '-' | ':' | ' ')) {
            continue;
        }
        let Some(date) = cells.get(date_col).and_then(|s| parse_date(s)) else { continue };
        let Some(minutes) = cells.get(min_col).and_then(|s| parse_minutes(s)) else { continue };
        let stage = stage_col.and_then(|i| cells.get(i)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let note = cells.get(note_col).or_else(|| cells.last()).map(|s| s.replace("\\|", "|").trim().to_string()).unwrap_or_default();
        out.push(Session { date, minutes, stage, note });
    }
    out.sort_by(|a, b| b.date.cmp(&a.date));
    out
}

fn parse_minutes(text: &str) -> Option<u32> {
    let t = normalize(text).replace(',', ".");
    let t = t.replace("mins", "").replace("min", "");
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    if let Some((hours, rest)) = t.split_once('h') {
        let h: f32 = hours.trim().parse().ok()?;
        let m: f32 = if rest.trim().is_empty() { 0.0 } else { rest.trim().trim_end_matches('m').trim().parse().ok()? };
        let total = h * 60.0 + m;
        return (total > 0.0).then(|| total.round().max(1.0) as u32);
    }
    let value: f32 = t.parse().ok()?;
    (value > 0.0).then(|| value.round().max(1.0) as u32)
}

fn split_row(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for c in line.trim().trim_matches('|').chars() {
        if escaped {
            cur.push('\\');
            cur.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    if escaped {
        cur.push('\\');
    }
    cells.push(cur.trim().to_string());
    cells
}

fn milestone_block(milestones: &[Milestone]) -> String {
    let mut out = String::new();
    for m in milestones {
        let label = m.text.replace('\n', " ").replace('|', "\\|");
        let body = match &m.note {
            Some(target) => {
                let target = target.strip_suffix(".md").unwrap_or(target);
                let link_label = label.replace(['[', ']'], " ");
                format!("[[{}|{}]]", target.replace('\n', " "), link_label)
            }
            None => label,
        };
        let date = m.date.map(|d| format!(" 📅 {}", d.format("%Y-%m-%d"))).unwrap_or_default();
        out.push_str(&format!("- [{}] {}{}\n", if m.done { "x" } else { " " }, body, date));
    }
    out
}

fn task_block(tasks: &[ProjectTask]) -> String {
    let mut out = String::new();
    for t in tasks {
        let mut line = format!("- [{}] {}", if t.done { "x" } else { " " }, t.text.replace('\n', " "));
        if let Some(d) = t.due {
            line.push_str(&format!(" [due:: {}]", d.format("%Y-%m-%d")));
        }
        match t.priority {
            Priority::High => line.push_str(" [prioridade:: alta]"),
            Priority::Medium => line.push_str(" [prioridade:: media]"),
            Priority::Low => line.push_str(" [prioridade:: baixa]"),
            Priority::None => {}
        }
        if let Some(stage) = &t.stage {
            line.push_str(&format!(" [etapa:: {}]", field_safe(stage)));
        }
        out.push_str(&line);
        out.push('\n');
        for detail_line in t.details.lines() {
            out.push_str("    ");
            out.push_str(detail_line);
            out.push('\n');
        }
    }
    out
}

fn material_block(materials: &[Material]) -> String {
    let mut out = String::new();
    for m in materials {
        let label = m.label.replace('\n', " ").replace('|', "\\|");
        let mut line = if m.target.is_empty() {
            format!("- {label}")
        } else if m.external {
            format!("- [{}]({})", label, m.target.replace(')', "%29"))
        } else if m.label == note_label(&m.target) {
            format!("- [[{}]]", m.target)
        } else {
            format!("- [[{}|{}]]", m.target, label)
        };
        if let Some(stage) = &m.stage {
            line.push_str(&format!(" [etapa:: {}]", field_safe(stage)));
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn decision_block(decisions: &[Decision]) -> String {
    let mut out = String::from("| Data | Decisão | Por quê |\n| --- | --- | --- |\n");
    for d in decisions {
        let date = d.date.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
        let text = d.text.replace('\n', " ").replace('|', "\\|");
        let why = d.why.replace('\n', " ").replace('|', "\\|");
        out.push_str(&format!("| {} | {} | {} |\n", date, text, why));
    }
    out
}

fn question_block(questions: &[String]) -> String {
    let mut out = String::new();
    for q in questions {
        out.push_str(&format!("- {}\n", q.replace('\n', " ")));
    }
    out
}

fn checkin_block(checkins: &[CheckIn]) -> String {
    let mut out = String::from("| Data | Estado | Nota |\n| --- | --- | --- |\n");
    for c in checkins {
        let note = c.note.replace('\n', " ").replace('|', "\\|");
        out.push_str(&format!("| {} | {} | {} |\n", c.date.format("%Y-%m-%d"), c.state.field(), note));
    }
    out
}

fn session_block(sessions: &[Session]) -> String {
    let with_stage = sessions.iter().any(|s| s.stage.is_some());
    let mut out = if with_stage {
        String::from("| Data | Min | Etapa | Nota |\n| --- | --- | --- | --- |\n")
    } else {
        String::from("| Data | Min | Nota |\n| --- | --- | --- |\n")
    };
    for s in sessions {
        let note = s.note.replace('\n', " ").replace('|', "\\|");
        if with_stage {
            let stage = s.stage.as_deref().unwrap_or("").replace('|', "\\|");
            out.push_str(&format!("| {} | {} | {} | {} |\n", s.date.format("%Y-%m-%d"), s.minutes, stage, note));
        } else {
            out.push_str(&format!("| {} | {} | {} |\n", s.date.format("%Y-%m-%d"), s.minutes, note));
        }
    }
    out
}

/// Replace the checklist/table of a section, keeping prose that is not part
/// of it. The section is created at the end when it does not exist.
fn rewrite_section(text: &str, heading: &Regex, title: &str, block: &str, checklist: bool) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    if let Some((head, end)) = section(&lines, heading) {
        out.extend(lines[..=head].iter().map(|s| s.to_string()));
        out.push(String::new());
        out.extend(block.lines().map(|s| s.to_string()));
        let mut extras: Vec<&str> = Vec::new();
        for l in &lines[head + 1..end] {
            let t = l.trim();
            if t.is_empty() || t.starts_with('|') {
                continue;
            }
            if checklist && CHECKBOX.is_match(l) {
                continue;
            }
            extras.push(l);
        }
        if !extras.is_empty() {
            out.push(String::new());
            out.extend(extras.into_iter().map(|s| s.to_string()));
        }
        if lines.get(end).is_some_and(|l| l.trim_start().starts_with("## ")) {
            out.push(String::new());
        }
        out.extend(lines[end..].iter().map(|s| s.to_string()));
    } else {
        out.extend(lines.iter().map(|s| s.to_string()));
        let mut insert = out.len();
        while insert > 0 && out[insert - 1].trim().is_empty() {
            insert -= 1;
        }
        out.insert(insert, String::new());
        out.insert(insert + 1, title.to_string());
        out.insert(insert + 2, String::new());
        let block_lines: Vec<&str> = block.lines().collect();
        for (i, l) in block_lines.into_iter().enumerate() {
            out.insert(insert + 3 + i, l.to_string());
        }
    }
    let mut text = out.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn is_list_line(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
        return true;
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    digits > 0 && (t[digits..].starts_with('.') || t[digits..].starts_with(')'))
}

/// Replace the whole body of a section. Used for the brief and the notebook,
/// whose body is exactly what the editor shows.
fn replace_section_body(text: &str, heading: &Regex, title: &str, body: &str) -> String {
    let body = body.trim_matches('\n');
    if body.trim().is_empty() {
        return remove_section(text, heading);
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    if let Some((head, end)) = section(&lines, heading) {
        out.extend(lines[..=head].iter().map(|s| s.to_string()));
        out.push(String::new());
        out.extend(body.lines().map(|s| s.to_string()));
        if lines.get(end).is_some_and(|l| l.trim_start().starts_with("## ")) {
            out.push(String::new());
        }
        out.extend(lines[end..].iter().map(|s| s.to_string()));
    } else {
        out.extend(lines.iter().map(|s| s.to_string()));
        let mut insert = out.len();
        while insert > 0 && out[insert - 1].trim().is_empty() {
            insert -= 1;
        }
        out.insert(insert, String::new());
        out.insert(insert + 1, title.to_string());
        out.insert(insert + 2, String::new());
        let body_lines: Vec<&str> = body.lines().collect();
        for (i, l) in body_lines.into_iter().enumerate() {
            out.insert(insert + 3 + i, l.to_string());
        }
    }
    let mut text = out.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// Rewrite a section made of list items or table rows, keeping prose that is
/// not part of it. Unlike `rewrite_section`, list lines are replaced instead
/// of being kept as extras.
fn rewrite_list_section(text: &str, heading: &Regex, title: &str, block: &str, checklist: bool, keep_lists: bool) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    if let Some((head, end)) = section(&lines, heading) {
        out.extend(lines[..=head].iter().map(|s| s.to_string()));
        out.push(String::new());
        out.extend(block.lines().map(|s| s.to_string()));
        let mut extras: Vec<&str> = Vec::new();
        for l in &lines[head + 1..end] {
            let t = l.trim();
            if t.is_empty() || t.starts_with('|') || (!keep_lists && is_list_line(l)) {
                continue;
            }
            if checklist && (CHECKBOX.is_match(l) || l.starts_with("    ") || l.starts_with('\t')) {
                continue;
            }
            extras.push(l);
        }
        if !extras.is_empty() {
            out.push(String::new());
            out.extend(extras.into_iter().map(|s| s.to_string()));
        }
        if lines.get(end).is_some_and(|l| l.trim_start().starts_with("## ")) {
            out.push(String::new());
        }
        out.extend(lines[end..].iter().map(|s| s.to_string()));
    } else {
        out.extend(lines.iter().map(|s| s.to_string()));
        let mut insert = out.len();
        while insert > 0 && out[insert - 1].trim().is_empty() {
            insert -= 1;
        }
        out.insert(insert, String::new());
        out.insert(insert + 1, title.to_string());
        out.insert(insert + 2, String::new());
        let block_lines: Vec<&str> = block.lines().collect();
        for (i, l) in block_lines.into_iter().enumerate() {
            out.insert(insert + 3 + i, l.to_string());
        }
    }
    let mut text = out.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// Remove a section and its body, leaving the rest of the note intact.
fn remove_section(text: &str, heading: &Regex) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let Some((head, end)) = section(&lines, heading) else { return text.to_string() };
    let mut out: Vec<String> = lines[..head].iter().map(|s| s.to_string()).collect();
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let after: Vec<&str> = lines[end..].iter().copied().skip_while(|l| l.trim().is_empty()).collect();
    if !after.is_empty() {
        out.push(String::new());
        out.extend(after.into_iter().map(|s| s.to_string()));
    }
    if out.is_empty() { return String::new(); }
    let mut text = out.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn caderno_section(caderno: &str, title: &str) -> Option<String> {
    let key = normalize(title);
    let lines: Vec<&str> = caderno.lines().collect();
    let mut start = None;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("### ") {
            if normalize(rest) == key {
                start = Some(i);
                break;
            }
        }
    }
    let start = start?;
    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, l)| {
            let t = l.trim_start();
            t.starts_with("### ") || t.starts_with("## ")
        })
        .map(|(i, _)| i)
        .unwrap_or(lines.len());
    Some(lines[start + 1..end].join("\n").trim_matches('\n').to_string())
}

fn set_caderno_section(caderno: &str, title: &str, body: &str) -> String {
    let key = normalize(title);
    let body = body.trim_matches('\n');
    let lines: Vec<&str> = caderno.lines().collect();
    let mut start = None;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("### ") {
            if normalize(rest) == key {
                start = Some(i);
                break;
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    if let Some(start) = start {
        let end = lines
            .iter()
            .enumerate()
            .skip(start + 1)
            .find(|(_, l)| {
                let t = l.trim_start();
                t.starts_with("### ") || t.starts_with("## ")
            })
            .map(|(i, _)| i)
            .unwrap_or(lines.len());
        out.extend(lines[..start].iter().map(|s| s.to_string()));
        if !body.trim().is_empty() {
            out.push(format!("### {}", title.trim()));
            out.push(String::new());
            out.extend(body.lines().map(|s| s.to_string()));
            out.push(String::new());
        }
        out.extend(lines[end..].iter().map(|s| s.to_string()));
    } else {
        if body.trim().is_empty() {
            return caderno.to_string();
        }
        out.extend(lines.iter().map(|s| s.to_string()));
        while out.last().is_some_and(|l| l.trim().is_empty()) {
            out.pop();
        }
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push(format!("### {}", title.trim()));
        out.push(String::new());
        out.extend(body.lines().map(|s| s.to_string()));
    }
    // collapse runs of blank lines left by a removed section
    let mut clean: Vec<String> = Vec::new();
    for line in out {
        if line.trim().is_empty() && clean.last().is_some_and(|l: &String| l.trim().is_empty()) {
            continue;
        }
        clean.push(line);
    }
    clean.join("\n").trim_matches('\n').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    const NOTE: &str = "---\ntracker: projeto\nid: noite-clara\nnome: Noite Clara\nfrente: Música\nestagio: construindo\ncor: \"#b07a7a\"\nicone: musica\nprioridade: alta\nprazo: 2027-03-01\ncriado: 2026-11-02\narquivado: false\ndescricao: Um disco sobre o que fica.\ntags: [atelie]\n---\n\n# Noite Clara\n\nUma anotação que não pertence ao tracker.\n\n## Etapas\n\n- [x] Escolher o repertório\n- [ ] Gravar as bases\n- [ ] Mixar\n- [ ] Masterizar\n\n## Sessões\n\n| Data | Min | Nota |\n| --- | --- | --- |\n| 2026-12-02 | 90 | Bases da faixa 3 |\n| 2026-11-28 | 45 | Referências |\n";

    #[test]
    fn parses_a_project_note() {
        let p = Project::parse("Rotina/Projetos/Noite Clara.md", NOTE).unwrap();
        assert_eq!(p.name, "Noite Clara");
        assert_eq!(p.area, "Música");
        assert_eq!(p.stage, Stage::Building);
        assert_eq!(p.priority, Priority::High);
        assert_eq!(p.due, Some(d("2027-03-01")));
        assert_eq!(p.milestones.len(), 4);
        assert_eq!(p.done_milestones(), 1);
        assert_eq!(p.progress_percent(), 25);
        assert_eq!(p.next_step().unwrap().1.text, "Gravar as bases");
        assert_eq!(p.sessions.len(), 2);
        assert_eq!(p.minutes_total(), 135);
        assert_eq!(p.last_worked(), Some(d("2026-12-02")));
        assert_eq!(p.quiet_days(d("2026-12-12")), 10);
        assert!(!p.needs_attention(d("2026-12-12")));
        assert!(p.needs_attention(d("2026-12-20")));
    }

    #[test]
    fn rendering_keeps_unknown_keys_and_the_body() {
        let mut p = Project::parse("Rotina/Projetos/Noite Clara.md", NOTE).unwrap();
        p.milestones[1].done = true;
        p.add_session(d("2026-12-03"), 30, "Mixagem | teste");
        let text = p.render();
        assert!(text.contains("tags: [atelie]"));
        assert!(text.contains("Uma anotação que não pertence ao tracker."));
        assert!(text.contains("- [x] Gravar as bases"));
        assert!(text.contains("| 2026-12-03 | 30 | Mixagem \\| teste |"));
        let again = Project::parse("Rotina/Projetos/Noite Clara.md", &text).unwrap();
        assert_eq!(again.milestones.len(), 4);
        assert_eq!(again.done_milestones(), 2);
        assert_eq!(again.minutes_total(), 165);
        assert_eq!(again.progress_percent(), 50);
    }

    #[test]
    fn render_is_stable() {
        let p = Project::parse("Rotina/Projetos/Noite Clara.md", NOTE).unwrap();
        let once = p.render();
        let twice = Project::parse("Rotina/Projetos/Noite Clara.md", &once).unwrap().render();
        assert_eq!(once, twice);
    }

    #[test]
    fn progress_falls_back_to_the_explicit_number() {
        let text = "---\ntracker: projeto\nnome: Capa\nfrente: Arte\nestagio: ideia\nprogresso: 40\ncriado: 2026-12-01\n---\n\n# Capa\n";
        let mut p = Project::parse("Rotina/Projetos/Capa.md", text).unwrap();
        assert_eq!(p.progress_percent(), 40);
        p.add_milestone("Rascunho");
        assert_eq!(p.progress_percent(), 0);
        p.toggle_milestone(0);
        assert_eq!(p.progress_percent(), 100);
    }

    #[test]
    fn stages_round_trip() {
        for stage in [Stage::Idea, Stage::Exploring, Stage::Building, Stage::Polishing, Stage::Shipping, Stage::Paused, Stage::Done] {
            assert_eq!(Stage::parse(stage.field()), stage);
            assert_eq!(Stage::parse(stage.label()), stage);
        }
        assert_eq!(Stage::parse("em obra"), Stage::Building);
        assert_eq!(Stage::parse("quase lá"), Stage::Polishing);
        assert_eq!(Stage::parse("lançamento"), Stage::Shipping);
        assert_eq!(Stage::next(Stage::Building), Some(Stage::Polishing));
    }

    #[test]
    fn a_new_project_is_a_valid_note() {
        let p = Project::new("Rotina/Projetos/Órbita.md", "Órbita", "Música", d("2026-12-01"));
        let text = p.render();
        let again = Project::parse("Rotina/Projetos/Órbita.md", &text).unwrap();
        assert_eq!(again.name, "Órbita");
        assert_eq!(again.area, "Música");
        assert_eq!(again.stage, Stage::Idea);
        assert_eq!(again.progress_percent(), 0);
        assert!(text.contains("## Etapas"));
        assert!(text.contains("## Sessões"));
    }

    #[test]
    fn a_template_fills_the_checklist() {
        let t = template("album").unwrap();
        let p = Project::from_template("Rotina/Projetos/Disco.md", "Disco", t, d("2026-12-01"));
        assert_eq!(p.milestones.len(), 7);
        assert_eq!(p.area, "Música");
        assert_eq!(p.next_step().unwrap().1.text, "Definir o conceito");
        assert_eq!(p.progress_percent(), 0);
    }

    #[test]
    fn sessions_accept_hours_and_minutes() {
        assert_eq!(parse_minutes("90"), Some(90));
        assert_eq!(parse_minutes("1h30"), Some(90));
        assert_eq!(parse_minutes("2h"), Some(120));
        assert_eq!(parse_minutes("45 min"), Some(45));
        assert_eq!(parse_minutes("0"), None);
    }

    #[test]
    fn sessions_with_the_same_day_are_kept() {
        let mut p = Project::new("Rotina/Projetos/Teste.md", "Teste", "Geral", d("2026-12-01"));
        p.add_session(d("2026-12-02"), 20, "a");
        p.add_session(d("2026-12-02"), 40, "b");
        p.add_session(d("2026-12-01"), 10, "c");
        assert_eq!(p.sessions.len(), 3);
        assert_eq!(p.minutes_total(), 70);
        let text = p.render();
        let again = Project::parse("Rotina/Projetos/Teste.md", &text).unwrap();
        assert_eq!(again.sessions.len(), 3);
        assert_eq!(again.minutes_total(), 70);
    }

    #[test]
    fn activity_buckets_are_weeks_oldest_first() {
        let mut p = Project::new("Rotina/Projetos/Teste.md", "Teste", "Geral", d("2026-11-01"));
        p.add_session(d("2026-12-02"), 30, "");
        p.add_session(d("2026-11-18"), 60, "");
        let today = d("2026-12-03");
        let weeks = p.activity(today, 4);
        assert_eq!(weeks, vec![0, 60, 0, 30]);
    }

    const RICH: &str = "---\ntracker: projeto\nid: noite-clara\nnome: Noite Clara\nfrente: Música\nestagio: construindo\ncriado: 2026-11-02\n---\n\n# Noite Clara\n\n## Brief\n\n### Problema\n\nO disco precisa caber na noite.\n\n### Público\n\nQuem ouve alto, sozinho.\n\n## Etapas\n\n- [x] Conceito\n- [ ] Gravar as bases 📅 2027-01-15\n- [ ] [[Rotina/Projetos/Noite Clara/Mixar|Mixar]]\n- [ ] Ler [[O Hobbit]]\n\n## Caderno\n\n### Gravar as bases\n\nA fita primeiro, o digital depois.\n\n## Tarefas\n\n- [ ] Reservar o estúdio [etapa:: Gravar as bases] [due:: 2027-01-10] [prioridade:: alta]\n- [ ] Comprar cabos\n- [x] Afinar o piano [etapa:: Gravar as bases]\n\n## Materiais\n\n- [[Referências/Noite|Noite]] [etapa:: Gravar as bases]\n- [Ensaio](https://exemplo.com/ensaio)\n\n## Decisões\n\n| Data | Decisão | Por quê |\n| --- | --- | --- |\n| 2027-01-05 | Gravar em fita | O calor importa |\n\n## Questões abertas\n\n- Fita ou digital?\n\n## Sessões\n\n| Data | Min | Etapa | Nota |\n| --- | --- | --- | --- |\n| 2027-01-06 | 90 | Gravar as bases | Bases da faixa 3 |\n\n## Check-ins\n\n| Data | Estado | Nota |\n| --- | --- | --- |\n| 2027-01-07 | atencao | O estúdio atrasou |\n";

    #[test]
    fn a_rich_project_round_trips() {
        let p = Project::parse("Rotina/Projetos/Noite Clara.md", RICH).unwrap();
        assert!(p.brief.contains("### Problema"));
        assert!(p.brief.contains("caber na noite"));
        assert!(p.caderno.contains("### Gravar as bases"));
        assert_eq!(p.milestones.len(), 4);
        assert_eq!(p.milestones[1].date, Some(d("2027-01-15")));
        assert_eq!(p.milestones[2].note.as_deref(), Some("Rotina/Projetos/Noite Clara/Mixar"));
        assert_eq!(p.milestones[2].text, "Mixar");
        assert!(p.milestones[3].note.is_none());
        assert!(p.milestones[3].text.contains("[[O Hobbit]]"));
        assert_eq!(p.tasks.len(), 3);
        assert_eq!(p.tasks[0].stage.as_deref(), Some("Gravar as bases"));
        assert_eq!(p.tasks[0].due, Some(d("2027-01-10")));
        assert_eq!(p.tasks[0].priority, Priority::High);
        assert_eq!(p.tasks[1].stage, None);
        assert_eq!(p.materials.len(), 2);
        assert!(!p.materials[0].external);
        assert!(p.materials[1].external);
        assert_eq!(p.decisions.len(), 1);
        assert_eq!(p.decisions[0].why, "O calor importa");
        assert_eq!(p.questions, vec!["Fita ou digital?".to_string()]);
        assert_eq!(p.sessions[0].stage.as_deref(), Some("Gravar as bases"));
        assert_eq!(p.checkins[0].state, CheckInState::Attention);

        let text = p.render();
        let again = Project::parse("Rotina/Projetos/Noite Clara.md", &text).unwrap();
        assert_eq!(again.brief, p.brief);
        assert_eq!(again.caderno, p.caderno);
        assert_eq!(again.milestones, p.milestones);
        assert_eq!(again.tasks, p.tasks);
        assert_eq!(again.materials, p.materials);
        assert_eq!(again.decisions, p.decisions);
        assert_eq!(again.questions, p.questions);
        assert_eq!(again.sessions.len(), 1);
        assert_eq!(again.sessions[0].stage.as_deref(), Some("Gravar as bases"));
        assert_eq!(again.checkins.len(), 1);
        let twice = again.render();
        assert_eq!(text, twice);
    }

    #[test]
    fn a_stage_named_sessions_does_not_steal_the_session_table() {
        let text = "---\ntracker: projeto\nnome: P\ncriado: 2026-12-01\n---\n\n# P\n\n## Etapas\n\n- [ ] Sessões\n\n## Caderno\n\n### Sessões\n\n| Data | Min | Nota |\n| --- | --- | --- |\n| 2027-01-01 | 30 | tabela da etapa |\n\n## Sessões\n\n| Data | Min | Nota |\n| --- | --- | --- |\n| 2027-01-02 | 60 | sessão real |\n";
        let p = Project::parse("Rotina/Projetos/P.md", text).unwrap();
        assert_eq!(p.sessions.len(), 1);
        assert_eq!(p.sessions[0].minutes, 60);
        assert!(p.stage_body("Sessões").contains("tabela da etapa"));
    }

    #[test]
    fn prose_in_an_empty_tracker_section_is_not_erased() {
        let text = "---\ntracker: projeto\nnome: P\ncriado: 2026-12-01\n---\n\n# P\n\n## Tarefas\n\nUma nota que não é tarefa.\n\n## Materiais\n\nAinda vou escolher as referências.\n";
        let mut p = Project::parse("Rotina/Projetos/P.md", text).unwrap();
        assert!(p.tasks.is_empty());
        assert!(p.materials.is_empty());
        p.add_milestone("Uma etapa");
        let out = p.render();
        assert!(out.contains("Uma nota que não é tarefa."));
        assert!(out.contains("Ainda vou escolher as referências."));
    }

    #[test]
    fn stage_body_helpers_keep_the_other_sections() {
        let mut p = Project::parse("Rotina/Projetos/Noite Clara.md", RICH).unwrap();
        assert_eq!(p.stage_body("Gravar as bases"), "A fita primeiro, o digital depois.");
        p.set_stage_body("Gravar as bases", "A fita, o digital e o vinho.");
        p.set_stage_body("Masterizar", "Um pouco de calor.");
        assert!(p.caderno.contains("### Gravar as bases\n\nA fita, o digital e o vinho."));
        assert!(p.caderno.contains("### Masterizar\n\nUm pouco de calor."));
        p.set_stage_body("Masterizar", "");
        assert!(!p.caderno.contains("### Masterizar"));
    }

    #[test]
    fn a_monthly_review_gathers_the_atelier() {
        let today = d("2026-12-03");
        let mut a = Project::new("Rotina/Projetos/A.md", "A", "Música", today);
        a.add_milestone("Mixar");
        a.add_milestone("Masterizar");
        a.add_session(today, 90, "");
        let mut b = Project::new("Rotina/Projetos/B.md", "B", "Jogos", today - Duration::days(30));
        b.stage = Stage::Paused;
        let text = review_note(&[a, b], today);
        assert!(text.starts_with("---\ntracker: revisão\ntipo: ateliê"));
        assert!(text.contains("# Ateliê — dezembro de 2026"));
        assert!(text.contains("| A | Música | Ideia | 0% | 1h30 | 03/12 |"));
        assert!(text.contains("em pausa, há 30 dias"));
        assert!(text.contains("**A** — Mixar"));
        assert!(text.contains("## O que entra no próximo mês"));
    }

    #[test]
    fn portfolio_totals_group_by_area() {
        let mut a = Project::new("Rotina/Projetos/A.md", "A", "Música", d("2026-12-01"));
        a.add_session(d("2026-12-02"), 30, "");
        let mut b = Project::new("Rotina/Projetos/B.md", "B", "Jogos", d("2026-12-01"));
        b.add_session(d("2026-12-02"), 45, "");
        let totals = minutes_by_area(&[a, b], d("2026-12-01"), d("2026-12-03"));
        assert_eq!(totals.get("Música"), Some(&30));
        assert_eq!(totals.get("Jogos"), Some(&45));
    }

    #[test]
    fn task_details_rename_and_order_round_trip() {
        let mut p = Project::new("Rotina/Projetos/Teste.md", "Teste", "Música", d("2026-12-01"));
        p.add_milestone("Primeira");
        p.add_milestone("Segunda");
        p.add_task("A", Some("Primeira"));
        p.add_task("B", None);
        p.add_task("C", Some("Primeira"));
        p.add_task("D", Some("Segunda"));
        p.set_task_details(0, "linha 1\n\nlinha 3\n- [ ] sub\n");
        assert_eq!(p.tasks[0].details, "linha 1\n\nlinha 3\n- [ ] sub");

        let text = p.render();
        assert!(text.contains("- [ ] A [etapa:: Primeira]\n    linha 1\n    \n    linha 3\n    - [ ] sub\n"));
        let mut again = Project::parse("Rotina/Projetos/Teste.md", &text).unwrap();
        assert_eq!(again.tasks[0].details, "linha 1\n\nlinha 3\n- [ ] sub");
        assert_eq!(again.tasks.len(), 4);

        again.set_task_text(0, "A renomeada");
        assert_eq!(again.tasks[0].text, "A renomeada");
        assert_eq!(again.tasks[0].details, "linha 1\n\nlinha 3\n- [ ] sub");

        // Reordering is per displayed group and carries the details with the task.
        assert!(again.can_move_task(2, -1));
        assert!(!again.can_move_task(2, 1), "D is in another stage");
        assert_eq!(again.move_task(2, -1), Some(0));
        let names: Vec<&str> = again.tasks.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(names, vec!["C", "B", "A renomeada", "D"]);
        assert_eq!(again.tasks[2].details, "linha 1\n\nlinha 3\n- [ ] sub");
        assert_eq!(again.move_task(2, 1), None);
        assert_eq!(again.move_task(1, 1), None, "only one loose task");

        let text = again.render();
        let round = Project::parse("Rotina/Projetos/Teste.md", &text).unwrap();
        assert_eq!(round.tasks, again.tasks);
        assert_eq!(round.render(), text);
    }
}
