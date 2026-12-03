//! Projects: the works a polymath keeps in the air at once.
//!
//! A project is one markdown note. The frontmatter holds what it is and where
//! it stands; `## Etapas` is the checklist that gives progress a shape, and
//! `## Sessões` is the log of the time actually spent on it. The note stays
//! readable (and editable) in Obsidian, and the tracker only rewrites its own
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

/// One line of `## Etapas`: a checkpoint on the way to done.
#[derive(Clone, Debug, PartialEq)]
pub struct Milestone {
    pub text: String,
    pub done: bool,
}

impl Milestone {
    pub fn new(text: impl Into<String>) -> Milestone {
        Milestone { text: text.into().trim().to_string(), done: false }
    }
}

/// One line of `## Sessões`: minutes spent on a day.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub date: NaiveDate,
    pub minutes: u32,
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
    pub milestones: Vec<Milestone>,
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
        let milestones = parse_milestones(text);
        let sessions = parse_sessions(text);
        Some(Project { path, id, name, area, stage, color, icon, priority, due, created, archived, description, explicit_progress, milestones, sessions, source: text.to_string() })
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
            milestones: Vec::new(),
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

    /// Mark a milestone done and return the next one's text.
    pub fn complete_step(&mut self, index: usize) -> Option<String> {
        if let Some(m) = self.milestones.get_mut(index) {
            m.done = true;
        }
        self.next_step().map(|(_, m)| m.text.clone())
    }

    pub fn add_session(&mut self, date: NaiveDate, minutes: u32, note: &str) {
        if minutes == 0 {
            return;
        }
        self.sessions.push(Session { date, minutes, note: note.trim().to_string() });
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
        text = rewrite_section(&text, &MILESTONE_HEADING, "## Etapas", &milestone_block(&self.milestones), true);
        text = rewrite_section(&text, &SESSION_HEADING, "## Sessões", &session_block(&self.sessions), false);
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
static CHECKBOX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\s*[-*+]\s+\[( |x|X)\]\s+(.+?)\s*$").unwrap());

fn section(lines: &[&str], heading: &Regex) -> Option<(usize, usize)> {
    let head = lines.iter().position(|l| heading.is_match(l.trim()))?;
    let end = lines
        .iter()
        .enumerate()
        .skip(head + 1)
        .find(|(_, l)| l.trim_start().starts_with("## "))
        .map(|(i, _)| i)
        .unwrap_or(lines.len());
    Some((head, end))
}

fn parse_milestones(text: &str) -> Vec<Milestone> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = section(&lines, &MILESTONE_HEADING) else { return Vec::new() };
    let mut out = Vec::new();
    for line in &lines[head + 1..end] {
        if let Some(c) = CHECKBOX.captures(line) {
            out.push(Milestone { text: c[2].trim().to_string(), done: !c[1].trim().is_empty() });
        }
    }
    out
}

fn parse_sessions(text: &str) -> Vec<Session> {
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = section(&lines, &SESSION_HEADING) else { return Vec::new() };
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
        let Some(minutes) = parse_minutes(&cells[1]) else { continue };
        let note = cells.get(2).map(|s| s.replace("\\|", "|").trim().to_string()).unwrap_or_default();
        out.push(Session { date, minutes, note });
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
        out.push_str(&format!("- [{}] {}\n", if m.done { "x" } else { " " }, m.text.replace('\n', " ")));
    }
    out
}

fn session_block(sessions: &[Session]) -> String {
    let mut out = String::from("| Data | Min | Nota |\n| --- | --- | --- |\n");
    for s in sessions {
        let note = s.note.replace('\n', " ").replace('|', "\\|");
        out.push_str(&format!("| {} | {} | {} |\n", s.date.format("%Y-%m-%d"), s.minutes, note));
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
}
