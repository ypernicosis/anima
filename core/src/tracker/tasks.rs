//! Tasks already written in the vault, read through the Dataview index.
//!
//! Nothing is copied: a task is a line in a note, and marking it done writes
//! that line. The tracker only chooses what to show (Today, Overdue, Upcoming,
//! No date) and adds new tasks to the daily note. Dates can come from inline
//! fields (`[due:: 2026-12-01]`, the emoji-free form the tracker writes) or
//! from the emoji syntax of the Obsidian Tasks plugin, which the index
//! already understands.

use crate::dataview::index::Index;
use crate::dataview::value::Value;
use crate::tracker::model::{normalize, parse_date};
use chrono::{Duration, NaiveDate};
use once_cell::sync::Lazy;
use regex::Regex;

static EMOJI_DATE: Lazy<Regex> = Lazy::new(|| Regex::new("(\u{1F4C5}|\u{2705}|\u{2795}|\u{1F6EB}|\u{23F3})\u{FE0F}?\\s*\\d{4}-\\d{2}-\\d{2}").unwrap());
static HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^#{1,6}\s+tarefas?\s*$").unwrap());

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Priority {
    #[default]
    None,
    Low,
    Medium,
    High,
}

impl Priority {
    pub fn rank(self) -> u8 {
        match self {
            Priority::None => 0,
            Priority::Low => 1,
            Priority::Medium => 2,
            Priority::High => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Priority::None => "Sem prioridade",
            Priority::Low => "Baixa",
            Priority::Medium => "Média",
            Priority::High => "Alta",
        }
    }

    pub fn parse(text: &str) -> Priority {
        match normalize(text).replace(['_', ' '], "-").as_str() {
            "alta" | "alto" | "high" | "1" | "p1" | "a" | "urgente" | "importante" => Priority::High,
            "media" | "média" | "medio" | "médio" | "medium" | "2" | "p2" | "m" | "normal" => Priority::Medium,
            "baixa" | "baixo" | "low" | "3" | "p3" | "b" => Priority::Low,
            _ => Priority::None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Task {
    pub path: String,
    pub line: usize,
    /// The task text without the checkbox, date tokens or inline fields.
    pub text: String,
    pub status: char,
    pub done: bool,
    pub cancelled: bool,
    pub due: Option<NaiveDate>,
    pub scheduled: Option<NaiveDate>,
    pub start: Option<NaiveDate>,
    pub completed: Option<NaiveDate>,
    pub priority: Priority,
    pub tags: Vec<String>,
    pub section: Option<String>,
    pub indent: usize,
}

impl Task {
    /// The date the task is shown for: when it was scheduled, else its due
    /// date. The due date is still the deadline used for urgency.
    pub fn plan_date(&self) -> Option<NaiveDate> {
        self.scheduled.or(self.due)
    }

    /// The deadline, when there is one.
    pub fn deadline(&self) -> Option<NaiveDate> {
        self.due
    }

    /// The date the task is planned for, due first for labels; kept for the
    /// row caption and for sorting.
    pub fn date(&self) -> Option<NaiveDate> {
        self.due.or(self.scheduled)
    }

    pub fn is_open(&self) -> bool {
        !self.done && !self.cancelled
    }

    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        self.is_open() && (self.due.is_some_and(|d| d < today) || (self.due.is_none() && self.scheduled.is_some_and(|d| d < today)))
    }

    pub fn is_today(&self, today: NaiveDate) -> bool {
        self.is_open() && (self.due == Some(today) || self.scheduled == Some(today))
    }

    pub fn is_upcoming(&self, today: NaiveDate) -> bool {
        self.is_open()
            && (self.due.is_some_and(|d| d > today && d <= today + Duration::days(7))
                || self.scheduled.is_some_and(|d| d > today && d <= today + Duration::days(7)))
    }

    pub fn is_important(&self) -> bool {
        self.priority >= Priority::Medium || self.tags.iter().any(|t| {
            let t = normalize(t);
            t == "importante" || t.starts_with("importante/") || t == "importante!"
        })
    }

    pub fn is_urgent(&self, today: NaiveDate) -> bool {
        self.is_open() && (self.due.is_some_and(|d| d <= today + Duration::days(2)) || self.scheduled.is_some_and(|d| d <= today + Duration::days(2)))
    }

    /// The note's name, for the second line of a row.
    pub fn note_name(&self) -> &str {
        let base = self.path.rsplit('/').next().unwrap_or(&self.path);
        base.strip_suffix(".md").unwrap_or(base)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Smart {
    Today,
    Overdue,
    Upcoming,
    NoDate,
    Open,
    Done,
}

impl Smart {
    pub fn label(self) -> &'static str {
        match self {
            Smart::Today => "Hoje",
            Smart::Overdue => "Atrasadas",
            Smart::Upcoming => "Próximas",
            Smart::NoDate => "Sem data",
            Smart::Open => "Em aberto",
            Smart::Done => "Concluídas",
        }
    }

    pub fn matches(self, t: &Task, today: NaiveDate) -> bool {
        match self {
            Smart::Today => t.is_today(today) || t.is_overdue(today),
            Smart::Overdue => t.is_overdue(today),
            Smart::Upcoming => t.is_upcoming(today),
            Smart::NoDate => t.is_open() && t.date().is_none() && t.start.is_none(),
            Smart::Open => t.is_open(),
            Smart::Done => t.done || t.cancelled,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bucket {
    Overdue,
    Today,
    Tomorrow,
    Week,
    Later,
    NoDate,
    Done,
}

impl Bucket {
    pub fn label(self) -> &'static str {
        match self {
            Bucket::Overdue => "Atrasadas",
            Bucket::Today => "Hoje",
            Bucket::Tomorrow => "Amanhã",
            Bucket::Week => "Esta semana",
            Bucket::Later => "Depois",
            Bucket::NoDate => "Sem data",
            Bucket::Done => "Concluídas",
        }
    }
}

pub fn bucket(t: &Task, today: NaiveDate) -> Bucket {
    if t.done || t.cancelled {
        return Bucket::Done;
    }
    if t.is_overdue(today) {
        return Bucket::Overdue;
    }
    if t.is_today(today) {
        return Bucket::Today;
    }
    match t.plan_date() {
        None => Bucket::NoDate,
        Some(d) if d < today => Bucket::Overdue,
        Some(d) if d == today => Bucket::Today,
        Some(d) if d == today + Duration::days(1) => Bucket::Tomorrow,
        Some(d) if d <= today + Duration::days(7) => Bucket::Week,
        _ => Bucket::Later,
    }
}

/// The four quadrants of the Eisenhower matrix, from priority and date.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quadrant {
    Do,
    Schedule,
    Delegate,
    Drop,
}

impl Quadrant {
    pub fn label(self) -> &'static str {
        match self {
            Quadrant::Do => "Fazer agora",
            Quadrant::Schedule => "Agendar",
            Quadrant::Delegate => "Delegar",
            Quadrant::Drop => "Quando sobrar",
        }
    }
    pub fn caption(self) -> &'static str {
        match self {
            Quadrant::Do => "importante e urgente",
            Quadrant::Schedule => "importante, sem pressa",
            Quadrant::Delegate => "urgente, pouco importante",
            Quadrant::Drop => "sem urgência nem peso",
        }
    }
}

pub fn quadrant(t: &Task, today: NaiveDate) -> Quadrant {
    match (t.is_important(), t.is_urgent(today)) {
        (true, true) => Quadrant::Do,
        (true, false) => Quadrant::Schedule,
        (false, true) => Quadrant::Delegate,
        (false, false) => Quadrant::Drop,
    }
}

/// Every open or finished task in one note, sorted by line.
///
/// Only this note is read. The tracker deliberately does not scan the whole
/// vault: a checkbox in a reading list or a project note is not a tracker
/// task, and treating every `- [ ]` in a large vault as one produced hundreds
/// of false tasks.
pub fn collect(index: &Index, path: &str) -> Vec<Task> {
    let Some(page) = index.page(path) else { return Vec::new() };
    let mut out = Vec::new();
    for item in &page.lists {
        let Some(status) = item.status else { continue };
        let due = field_date(item, &["due", "vencimento", "prazo", "data"]);
        let scheduled = field_date(item, &["scheduled", "agendado", "agenda"]);
        let start = field_date(item, &["start", "inicio", "início", "comecar", "começar"]);
        let completed = field_date(item, &["completion", "concluido", "concluído", "done", "conclusao", "conclusão"]);
        let priority = field_priority(item);
        let text = clean_text(&item.text);
        if text.trim().is_empty() {
            continue;
        }
        let indent = indent_of(page, &item.parent);
        out.push(Task {
            path: path.to_string(),
            line: item.line,
            text,
            status,
            done: matches!(status, 'x' | 'X'),
            cancelled: status == '-',
            due,
            scheduled,
            start,
            completed,
            priority,
            tags: item.tags.iter().map(|t| t.trim_start_matches('#').to_string()).collect(),
            section: item.section.clone(),
            indent,
        });
    }
    out.sort_by(|a, b| a.line.cmp(&b.line));
    out
}

fn indent_of(page: &crate::dataview::index::Page, parent: &Option<usize>) -> usize {
    let mut depth = 0;
    let mut cur = *parent;
    let mut guard = 0;
    while let Some(i) = cur {
        if guard > 32 {
            break;
        }
        depth += 1;
        cur = page.lists.get(i).and_then(|x| x.parent);
        guard += 1;
    }
    depth
}

fn field_date(item: &crate::dataview::index::Item, keys: &[&str]) -> Option<NaiveDate> {
    let v = keys.iter().find_map(|k| item.fields.get_ci(k))?;
    date_value(v)
}

fn date_value(v: &Value) -> Option<NaiveDate> {
    match v {
        Value::Date(d) => Some(d.date()),
        Value::String(s) => {
            let s = s.trim().trim_matches('[').trim_matches(']');
            parse_date(s).or_else(|| crate::datefmt::parse_iso(s).map(|d| d.date()))
        }
        Value::Link(l) => parse_date(l.path.trim_end_matches(".md")),
        _ => None,
    }
}

fn field_priority(item: &crate::dataview::index::Item) -> Priority {
    for key in ["priority", "prioridade", "peso", "importance", "importancia", "importância"] {
        if let Some(v) = item.fields.get_ci(key) {
            if let Some(s) = v.as_str() {
                let p = Priority::parse(s);
                if p != Priority::None {
                    return p;
                }
            }
            if let Some(n) = v.as_f64() {
                return match n as i32 {
                    1 => Priority::High,
                    2 => Priority::Medium,
                    3 => Priority::Low,
                    _ => Priority::None,
                };
            }
        }
    }
    for tag in &item.tags {
        let t = normalize(tag).trim_start_matches('#').to_string();
        let tail = t.rsplit('/').next().unwrap_or(&t);
        let p = Priority::parse(tail);
        if p != Priority::None {
            return p;
        }
        if matches!(t.as_str(), "importante" | "urgente") {
            return Priority::High;
        }
    }
    Priority::None
}

/// The text as a person reads it: no checkbox, no date tokens, no metadata
/// fields. Wikilinks are kept whole.
pub fn clean_text(raw: &str) -> String {
    let without_emoji = EMOJI_DATE.replace_all(raw, " ");
    let stripped = strip_inline_fields(&without_emoji);
    // tags are shown as chips, not repeated in the sentence
    let tags = crate::syntax::find_tags(&stripped);
    let mut without_tags = String::with_capacity(stripped.len());
    let mut at = 0;
    for (range, _) in tags {
        if range.start >= at {
            without_tags.push_str(&stripped[at..range.start]);
            at = range.end;
        }
    }
    without_tags.push_str(&stripped[at.min(stripped.len())..]);
    let mut out = String::with_capacity(without_tags.len());
    let mut space = false;
    for c in without_tags.chars() {
        if c.is_whitespace() {
            if !out.is_empty() {
                space = true;
            }
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// Remove `[key:: value]` and `(key:: value)` while copying `[[links]]` and
/// ordinary parentheses/brackets unchanged.
fn strip_inline_fields(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let open = chars[i];
        if open == '[' && chars.get(i + 1) == Some(&'[') {
            // a wikilink (or an embed): copy until its closing `]]`
            let start = i;
            i += 2;
            while i < chars.len() && !(chars[i] == ']' && chars.get(i + 1) == Some(&']')) {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            out.extend(&chars[start..i]);
            continue;
        }
        if open == '[' || open == '(' {
            let close = if open == '[' { ']' } else { ')' };
            let mut depth = 0i32;
            let mut j = i;
            let mut found = None;
            while j < chars.len() {
                if chars[j] == open {
                    depth += 1;
                } else if chars[j] == close {
                    depth -= 1;
                    if depth == 0 {
                        found = Some(j);
                        break;
                    }
                }
                j += 1;
            }
            if let Some(end) = found {
                let inner: String = chars[i + 1..end].iter().collect();
                if let Some(sep) = inner.find("::") {
                    let key = inner[..sep].trim();
                    if !key.is_empty() && key.len() <= 60 && !key.contains('\n') && !key.starts_with('[') {
                        // drop the field, keep one space where it was
                        out.push(' ');
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        out.push(open);
        i += 1;
    }
    out
}

/// Put a new task under `## Tarefas` (or make the section at the end).
pub fn append_task(note: &str, text: &str, due: Option<NaiveDate>, created: Option<NaiveDate>) -> String {
    let mut task = text.trim().replace('\n', " ").replace('\r', " ");
    // a pasted bullet or checkbox becomes plain text
    while task.starts_with('-') || task.starts_with('*') || task.starts_with('+') {
        task = task[1..].trim_start().to_string();
    }
    if task.starts_with('[') && task.chars().nth(2) == Some(']') {
        task = task[3..].trim_start().to_string();
    }
    if task.is_empty() {
        return note.to_string();
    }
    let mut line = format!("- [ ] {task}");
    if let Some(d) = due {
        line.push_str(&format!(" [due:: {}]", d.format("%Y-%m-%d")));
    }
    if let Some(d) = created {
        line.push_str(&format!(" [created:: {}]", d.format("%Y-%m-%d")));
    }

    let lines: Vec<&str> = note.split('\n').collect();
    let head = lines.iter().position(|l| HEADING.is_match(l.trim()));
    if let Some(head) = head {
        let end = lines.iter().enumerate().skip(head + 1).find(|(_, l)| l.trim_start().starts_with("## ")).map(|(i, _)| i).unwrap_or(lines.len());
        let mut out: Vec<String> = lines[..end].iter().map(|s| s.to_string()).collect();
        // keep a blank line before the task if the section already has text
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push(line);
        if end < lines.len() {
            out.push(String::new());
        }
        out.extend(lines[end..].iter().map(|s| s.to_string()));
        let mut text = out.join("\n");
        if !text.ends_with('\n') {
            text.push('\n');
        }
        return text;
    }
    let mut out = note.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str("## Tarefas\n\n");
    out.push_str(&line);
    out.push('\n');
    out
}

/// A note's task section, for tests and for the empty state.
pub fn has_task_section(note: &str) -> bool {
    note.lines().any(|l| HEADING.is_match(l.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn cleans_dates_fields_and_keeps_links() {
        let raw = "Ler [[O Hobbit]] [due:: 2026-12-01] e anotar #estudo";
        assert_eq!(clean_text(raw), "Ler [[O Hobbit]] e anotar");
        assert_eq!(clean_text("Pagar conta \u{1F4C5} 2026-12-03 [priority:: alta]"), "Pagar conta");
        assert_eq!(clean_text("(ver [[Nota]]) e (due:: 2026-01-01)"), "(ver [[Nota]]) e");
        assert_eq!(clean_text("   "), "");
    }

    #[test]
    fn priority_aliases() {
        assert_eq!(Priority::parse("alta"), Priority::High);
        assert_eq!(Priority::parse("Média"), Priority::Medium);
        assert_eq!(Priority::parse("p3"), Priority::Low);
        assert_eq!(Priority::parse("nada"), Priority::None);
    }

    #[test]
    fn reads_tasks_from_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let note = "---\ntags: [pessoal]\n---\n\n## Tarefas\n\n- [ ] Ligar para Ana [due:: 2026-12-01] [priority:: alta] #pessoal\n- [ ] Comprar pão \u{1F4C5} 2026-12-03\n- [ ] Preparar a viagem [scheduled:: 2026-12-01] [due:: 2026-12-10]\n- [ ] Sem data\n- [x] Feita \u{2705} 2026-11-30\n";
        std::fs::write(dir.path().join("Hoje.md"), note).unwrap();
        let ix = Index::build(dir.path());
        let tasks = collect(&ix, "Hoje.md");
        assert_eq!(tasks.len(), 5);
        let ana = tasks.iter().find(|t| t.text == "Ligar para Ana").unwrap();
        assert_eq!(ana.due, Some(d("2026-12-01")));
        assert_eq!(ana.priority, Priority::High);
        assert!(ana.tags.contains(&"pessoal".to_string()));
        let pao = tasks.iter().find(|t| t.text == "Comprar pão").unwrap();
        assert_eq!(pao.due, Some(d("2026-12-03")));
        let done = tasks.iter().find(|t| t.text == "Feita").unwrap();
        assert!(done.done);
        assert_eq!(done.completed, Some(d("2026-11-30")));
        let today = d("2026-12-01");
        assert!(ana.is_today(today));
        assert!(pao.is_upcoming(today));
        assert!(Smart::Today.matches(ana, today));
        assert!(Smart::Upcoming.matches(pao, today));
        let travel = tasks.iter().find(|t| t.text == "Preparar a viagem").unwrap();
        assert!(travel.is_today(today));
        assert!(!travel.is_overdue(today));
        assert!(Smart::Today.matches(travel, today));
        assert!(Smart::NoDate.matches(tasks.iter().find(|t| t.text == "Sem data").unwrap(), today));
        assert!(Smart::Done.matches(done, today));
        let mut late = ana.clone();
        late.due = Some(today - Duration::days(3));
        assert!(Smart::Today.matches(&late, today));
        assert!(Smart::Overdue.matches(&late, today));
    }

    #[test]
    fn a_note_without_a_task_section_gets_one() {
        let note = "---\na: 1\n---\n\nUm texto.";
        let new = append_task(note, "Regar as plantas", Some(d("2026-12-01")), None);
        assert!(new.contains("Um texto.\n\n## Tarefas\n\n- [ ] Regar as plantas [due:: 2026-12-01]"));
        assert!(has_task_section(&new));
    }

    #[test]
    fn a_task_goes_inside_the_existing_section() {
        let note = "## Tarefas\n\n- [ ] Antiga\n\n## Notas\n\nTexto";
        let new = append_task(note, "Nova", None, None);
        let pos = new.find("- [ ] Nova").unwrap();
        let notes = new.find("## Notas").unwrap();
        assert!(pos < notes);
        assert!(new.contains("- [ ] Antiga\n\n- [ ] Nova"));
    }

    #[test]
    fn pasted_bullets_lose_their_marker() {
        let note = "";
        let new = append_task(note, "- [ ] Comprar café", None, None);
        assert!(new.contains("- [ ] Comprar café"));
        assert!(!new.contains("- [ ] - [ ]"));
    }

    #[test]
    fn buckets_and_quadrants() {
        let base = Task { path: "Hoje.md".into(), line: 1, text: "x".into(), status: ' ', done: false, cancelled: false, due: None, scheduled: None, start: None, completed: None, priority: Priority::None, tags: vec![], section: None, indent: 0 };
        let today = d("2026-12-01");
        let mut t = base.clone();
        t.due = Some(today - Duration::days(1));
        assert_eq!(bucket(&t, today), Bucket::Overdue);
        t.due = Some(today);
        assert_eq!(bucket(&t, today), Bucket::Today);
        t.due = Some(today + Duration::days(1));
        assert_eq!(bucket(&t, today), Bucket::Tomorrow);
        t.due = Some(today + Duration::days(4));
        assert_eq!(bucket(&t, today), Bucket::Week);
        t.due = None;
        assert_eq!(bucket(&t, today), Bucket::NoDate);
        t.priority = Priority::High;
        t.due = Some(today + Duration::days(10));
        assert_eq!(quadrant(&t, today), Quadrant::Schedule);
        t.due = Some(today);
        assert_eq!(quadrant(&t, today), Quadrant::Do);
    }

    #[test]
    fn only_the_chosen_note_is_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("B.md"), "- [ ] b2\n- [ ] b1\n").unwrap();
        std::fs::write(dir.path().join("A.md"), "- [ ] a\n").unwrap();
        let ix = Index::build(dir.path());
        let tasks = collect(&ix, "B.md");
        assert_eq!(tasks.len(), 2);
        assert!(tasks.iter().all(|t| t.path == "B.md"));
        assert_eq!(tasks[0].text, "b2");
        assert_eq!(tasks[1].text, "b1");
        let other = collect(&ix, "A.md");
        assert_eq!(other.len(), 1);
        assert_eq!(other[0].text, "a");
        assert!(collect(&ix, "missing.md").is_empty());
    }
}
