//! The habit: what it is, how often it is due, and the log of what was done.
//!
//! One habit is one markdown note. Its frontmatter says what it is (name,
//! cadence, target, colour, icon) and a table under `## Registros` holds the
//! days. Everything the Ateliet does not write is kept as it was, so the note
//! stays readable (and editable) in Obsidian.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use regex::Regex;
use std::collections::BTreeMap;

/// Where new habits go when the tracker creates them.
pub const FOLDER: &str = "Rotina";
pub const HABIT_KIND: &str = "hábito";
pub const REVIEW_KIND: &str = "revisão";

/// How often a habit is due.
///
/// `Days` lists ISO weekdays (Monday = 1). `Weekly` and `Monthly` are quotas:
/// any day counts, and the period is complete once the quota is met.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cadence {
    Daily,
    Days(Vec<u8>),
    Weekly(u32),
    Monthly(u32),
    Every(u32),
}

impl Default for Cadence {
    fn default() -> Self {
        Cadence::Daily
    }
}

impl Cadence {
    pub fn parse(text: &str) -> Cadence {
        let s = text.trim().to_lowercase();
        let s = s.replace('–', "-").replace('—', "-");
        if s.is_empty() || matches!(s.as_str(), "diaria" | "diária" | "daily" | "todo dia" | "todos os dias" | "diario" | "diário") {
            return Cadence::Daily;
        }
        if matches!(s.as_str(), "dias-uteis" | "dias úteis" | "dias uteis" | "weekdays" | "uteis") {
            return Cadence::Days(vec![1, 2, 3, 4, 5]);
        }
        if matches!(s.as_str(), "fim-de-semana" | "fins de semana" | "weekends" | "fim de semana") {
            return Cadence::Days(vec![6, 7]);
        }
        if let Some(rest) = s.strip_prefix("dias:") {
            let days = parse_days(rest);
            if !days.is_empty() {
                return Cadence::Days(days);
            }
        }
        if let Some(rest) = s.strip_prefix("semanal:").or_else(|| s.strip_prefix("semana:")) {
            if let Ok(n) = rest.trim().parse::<u32>() {
                return Cadence::Weekly(n.max(1));
            }
        }
        if let Some(rest) = s.strip_prefix("mensal:").or_else(|| s.strip_prefix("mes:")) {
            if let Ok(n) = rest.trim().parse::<u32>() {
                return Cadence::Monthly(n.max(1));
            }
        }
        if let Some(rest) = s.strip_prefix("intervalo:").or_else(|| s.strip_prefix("cada:")) {
            if let Ok(n) = rest.trim().parse::<u32>() {
                return Cadence::Every(n.max(1));
            }
        }
        // a bare list of weekdays: `1,3,5` or `seg,qua,sex`
        let days = parse_days(&s);
        if days.len() > 1 || (days.len() == 1 && s.chars().all(|c| c.is_ascii_digit() || c == ',')) {
            return Cadence::Days(days);
        }
        // "3x por semana", "3 vezes por semana"
        if let Some(n) = leading_number(&s) {
            if s.contains("semana") || s.contains("week") {
                return Cadence::Weekly(n.max(1));
            }
            if s.contains("mes") || s.contains("mês") || s.contains("month") {
                return Cadence::Monthly(n.max(1));
            }
            if s.contains("dia") || s.contains("day") {
                return Cadence::Every(n.max(1));
            }
        }
        Cadence::Daily
    }

    /// The field written in the frontmatter (`diaria`, `dias:1,3,5`…).
    pub fn field(&self) -> String {
        match self {
            Cadence::Daily => "diaria".into(),
            Cadence::Days(d) => format!("dias:{}", d.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(",")),
            Cadence::Weekly(n) => format!("semanal:{n}"),
            Cadence::Monthly(n) => format!("mensal:{n}"),
            Cadence::Every(n) => format!("intervalo:{n}"),
        }
    }

    /// "Todos os dias", "Seg, Qua e Sex", "3x por semana"…
    pub fn label(&self) -> String {
        match self {
            Cadence::Daily => "Todos os dias".into(),
            Cadence::Days(d) if d.len() == 7 => "Todos os dias".into(),
            Cadence::Days(d) if d == &vec![1, 2, 3, 4, 5] => "Dias úteis".into(),
            Cadence::Days(d) if d == &vec![6, 7] => "Fins de semana".into(),
            Cadence::Days(d) => {
                let names = ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"];
                let mut out: Vec<&str> = d.iter().filter_map(|&n| names.get((n as usize).saturating_sub(1)).copied()).collect();
                match out.len() {
                    0 => "Nenhum dia".into(),
                    1 => out.remove(0).into(),
                    2 => format!("{} e {}", out[0], out[1]),
                    _ => {
                        let last = out.pop().unwrap();
                        format!("{} e {last}", out.join(", "))
                    }
                }
            }
            Cadence::Weekly(1) => "1x por semana".into(),
            Cadence::Weekly(n) => format!("{n}x por semana"),
            Cadence::Monthly(1) => "1x por mês".into(),
            Cadence::Monthly(n) => format!("{n}x por mês"),
            Cadence::Every(1) => "Todos os dias".into(),
            Cadence::Every(2) => "A cada 2 dias".into(),
            Cadence::Every(n) => format!("A cada {n} dias"),
        }
    }

    pub fn short(&self) -> String {
        match self {
            Cadence::Daily => "diário".into(),
            Cadence::Days(d) => {
                let names = ["S", "T", "Q", "Q", "S", "S", "D"];
                d.iter().filter_map(|&n| names.get((n as usize).saturating_sub(1)).copied()).collect::<Vec<_>>().join(" ")
            }
            Cadence::Weekly(n) => format!("{n}/sem"),
            Cadence::Monthly(n) => format!("{n}/mês"),
            Cadence::Every(n) => format!("cada {n}d"),
        }
    }

    /// Is the habit due on this date? Quotas are due any day (the progress is
    /// measured in the period, not the day).
    pub fn due_on(&self, date: NaiveDate, start: NaiveDate) -> bool {
        match self {
            Cadence::Daily => true,
            Cadence::Days(days) => days.contains(&(date.weekday().number_from_monday() as u8)),
            Cadence::Weekly(_) | Cadence::Monthly(_) => true,
            Cadence::Every(n) => {
                if date < start {
                    return false;
                }
                let n = (*n).max(1) as i64;
                (date - start).num_days().rem_euclid(n) == 0
            }
        }
    }

    /// Whether the cadence is measured in weeks or months instead of days.
    pub fn quota(&self) -> Option<u32> {
        match self {
            Cadence::Weekly(n) | Cadence::Monthly(n) => Some(*n),
            _ => None,
        }
    }

    pub fn is_weekly(&self) -> bool {
        matches!(self, Cadence::Weekly(_))
    }

    pub fn is_monthly(&self) -> bool {
        matches!(self, Cadence::Monthly(_))
    }
}

fn leading_number(s: &str) -> Option<u32> {
    let mut digits = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if !digits.is_empty() {
            break;
        }
    }
    digits.parse().ok()
}

fn parse_days(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for part in s.split([',', ' ', ';', '|']).map(str::trim).filter(|p| !p.is_empty()) {
        let n = if let Ok(n) = part.parse::<u8>() {
            n
        } else {
            match part.trim_end_matches('.') {
                "seg" | "segunda" | "segunda-feira" | "monday" | "mon" => 1,
                "ter" | "terca" | "terça" | "terca-feira" | "terça-feira" | "tuesday" | "tue" | "tues" => 2,
                "qua" | "quarta" | "quarta-feira" | "wednesday" | "wed" => 3,
                "qui" | "quinta" | "quinta-feira" | "thursday" | "thu" | "thur" | "thurs" => 4,
                "sex" | "sexta" | "sexta-feira" | "friday" | "fri" => 5,
                "sab" | "sáb" | "sabado" | "sábado" | "saturday" | "sat" => 6,
                "dom" | "domingo" | "sunday" | "sun" => 7,
                _ => continue,
            }
        };
        if (1..=7).contains(&n) && !out.contains(&n) {
            out.push(n);
        }
    }
    out.sort_unstable();
    out
}

/// One day's record. `skip` is an explicit "not today": it neither counts nor
/// breaks the streak.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Entry {
    pub value: f32,
    pub skip: bool,
    pub note: String,
}

impl Entry {
    pub fn done(target: f32) -> Entry {
        Entry { value: target, skip: false, note: String::new() }
    }
    pub fn skip() -> Entry {
        Entry { value: 0.0, skip: true, note: String::new() }
    }
}

/// A habit note, parsed.
#[derive(Clone, Debug)]
pub struct Habit {
    pub path: String,
    pub id: String,
    pub name: String,
    pub group: String,
    pub color: String,
    pub icon: String,
    pub cadence: Cadence,
    pub target: f32,
    pub unit: String,
    /// How much one tap of `+` adds (and one tap of `-` removes).
    pub step: f32,
    pub start: NaiveDate,
    pub archived: bool,
    pub description: String,
    pub entries: BTreeMap<NaiveDate, Entry>,
    /// The note as last read or written. Edits change only the tracker's keys
    /// and the log table, preserving the rest.
    pub source: String,
}

impl Habit {
    /// Parse a note. `None` when it is not a habit note.
    pub fn parse(path: impl Into<String>, text: &str) -> Option<Habit> {
        let path = path.into();
        let yaml = frontmatter_yaml(text)?;
        let map: serde_yaml::Value = serde_yaml::from_str(yaml).ok()?;
        let map = map.as_mapping()?;
        let kind = fm_str(map, &["tracker", "tipo", "kind"]).unwrap_or_default();
        let kind = normalize(&kind);
        if !matches!(kind.as_str(), "habito" | "hábito" | "habit") {
            return None;
        }
        let name = fm_str(map, &["nome", "name", "titulo", "title"]).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
            let base = path.rsplit('/').next().unwrap_or(&path);
            base.strip_suffix(".md").unwrap_or(base).to_string()
        });
        let id = fm_str(map, &["id", "identificador"]).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| slug(&name));
        let group = fm_str(map, &["grupo", "group", "categoria", "category"]).unwrap_or_else(|| "Geral".into());
        let color = fm_str(map, &["cor", "color"]).unwrap_or_else(|| "#6f8f6a".into());
        let icon = fm_str(map, &["icone", "ícone", "icon"]).unwrap_or_else(|| "alvo".into());
        let cadence = Cadence::parse(&fm_str(map, &["cadencia", "cadência", "cadence", "frequencia", "frequência"]).unwrap_or_default());
        let target = fm_f32(map, &["meta", "target", "objetivo"]).unwrap_or(1.0).max(0.01);
        let unit = fm_str(map, &["unidade", "unit"]).unwrap_or_default();
        let step = fm_f32(map, &["passo", "step", "incremento"]).unwrap_or_else(|| default_step(target, &unit)).clamp(0.01, target.max(0.01));
        let start = fm_date(map, &["inicio", "início", "start", "comeco", "começo"]).unwrap_or_else(|| {
            let date = path.rsplit('/').next().and_then(|n| crate::datefmt::parse_iso(n)).map(|d| d.date());
            date.unwrap_or_else(|| crate::datefmt::today().date())
        });
        let archived = fm_bool(map, &["arquivado", "archived", "pausado", "paused"]).unwrap_or(false);
        let description = fm_str(map, &["descricao", "descrição", "description", "nota"]).unwrap_or_default();
        let entries = parse_entries(text);
        Some(Habit { path, id, name, group, color, icon, cadence, target, unit, step, start, archived, description, entries, source: text.to_string() })
    }

    /// A brand-new habit note, ready to write.
    pub fn new(path: impl Into<String>, name: &str, group: &str, today: NaiveDate) -> Habit {
        let name = name.trim().to_string();
        let id = {
            let s = slug(&name);
            if s.is_empty() { "habito".to_string() } else { s }
        };
        let habit = Habit {
            path: path.into(),
            id,
            name: name.clone(),
            group: if group.trim().is_empty() { "Geral".into() } else { group.trim().to_string() },
            color: "#6f8f6a".into(),
            icon: "alvo".into(),
            cadence: Cadence::Daily,
            target: 1.0,
            unit: String::new(),
            step: 1.0,
            start: today,
            archived: false,
            description: String::new(),
            entries: BTreeMap::new(),
            source: String::new(),
        };
        let mut h = habit;
        h.source = h.render();
        h
    }

    pub fn value(&self, date: NaiveDate) -> f32 {
        self.entries.get(&date).map(|e| if e.skip { 0.0 } else { e.value }).unwrap_or(0.0)
    }

    pub fn skipped(&self, date: NaiveDate) -> bool {
        self.entries.get(&date).is_some_and(|e| e.skip)
    }

    pub fn done(&self, date: NaiveDate) -> bool {
        self.entries.get(&date).is_some_and(|e| !e.skip && e.value + 0.0001 >= self.target)
    }

    pub fn progress(&self, date: NaiveDate) -> f32 {
        if self.target <= 0.0 {
            return if self.done(date) { 1.0 } else { 0.0 };
        }
        (self.value(date) / self.target).clamp(0.0, 1.0)
    }

    /// Whether the quota for the period containing `date` is already met.
    /// Day-based habits are never "met" by the period; only by the day.
    pub fn period_met(&self, date: NaiveDate) -> bool {
        if self.cadence.is_weekly() {
            self.week_progress(date).0 >= self.cadence.quota().unwrap_or(1)
        } else if self.cadence.is_monthly() {
            self.month_progress(date).0 >= self.cadence.quota().unwrap_or(1)
        } else {
            false
        }
    }

    /// Done for the day as the screen shows it: the day reached the target,
    /// or a weekly/monthly quota is already complete.
    pub fn met(&self, date: NaiveDate) -> bool {
        self.done(date) || self.period_met(date)
    }

    pub fn step_or_default(&self) -> f32 {
        if self.step > 0.0 {
            self.step
        } else {
            default_step(self.target, &self.unit)
        }
    }

    /// Turn the day on or off. Done removes the record; not done fills it to
    /// the target (a quantity habit gets the whole target in one click, as
    /// habit apps do; `+`/`-` are there for partial days).
    pub fn toggle(&mut self, date: NaiveDate) {
        if self.done(date) {
            self.entries.remove(&date);
        } else if self.cadence.quota().is_some() && self.period_met(date) {
            // the week/month is already complete: the day itself may still be
            // cleared, but a new day would only inflate the count
            self.entries.remove(&date);
        } else {
            let note = self.entries.get(&date).map(|e| e.note.clone()).unwrap_or_default();
            self.entries.insert(date, Entry { value: self.target, skip: false, note });
        }
    }

    /// Add (or subtract) one step. The value never goes below zero; a zero
    /// record is removed. A skipped day becomes an ordinary day.
    pub fn bump(&mut self, date: NaiveDate, delta: f32) {
        let note = self.entries.get(&date).map(|e| e.note.clone()).unwrap_or_default();
        let old = self.value(date);
        let value = (old + delta).max(0.0);
        if value <= 0.0001 {
            self.entries.remove(&date);
        } else {
            self.entries.insert(date, Entry { value, skip: false, note });
        }
    }

    pub fn set_entry(&mut self, date: NaiveDate, entry: Option<Entry>) {
        match entry {
            Some(e) if e.skip || e.value > 0.0 || !e.note.is_empty() => {
                self.entries.insert(date, Entry { value: e.value.max(0.0), skip: e.skip, note: e.note });
            }
            _ => {
                self.entries.remove(&date);
            }
        }
    }

    /// How many days between `from` and `to` (inclusive) reached the target.
    pub fn count_done(&self, from: NaiveDate, to: NaiveDate) -> u32 {
        self.entries.iter().filter(|(d, e)| **d >= from && **d <= to && !e.skip && e.value + 0.0001 >= self.target).count() as u32
    }

    pub fn count_skips(&self, from: NaiveDate, to: NaiveDate) -> u32 {
        self.entries.iter().filter(|(d, e)| **d >= from && **d <= to && e.skip).count() as u32
    }

    /// The week quota progress: done days in the week containing `date`.
    pub fn week_progress(&self, date: NaiveDate) -> (u32, u32) {
        let start = week_start(date);
        let end = start + Duration::days(6);
        (self.count_done(start, end), self.cadence.quota().unwrap_or(7))
    }

    /// The month quota progress.
    pub fn month_progress(&self, date: NaiveDate) -> (u32, u32) {
        let start = month_start(date);
        let end = next_month(start) - Duration::days(1);
        (self.count_done(start, end), self.cadence.quota().unwrap_or(31))
    }

    /// The note with the current fields and log table.
    pub fn render(&self) -> String {
        let mut text = if self.source.trim().is_empty() { new_note_skeleton(&self.name) } else { self.source.clone() };
        let color = yaml_string(&self.color);
        let quoted = |s: &str| yaml_string(s);
        let pairs = vec![
            ("tracker", yaml_string(HABIT_KIND)),
            ("id", quoted(&self.id)),
            ("nome", quoted(&self.name)),
            ("grupo", quoted(&self.group)),
            ("cor", color),
            ("icone", quoted(&self.icon)),
            ("cadencia", yaml_string(&self.cadence.field())),
            ("meta", fmt_number(self.target)),
            ("unidade", quoted(&self.unit)),
            ("passo", fmt_number(self.step_or_default())),
            ("inicio", self.start.format("%Y-%m-%d").to_string()),
            ("arquivado", if self.archived { "true".into() } else { "false".into() }),
            ("descricao", quoted(&self.description)),
        ];
        text = set_frontmatter(&text, &pairs);
        text = set_first_heading(&text, &self.name);
        text = set_log_table(&text, &self.entries);
        text
    }
}

pub fn default_step(target: f32, unit: &str) -> f32 {
    let u = normalize(unit);
    if matches!(u.as_str(), "min" | "minuto" | "minutos" | "hora" | "horas" | "h") {
        return if target >= 60.0 { 5.0 } else { 1.0 };
    }
    if matches!(u.as_str(), "l" | "litro" | "litros") {
        return if target <= 5.0 { 0.25 } else { 100.0 };
    }
    if target <= 1.0 {
        1.0
    } else if target >= 100.0 {
        (target / 20.0).round().max(1.0)
    } else {
        (target / 4.0).round().max(1.0)
    }
}

pub fn week_start(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

pub fn month_start(date: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap_or(date)
}

pub fn next_month(date: NaiveDate) -> NaiveDate {
    if date.month() == 12 {
        NaiveDate::from_ymd_opt(date.year() + 1, 1, 1).unwrap_or(date)
    } else {
        NaiveDate::from_ymd_opt(date.year(), date.month() + 1, 1).unwrap_or(date)
    }
}

pub fn prev_month(date: NaiveDate) -> NaiveDate {
    let first = month_start(date);
    month_start(first - Duration::days(1))
}

pub fn weekday_short_pt(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Mon => "Seg",
        Weekday::Tue => "Ter",
        Weekday::Wed => "Qua",
        Weekday::Thu => "Qui",
        Weekday::Fri => "Sex",
        Weekday::Sat => "Sáb",
        Weekday::Sun => "Dom",
    }
}

pub fn weekday_letter_pt(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Mon => "S",
        Weekday::Tue => "T",
        Weekday::Wed => "Q",
        Weekday::Thu => "Q",
        Weekday::Fri => "S",
        Weekday::Sat => "S",
        Weekday::Sun => "D",
    }
}

/// "hábito" → "habito": case and accents folded for matching.
pub fn normalize(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.trim().nfd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect::<String>().to_lowercase()
}

pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in normalize(name).chars() {
        if c.is_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub fn fmt_number(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    if (v - v.round()).abs() < 0.005 {
        format!("{}", v.round() as i64)
    } else {
        let mut s = format!("{v:.2}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

/// Parse a value cell: a number (with comma), `pular`/`skip`, `feito`/`sim`.
pub fn parse_value(text: &str) -> Option<Entry> {
    let t = text.trim().trim_matches('*').trim();
    if t.is_empty() {
        return None;
    }
    let low = normalize(t);
    if matches!(low.as_str(), "pular" | "pulado" | "skip" | "skipped" | "-" | "—" | "–" | "x" | "n/a") {
        return Some(Entry::skip());
    }
    if matches!(low.as_str(), "feito" | "sim" | "yes" | "done" | "true" | "concluido" | "concluído") {
        return Some(Entry { value: 1.0, skip: false, note: String::new() });
    }
    let cleaned: String = t.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',' || *c == '-' || *c == '+').collect();
    let cleaned = cleaned.replace(',', ".");
    cleaned.parse::<f32>().ok().map(|value| Entry { value, skip: false, note: String::new() })
}

// ── frontmatter ─────────────────────────────────────────────────────────────

pub(crate) fn frontmatter_yaml(text: &str) -> Option<&str> {
    let fm = crate::syntax::frontmatter(text)?;
    Some(&text[fm.yaml])
}

fn fm_key(s: &str) -> String {
    normalize(s.trim().trim_matches('"').trim_matches('\''))
}

fn fm_get<'a>(map: &'a serde_yaml::Mapping, keys: &[&str]) -> Option<&'a serde_yaml::Value> {
    map.iter().find_map(|(k, v)| {
        let key = k.as_str()?;
        keys.iter().any(|want| fm_key(key) == fm_key(want)).then_some(v)
    })
}

pub(crate) fn fm_str(map: &serde_yaml::Mapping, keys: &[&str]) -> Option<String> {
    let v = fm_get(map, keys)?;
    match v {
        serde_yaml::Value::String(s) => Some(s.clone()),
        serde_yaml::Value::Number(n) => Some(n.to_string()),
        serde_yaml::Value::Bool(b) => Some(b.to_string()),
        serde_yaml::Value::Null => None,
        other => serde_yaml::to_string(other).ok().map(|s| s.trim().to_string()),
    }
}

pub(crate) fn fm_f32(map: &serde_yaml::Mapping, keys: &[&str]) -> Option<f32> {
    let v = fm_get(map, keys)?;
    match v {
        serde_yaml::Value::Number(n) => n.as_f64().map(|f| f as f32),
        serde_yaml::Value::String(s) => s.trim().replace(',', ".").parse().ok(),
        _ => None,
    }
}

pub(crate) fn fm_bool(map: &serde_yaml::Mapping, keys: &[&str]) -> Option<bool> {
    let v = fm_get(map, keys)?;
    match v {
        serde_yaml::Value::Bool(b) => Some(*b),
        serde_yaml::Value::String(s) => match normalize(s).as_str() {
            "true" | "sim" | "yes" | "1" | "arquivado" => Some(true),
            "false" | "nao" | "não" | "no" | "0" => Some(false),
            _ => None,
        },
        serde_yaml::Value::Number(n) => n.as_i64().map(|n| n != 0),
        _ => None,
    }
}

pub(crate) fn fm_date(map: &serde_yaml::Mapping, keys: &[&str]) -> Option<NaiveDate> {
    let v = fm_get(map, keys)?;
    let text = match v {
        serde_yaml::Value::String(s) => s.clone(),
        _ => return None,
    };
    if let Some(d) = crate::datefmt::parse_iso(text.trim()) {
        return Some(d.date());
    }
    parse_date(text.trim())
}

pub fn parse_date(text: &str) -> Option<NaiveDate> {
    let t = text.trim();
    if let Ok(d) = NaiveDate::parse_from_str(t, "%Y-%m-%d") {
        return Some(d);
    }
    if let Ok(d) = NaiveDate::parse_from_str(t, "%d/%m/%Y") {
        return Some(d);
    }
    if let Ok(d) = NaiveDate::parse_from_str(t, "%d-%m-%Y") {
        return Some(d);
    }
    None
}

/// A YAML scalar for a string. JSON's quoting is valid YAML, so names with
/// colons, quotes or hashes cannot break the frontmatter.
pub fn yaml_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Replace (or add) top-level keys of the frontmatter, keeping every other
/// line, comment and key order.
pub fn set_frontmatter(text: &str, pairs: &[(&str, String)]) -> String {
    let Some(fm) = crate::syntax::frontmatter(text) else {
        let mut out = String::from("---\n");
        for (k, v) in pairs {
            out.push_str(&format!("{k}: {v}\n"));
        }
        out.push_str("---\n\n");
        out.push_str(text.trim_start_matches('\n'));
        return out;
    };
    let mut yaml = text[fm.yaml.clone()].to_string();
    if !yaml.ends_with('\n') {
        yaml.push('\n');
    }
    for (key, value) in pairs {
        let mut out = String::new();
        let mut found = false;
        for line in yaml.lines() {
            let line_key = line.split(':').next().unwrap_or("").trim();
            if fm_key(line_key) == fm_key(key) {
                out.push_str(&format!("{key}: {value}"));
                out.push('\n');
                found = true;
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
        if !found {
            out.push_str(&format!("{key}: {value}\n"));
        }
        yaml = out;
    }
    let rest = &text[fm.block.end..];
    format!("---\n{yaml}---{rest}")
}

pub(crate) fn set_first_heading(text: &str, name: &str) -> String {
    let body_start = crate::syntax::frontmatter(text).map(|f| f.block.end).unwrap_or(0);
    let body = &text[body_start..];
    let re = Regex::new(r"(?m)^#\s+.*$").unwrap();
    if let Some(m) = re.find(body) {
        let mut out = String::new();
        out.push_str(&text[..body_start + m.start()]);
        out.push_str("# ");
        out.push_str(name);
        out.push_str(&text[body_start + m.end()..]);
        return out;
    }
    // no heading: right after the frontmatter
    let mut out = String::new();
    out.push_str(&text[..body_start]);
    if body_start > 0 && !text[..body_start].ends_with('\n') {
        out.push('\n');
    }
    out.push_str("\n# ");
    out.push_str(name);
    out.push_str("\n");
    out.push_str(body);
    out
}

fn new_note_skeleton(name: &str) -> String {
    format!("---\ntracker: {}\n---\n\n# {}\n\n## Registros\n\n", yaml_string(HABIT_KIND), name)
}

// ── the log table ───────────────────────────────────────────────────────────

fn parse_entries(text: &str) -> BTreeMap<NaiveDate, Entry> {
    let mut out = BTreeMap::new();
    let lines: Vec<&str> = text.lines().collect();
    let Some((head, end)) = log_section(&lines) else { return out };
    let mut in_table = false;
    for line in &lines[head + 1..end] {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            if in_table && !trimmed.is_empty() {
                in_table = false;
            }
            continue;
        }
        let cells = split_row(trimmed);
        if cells.len() < 2 {
            continue;
        }
        let first = cells[0].trim();
        if first.eq_ignore_ascii_case("data") || first.chars().all(|c| matches!(c, '-' | ':' | ' ')) {
            in_table = true;
            continue;
        }
        let Some(date) = parse_date(first) else { continue };
        let Some(mut entry) = parse_value(&cells[1]) else { continue };
        entry.note = cells.get(2).map(|s| s.replace("\\|", "|").trim().to_string()).unwrap_or_default();
        out.insert(date, entry);
        in_table = true;
    }
    out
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

fn table_text(entries: &BTreeMap<NaiveDate, Entry>) -> String {
    let mut out = String::from("| Data | Valor | Nota |\n| --- | --- | --- |\n");
    for (date, e) in entries.iter().rev() {
        let value = if e.skip { "pular".to_string() } else { fmt_number(e.value) };
        let note = e.note.replace('\n', " ").replace('|', "\\|");
        out.push_str(&format!("| {} | {} | {} |\n", date.format("%Y-%m-%d"), value, note));
    }
    out
}

/// Replace the table inside the `## Registros` section, or add the section
/// at the end. Text outside the table is preserved.
fn set_log_table(text: &str, entries: &BTreeMap<NaiveDate, Entry>) -> String {
    let table = table_text(entries);
    let lines: Vec<&str> = text.split('\n').collect();
    let Some((head, end)) = log_section(&lines) else {
        let mut out = text.trim_end().to_string();
        out.push_str("\n\n## Registros\n\n");
        out.push_str(&table);
        out.push('\n');
        return out;
    };
    // replace the contiguous table after the heading, if there is one
    let mut table_start = None;
    let mut table_end = None;
    for i in head + 1..end {
        let t = lines[i].trim();
        if t.starts_with('|') {
            if table_start.is_none() {
                table_start = Some(i);
            }
            table_end = Some(i + 1);
        } else if table_start.is_some() && !t.is_empty() {
            break;
        }
    }
    let mut out: Vec<String> = Vec::new();
    if let (Some(start), Some(stop)) = (table_start, table_end) {
        out.extend(lines[..start].iter().map(|s| s.to_string()));
        out.extend(table.lines().map(|s| s.to_string()));
        out.extend(lines[stop..].iter().map(|s| s.to_string()));
    } else {
        // no table yet: put it right after the heading, keeping a blank line
        out.extend(lines[..=head].iter().map(|s| s.to_string()));
        if lines.get(head).is_some_and(|l| !l.is_empty()) {
            out.push(String::new());
        }
        out.extend(table.lines().map(|s| s.to_string()));
        out.extend(lines[head + 1..].iter().map(|s| s.to_string()));
    }
    let mut text = out.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// The heading line and the end of its section (exclusive).
fn log_section(lines: &[&str]) -> Option<(usize, usize)> {
    let re = Regex::new(r"(?i)^#{2,3}\s*(registros?|hist[oó]rico|log|history|check-?ins?)\s*$").unwrap();
    let head = lines.iter().position(|l| re.is_match(l.trim()))?;
    let end = lines.iter().enumerate().skip(head + 1).find(|(_, l)| l.trim_start().starts_with("## ")).map(|(i, _)| i).unwrap_or(lines.len());
    Some((head, end))
}

/// A small CSV of every entry, for backup and for spreadsheets.
pub fn csv(habits: &[Habit]) -> String {
    fn esc(s: &str) -> String {
        format!("\"{}\"", s.replace('"', "\"\""))
    }
    let mut out = String::from("habito,grupo,data,valor,pulado,nota\n");
    for h in habits {
        for (date, e) in &h.entries {
            out.push_str(&format!(
                "{},{},{},{},{},{}\n",
                esc(&h.name),
                esc(&h.group),
                date.format("%Y-%m-%d"),
                fmt_number(e.value),
                if e.skip { "sim" } else { "nao" },
                esc(&e.note)
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    const NOTE: &str = "---\ntracker: hábito\nid: leitura\nnome: Leitura\ngrupo: Noite\ncor: \"#7c9a6d\"\nicone: livro\ncadencia: diaria\nmeta: 20\nunidade: páginas\npasso: 5\ninicio: 2026-11-01\narquivado: false\ntags: [rotina]\n---\n\n# Leitura\n\nUm comentário que não pertence ao tracker.\n\n## Registros\n\n| Data | Valor | Nota |\n| --- | --- | --- |\n| 2026-12-01 | 20 | Terminei o capítulo |\n| 2026-11-30 | 10 |  |\n| 2026-11-29 | pular | Viagem |\n";

    #[test]
    fn parses_a_habit_note() {
        let h = Habit::parse("Rotina/Leitura.md", NOTE).unwrap();
        assert_eq!(h.name, "Leitura");
        assert_eq!(h.group, "Noite");
        assert_eq!(h.cadence, Cadence::Daily);
        assert_eq!(h.target, 20.0);
        assert_eq!(h.entries.len(), 3);
        assert!(h.done(d("2026-12-01")));
        assert!(!h.done(d("2026-11-30")));
        assert!(h.skipped(d("2026-11-29")));
        assert_eq!(h.entries[&d("2026-12-01")].note, "Terminei o capítulo");
    }

    #[test]
    fn rewriting_keeps_unknown_frontmatter_and_body() {
        let mut h = Habit::parse("Rotina/Leitura.md", NOTE).unwrap();
        h.name = "Leitura longa".into();
        h.bump(d("2026-11-30"), 5.0);
        h.entries.get_mut(&d("2026-11-30")).unwrap().note = "mais cinco".into();
        let text = h.render();
        assert!(text.contains("tags: [rotina]"));
        assert!(text.contains("nome: \"Leitura longa\""));
        assert!(text.contains("# Leitura longa"));
        assert!(text.contains("Um comentário que não pertence ao tracker."));
        assert!(text.contains("| 2026-11-30 | 15 | mais cinco |"));
        let again = Habit::parse("Rotina/Leitura.md", &text).unwrap();
        assert_eq!(again.name, "Leitura longa");
        assert_eq!(again.value(d("2026-11-30")), 15.0);
    }

    #[test]
    fn render_is_stable() {
        let h = Habit::parse("Rotina/Leitura.md", NOTE).unwrap();
        let once = h.render();
        let twice = Habit::parse("Rotina/Leitura.md", &once).unwrap().render();
        assert_eq!(once, twice);
    }

    #[test]
    fn cadence_round_trips() {
        for c in [Cadence::Daily, Cadence::Days(vec![1, 3, 5]), Cadence::Weekly(3), Cadence::Monthly(8), Cadence::Every(2)] {
            assert_eq!(Cadence::parse(&c.field()), c);
        }
        assert_eq!(Cadence::parse("dias úteis"), Cadence::Days(vec![1, 2, 3, 4, 5]));
        assert_eq!(Cadence::parse("seg, qua, sex"), Cadence::Days(vec![1, 3, 5]));
        assert_eq!(Cadence::parse("3x por semana"), Cadence::Weekly(3));
        assert_eq!(Cadence::parse("a cada 2 dias"), Cadence::Every(2));
        assert_eq!(Cadence::parse("8 vezes por mês"), Cadence::Monthly(8));
        assert_eq!(Cadence::label(&Cadence::Weekly(3)), "3x por semana");
    }

    #[test]
    fn cadence_due_days() {
        let start = d("2026-11-30"); // Monday
        assert!(Cadence::Daily.due_on(d("2026-12-01"), start));
        let weekdays = Cadence::Days(vec![1, 3, 5]);
        assert!(weekdays.due_on(d("2026-12-02"), start));
        assert!(!weekdays.due_on(d("2026-12-03"), start));
        assert!(Cadence::Every(2).due_on(d("2026-12-02"), start));
        assert!(!Cadence::Every(2).due_on(d("2026-12-03"), start));
        assert!(Cadence::Weekly(3).due_on(d("2026-12-03"), start));
    }

    #[test]
    fn toggle_and_bump() {
        let mut h = Habit::parse("Rotina/Leitura.md", NOTE).unwrap();
        let day = d("2026-12-02");
        h.toggle(day);
        assert!(h.done(day));
        h.toggle(day);
        assert!(!h.done(day));
        h.bump(day, 5.0);
        assert_eq!(h.value(day), 5.0);
        h.bump(day, -10.0);
        assert_eq!(h.value(day), 0.0);
        assert!(h.entries.get(&day).is_none());
    }

    #[test]
    fn skips_are_not_done_but_are_kept() {
        let mut h = Habit::parse("Rotina/Leitura.md", NOTE).unwrap();
        let day = d("2026-12-03");
        h.set_entry(day, Some(Entry::skip()));
        assert!(h.skipped(day));
        assert!(!h.done(day));
        assert!(h.render().contains("| 2026-12-03 | pular |"));
    }

    #[test]
    fn parses_values_with_comma_and_words() {
        assert_eq!(parse_value("2,5").unwrap().value, 2.5);
        assert!(parse_value("pular").unwrap().skip);
        assert_eq!(parse_value("feito").unwrap().value, 1.0);
        assert!(parse_value("").is_none());
    }

    #[test]
    fn a_new_note_is_a_valid_habit() {
        let h = Habit::new("Rotina/Ler.md", "Ler", "Noite", d("2026-12-01"));
        let text = h.render();
        let again = Habit::parse("Rotina/Ler.md", &text).unwrap();
        assert_eq!(again.name, "Ler");
        assert_eq!(again.group, "Noite");
        assert!(again.entries.is_empty());
    }

    #[test]
    fn a_met_weekly_quota_counts_as_done_for_the_day() {
        let mut h = habit_with(Cadence::Weekly(2), "2026-11-30");
        h.entries.insert(d("2026-11-30"), Entry::done(1.0));
        h.entries.insert(d("2026-12-01"), Entry::done(1.0));
        assert!(!h.done(d("2026-12-02")));
        assert!(h.period_met(d("2026-12-02")));
        assert!(h.met(d("2026-12-02")));
        // toggling an extra day in a completed quota does not add a record
        h.toggle(d("2026-12-02"));
        assert!(!h.entries.contains_key(&d("2026-12-02")));
    }

    fn habit_with(cadence: Cadence, start: &str) -> Habit {
        let mut h = Habit::new("Rotina/Teste.md", "Teste", "Geral", d(start));
        h.cadence = cadence;
        h
    }

    #[test]
    fn csv_escapes_notes() {
        let mut h = Habit::parse("Rotina/Leitura.md", NOTE).unwrap();
        h.entries.get_mut(&d("2026-12-01")).unwrap().note = "a, \"b\"".into();
        let out = csv(&[h]);
        assert!(out.contains("\"a, \"\"b\"\"\""));
    }
}
