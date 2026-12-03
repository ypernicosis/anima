//! The two forms: a habit (new or edited) and one day's record.

use super::widgets::{self, HABIT_ICONS};
use super::{Out, Tracker};
use crate::kit;
use crate::theme::{Palette, UI_SMALL};
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::tracker::model::{self, parse_value, Cadence, Entry, Habit};
use ateliet_core::tracker::projects::{self, Project, Stage};
use ateliet_core::tracker::tasks::Priority;
use chrono::NaiveDate;
use eframe::egui::{self, RichText, Sense, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CadenceKind {
    Daily,
    Days,
    Weekly,
    Monthly,
    Every,
}

impl CadenceKind {
    fn label(self) -> &'static str {
        match self {
            CadenceKind::Daily => "Todos os dias",
            CadenceKind::Days => "Dias da semana",
            CadenceKind::Weekly => "Vezes por semana",
            CadenceKind::Monthly => "Vezes por mês",
            CadenceKind::Every => "A cada N dias",
        }
    }
}

pub struct HabitEditor {
    pub editing: Option<String>,
    pub name: String,
    pub group: String,
    pub icon: String,
    pub color: String,
    pub kind: CadenceKind,
    pub days: [bool; 7],
    pub count: u32,
    pub target: f32,
    pub unit: String,
    pub step: f32,
    pub start: NaiveDate,
    pub start_text: String,
    pub description: String,
    pub error: Option<String>,
    pub first: bool,
}

impl HabitEditor {
    pub fn new(today: NaiveDate, group: Option<String>) -> HabitEditor {
        HabitEditor {
            editing: None,
            name: String::new(),
            group: group.unwrap_or_else(|| "Geral".into()),
            icon: "alvo".into(),
            color: "#6f8f6a".into(),
            kind: CadenceKind::Daily,
            days: [true; 7],
            count: 3,
            target: 1.0,
            unit: String::new(),
            step: 1.0,
            start: today,
            start_text: today.format("%Y-%m-%d").to_string(),
            description: String::new(),
            error: None,
            first: true,
        }
    }

    pub fn from_habit(h: &Habit) -> HabitEditor {
        let (kind, days, count) = match &h.cadence {
            Cadence::Daily | Cadence::Every(1) => (CadenceKind::Daily, [true; 7], 3),
            Cadence::Days(d) => {
                let mut days = [false; 7];
                for n in d {
                    if (1..=7).contains(n) {
                        days[*n as usize - 1] = true;
                    }
                }
                (CadenceKind::Days, days, 3)
            }
            Cadence::Weekly(n) => (CadenceKind::Weekly, [true; 7], *n),
            Cadence::Monthly(n) => (CadenceKind::Monthly, [true; 7], *n),
            Cadence::Every(n) => (CadenceKind::Every, [true; 7], *n),
        };
        HabitEditor {
            editing: Some(h.id.clone()),
            name: h.name.clone(),
            group: h.group.clone(),
            icon: h.icon.clone(),
            color: h.color.clone(),
            kind,
            days,
            count,
            target: h.target,
            unit: h.unit.clone(),
            step: h.step_or_default(),
            start: h.start,
            start_text: h.start.format("%Y-%m-%d").to_string(),
            description: h.description.clone(),
            error: None,
            first: false,
        }
    }

    pub fn cadence(&self) -> Cadence {
        match self.kind {
            CadenceKind::Daily => Cadence::Daily,
            CadenceKind::Days => {
                let days: Vec<u8> = self.days.iter().enumerate().filter_map(|(i, on)| on.then_some(i as u8 + 1)).collect();
                if days.is_empty() {
                    Cadence::Daily
                } else {
                    Cadence::Days(days)
                }
            }
            CadenceKind::Weekly => Cadence::Weekly(self.count.max(1)),
            CadenceKind::Monthly => Cadence::Monthly(self.count.max(1)),
            CadenceKind::Every => Cadence::Every(self.count.max(1)),
        }
    }

    pub fn valid(&self) -> bool {
        if self.name.trim().is_empty() || self.target <= 0.0 || self.step <= 0.0 {
            return false;
        }
        if self.kind == CadenceKind::Days && !self.days.iter().any(|d| *d) {
            return false;
        }
        true
    }

    pub fn start_date(&self) -> Option<NaiveDate> {
        model::parse_date(self.start_text.trim())
    }
}

pub fn habit_editor(ctx: &egui::Context, t: &mut Tracker, vault: &Vault, p: Palette, loc: &Locale, out: &mut Vec<Out>) {
    let Some(mut ed) = t.editor.take() else { return };
    crate::kit::scrim(ctx, p);
    let groups: Vec<String> = {
        let mut g: Vec<String> = t.habits.iter().map(|h| h.group.clone()).collect();
        g.sort();
        g.dedup();
        g
    };
    let mut keep = true;
    let mut save = false;
    let mut archive = false;
    let mut open_note = None;
    let title = if ed.editing.is_some() { "Editar hábito" } else { "Novo hábito" };
    let win = egui::Window::new(RichText::new(title).font(kit::bold(16.0)))
        .id(egui::Id::new("tracker-habit-editor"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(560.0)
        .frame(egui::Frame::window(&ctx.global_style()).fill(p.bg).stroke(Stroke::new(1.0_f32, p.border_strong)).corner_radius(12).inner_margin(egui::Margin::symmetric(20, 16)));
    win.show(ctx, |ui| {
        ui.set_width(520.0);
        ui.add_space(2.0);
        form_label(ui, "Nome", p);
        let name = ui.add(egui::TextEdit::singleline(&mut ed.name).hint_text("Ler, caminhar, estudar…").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 6)));
        if name.changed() {
            ed.error = None;
        }
        if ed.first {
            name.request_focus();
            ed.first = false;
        }
        ui.add_space(8.0);
        form_label(ui, "Grupo", p);
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut ed.group).desired_width(150.0).margin(egui::Margin::symmetric(9, 6)));
            for g in groups.iter().take(6) {
                if widgets::chip(ui, g, ed.group == *g, p).clicked() {
                    ed.group = g.clone();
                }
            }
            if widgets::chip(ui, "Geral", ed.group == "Geral", p).clicked() {
                ed.group = "Geral".into();
            }
        });
        ui.add_space(10.0);
        form_label(ui, "Cadência", p);
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("tracker-cadence").width(190.0).selected_text(ed.kind.label()).show_ui(ui, |ui| {
                for k in [CadenceKind::Daily, CadenceKind::Days, CadenceKind::Weekly, CadenceKind::Monthly, CadenceKind::Every] {
                    ui.selectable_value(&mut ed.kind, k, k.label());
                }
            });
            match ed.kind {
                CadenceKind::Daily => {
                    ui.label(RichText::new("um dia de cada vez").font(egui::FontId::proportional(11.5)).color(p.faint));
                }
                CadenceKind::Days => {
                    ui.label(RichText::new("nos dias").font(egui::FontId::proportional(11.5)).color(p.faint));
                    for (i, label) in ["S", "T", "Q", "Q", "S", "S", "D"].iter().enumerate() {
                        let mut on = ed.days[i];
                        if ui.toggle_value(&mut on, RichText::new(*label).font(kit::medium(11.5))).changed() {
                            ed.days[i] = on;
                        }
                    }
                }
                CadenceKind::Weekly | CadenceKind::Monthly | CadenceKind::Every => {
                    ui.add(egui::DragValue::new(&mut ed.count).range(1..=31).speed(1.0));
                    let suffix = match ed.kind {
                        CadenceKind::Weekly => "por semana",
                        CadenceKind::Monthly => "por mês",
                        _ => "dias de intervalo",
                    };
                    ui.label(RichText::new(suffix).font(egui::FontId::proportional(11.5)).color(p.faint));
                }
            }
        });
        ui.add_space(10.0);
        form_label(ui, "Meta", p);
        ui.horizontal(|ui| {
            let speed = if ed.target >= 100.0 { 5.0 } else { 0.25 };
            ui.add(egui::DragValue::new(&mut ed.target).range(0.01..=100_000.0).speed(speed).custom_formatter(|n, _| model::fmt_number(n as f32)));
            ui.label(RichText::new("por").font(egui::FontId::proportional(11.5)).color(p.faint));
            ui.add(egui::TextEdit::singleline(&mut ed.unit).hint_text("páginas, min, L…").desired_width(140.0).margin(egui::Margin::symmetric(9, 6)));
            ui.add_space(8.0);
            ui.label(RichText::new("passo").font(egui::FontId::proportional(11.5)).color(p.faint));
            let step_speed = if ed.step >= 10.0 { 1.0 } else { 0.05 };
            let max_step = ed.target.max(0.01);
            ui.add(egui::DragValue::new(&mut ed.step).range(0.01..=max_step).speed(step_speed).custom_formatter(|n, _| model::fmt_number(n as f32)));
        });
        ui.add_space(10.0);
        form_label(ui, "Começa em", p);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut ed.start_text).hint_text("AAAA-MM-DD").desired_width(130.0).margin(egui::Margin::symmetric(9, 6)));
            if let Some(d) = ed.start_date() {
                if d != ed.start {
                    ed.start = d;
                }
                ui.label(RichText::new(format!("{}", d.format("%d/%m/%Y"))).font(egui::FontId::proportional(11.0)).color(p.faint));
            } else {
                ui.label(RichText::new("data inválida").font(egui::FontId::proportional(11.0)).color(p.error));
            }
        });
        ui.add_space(10.0);
        form_label(ui, "Intenção", p);
        ui.add(egui::TextEdit::multiline(&mut ed.description).hint_text("O que conta como feito, o horário, o porquê…").desired_rows(2).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 6)));
        ui.add_space(12.0);
        form_label(ui, "Ícone", p);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for (key, label, glyph) in HABIT_ICONS {
                let selected = ed.icon == *key;
                let r = ui.add(egui::Button::new(kit::icon(glyph, 16.0).color(if selected { p.on_accent } else { p.muted })).fill(if selected { p.accent_strong } else { p.bg_secondary }).stroke(Stroke::new(1.0_f32, if selected { p.accent_strong } else { p.border })).corner_radius(8.0).min_size(egui::vec2(30.0, 30.0)));
                if r.on_hover_text(*label).clicked() {
                    ed.icon = key.to_string();
                }
            }
        });
        ui.add_space(10.0);
        form_label(ui, "Cor", p);
        ui.horizontal(|ui| {
            for c in ["#6f8f6a", "#6a8fa8", "#8a7ab8", "#b07a7a", "#b08a5a", "#5f8f88", "#7a8290", "#a06a8a", "#8a6a4a", "#5a7ab0"] {
                let col = widgets::color(c, p.accent);
                let (r, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
                ui.painter().circle_filled(r.center(), 10.0, col);
                if ed.color.eq_ignore_ascii_case(c) {
                    ui.painter().circle_stroke(r.center(), 12.0, Stroke::new(2.0_f32, p.text));
                }
                if resp.clicked() {
                    ed.color = c.to_string();
                }
                resp.on_hover_text(c);
            }
        });
        if let Some(err) = &ed.error {
            ui.add_space(8.0);
            ui.label(RichText::new(err).font(egui::FontId::proportional(11.5)).color(p.error));
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if kit::primary(ui, if ed.editing.is_some() { "Salvar" } else { "Criar hábito" }, p).clicked() {
                save = true;
            }
            if kit::button(ui, None, "Cancelar", p).clicked() {
                keep = false;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(id) = &ed.editing {
                    if kit::quiet(ui, Some(crate::icons::FILE_TEXT), "Abrir nota", p).clicked() {
                        if let Some(h) = t.habits.iter().find(|h| &h.id == id) {
                            open_note = Some(h.path.clone());
                        }
                    }
                    if kit::quiet(ui, Some(crate::icons::ARCHIVE), "Arquivar", p).clicked() {
                        archive = true;
                    }
                }
            });
        });
        let _ = loc;
    });
    if save {
        if ed.start_date().is_none() {
            ed.error = Some("A data de início precisa estar no formato AAAA-MM-DD.".into());
            t.editor = Some(ed);
            return;
        }
        t.editor = Some(ed);
        if t.save_editor(vault) {
            // closed by save_editor
        }
        return;
    }
    if archive {
        if let Some(id) = ed.editing.clone() {
            t.archive(vault, &id);
        }
        t.editor = None;
        return;
    }
    if let Some(path) = open_note {
        out.push(Out::Open(path));
        t.editor = None;
        return;
    }
    if keep {
        t.editor = Some(ed);
    }
}

pub struct EntryEditor {
    pub habit: String,
    pub date: NaiveDate,
    pub value: String,
    pub note: String,
    pub skip: bool,
    pub error: Option<String>,
}

impl EntryEditor {
    pub fn from_habit(h: &Habit, date: NaiveDate) -> EntryEditor {
        let entry = h.entries.get(&date);
        let value = entry.map(|e| e.value).unwrap_or_else(|| h.value(date));
        EntryEditor {
            habit: h.id.clone(),
            date,
            value: if value > 0.0 { model::fmt_number(value) } else { String::new() },
            note: entry.map(|e| e.note.clone()).unwrap_or_default(),
            skip: entry.is_some_and(|e| e.skip),
            error: None,
        }
    }
}

pub fn entry_editor(ctx: &egui::Context, t: &mut Tracker, vault: &Vault, p: Palette, loc: &Locale, _out: &mut Vec<Out>) {
    let Some(mut ed) = t.entry_editor.take() else { return };
    let Some(h) = t.habits.iter().find(|h| h.id == ed.habit).cloned() else { return };
    crate::kit::scrim(ctx, p);
    let mut keep = true;
    let mut apply = None;
    egui::Window::new(RichText::new("Registro").font(kit::bold(16.0)))
        .id(egui::Id::new("tracker-entry-editor"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .frame(egui::Frame::window(&ctx.global_style()).fill(p.bg).stroke(Stroke::new(1.0_f32, p.border_strong)).corner_radius(12).inner_margin(egui::Margin::symmetric(20, 16)))
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.horizontal(|ui| {
                let c = widgets::color(&h.color, p.accent);
                let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 14.0, widgets::tone(c, p, 0.25));
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, widgets::habit_icon(&h.icon), kit::icon_font(14.0), c);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&h.name).font(kit::medium(14.5)).color(p.text));
                    ui.label(RichText::new(format!("{} · {}", widgets::date_long(ed.date, loc), h.cadence.label())).font(egui::FontId::proportional(11.0)).color(p.faint));
                });
            });
            ui.add_space(14.0);
            form_label(ui, "Valor", p);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut ed.value).hint_text("0").desired_width(120.0).margin(egui::Margin::symmetric(9, 6)));
                if !h.unit.trim().is_empty() {
                    ui.label(RichText::new(&h.unit).font(egui::FontId::proportional(12.0)).color(p.muted));
                }
                ui.label(RichText::new(format!("de {}", model::fmt_number(h.target))).font(egui::FontId::proportional(11.0)).color(p.faint));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut skip = ed.skip;
                    if ui.checkbox(&mut skip, "Pular o dia").changed() {
                        ed.skip = skip;
                    }
                });
            });
            ui.add_space(8.0);
            form_label(ui, "Nota do dia", p);
            ui.add(egui::TextEdit::multiline(&mut ed.note).hint_text("O que foi feito, o que atrapalhou…").desired_rows(2).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 6)));
            if let Some(err) = &ed.error {
                ui.add_space(8.0);
                ui.label(RichText::new(err).font(egui::FontId::proportional(11.5)).color(p.error));
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if kit::primary(ui, "Salvar", p).clicked() {
                    apply = Some("save");
                }
                if kit::button(ui, None, "Cancelar", p).clicked() {
                    keep = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::quiet(ui, Some(crate::icons::TRASH_2), "Limpar o dia", p).clicked() {
                        apply = Some("clear");
                    }
                });
            });
        });
    if let Some(what) = apply {
        match what {
            "save" => {
                if ed.skip {
                    let mut entry = Entry::skip();
                    entry.note = ed.note.trim().to_string();
                    t.set_entry(vault, &ed.habit, ed.date, Some(entry));
                    t.entry_editor = None;
                    return;
                }
                let parsed = if ed.value.trim().is_empty() { None } else { parse_value(&ed.value) };
                match parsed {
                    None if ed.value.trim().is_empty() => {
                        t.set_entry(vault, &ed.habit, ed.date, None);
                        t.entry_editor = None;
                        return;
                    }
                    Some(mut e) => {
                        e.note = ed.note.trim().to_string();
                        t.set_entry(vault, &ed.habit, ed.date, Some(e));
                        t.entry_editor = None;
                        return;
                    }
                    _ => {
                        ed.error = Some("Valor inválido. Use um número, ou marque pular.".into());
                        keep = true;
                    }
                }
            }
            "clear" => {
                t.set_entry(vault, &ed.habit, ed.date, None);
                t.entry_editor = None;
                return;
            }
            _ => {}
        }
    }
    if keep {
        t.entry_editor = Some(ed);
    }
}

// ── project form ─────────────────────────────────────────────────────────────

pub struct ProjectEditor {
    pub editing: Option<String>,
    pub name: String,
    pub area: String,
    pub stage: Stage,
    pub priority: Priority,
    pub due_text: String,
    pub progress_text: String,
    pub description: String,
    pub icon: String,
    pub color: String,
    pub template: Option<String>,
    pub created: NaiveDate,
    pub error: Option<String>,
    pub first: bool,
}

impl ProjectEditor {
    pub fn new(today: NaiveDate) -> ProjectEditor {
        ProjectEditor {
            editing: None,
            name: String::new(),
            area: "Geral".into(),
            stage: Stage::Idea,
            priority: Priority::None,
            due_text: String::new(),
            progress_text: String::new(),
            description: String::new(),
            icon: "alvo".into(),
            color: projects::area_color("Geral"),
            template: None,
            created: today,
            error: None,
            first: true,
        }
    }

    pub fn from_template(today: NaiveDate, key: &str) -> ProjectEditor {
        let mut ed = ProjectEditor::new(today);
        if let Some(t) = projects::template(key) {
            ed.template = Some(t.key.to_string());
            ed.area = t.area.into();
            ed.icon = t.icon.into();
            ed.color = t.color.into();
            ed.name = t.name.into();
        }
        ed
    }

    pub fn from_project(p: &Project) -> ProjectEditor {
        ProjectEditor {
            editing: Some(p.id.clone()),
            name: p.name.clone(),
            area: p.area.clone(),
            stage: p.stage,
            priority: p.priority,
            due_text: p.due.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            progress_text: p.explicit_progress.map(model::fmt_number).unwrap_or_default(),
            description: p.description.clone(),
            icon: p.icon.clone(),
            color: p.color.clone(),
            template: None,
            created: p.created,
            error: None,
            first: false,
        }
    }

    pub fn valid(&self) -> bool {
        if self.name.trim().is_empty() {
            return false;
        }
        if !self.due_text.trim().is_empty() && model::parse_date(self.due_text.trim()).is_none() {
            return false;
        }
        if !self.progress_text.trim().is_empty() {
            if let Ok(v) = self.progress_text.trim().replace(',', ".").parse::<f32>() {
                if !(0.0..=100.0).contains(&v) {
                    return false;
                }
            } else {
                return false;
            }
        }
        true
    }

    pub fn due_date(&self) -> Option<NaiveDate> {
        model::parse_date(self.due_text.trim())
    }

    pub fn progress_value(&self) -> Option<f32> {
        let t = self.progress_text.trim().replace(',', ".");
        if t.is_empty() {
            return None;
        }
        t.parse::<f32>().ok().map(|v| v.clamp(0.0, 100.0))
    }
}

pub fn project_editor(ctx: &egui::Context, t: &mut Tracker, vault: &Vault, p: Palette, _loc: &Locale, out: &mut Vec<Out>) {
    let Some(mut ed) = t.project_editor.take() else { return };
    crate::kit::scrim(ctx, p);
    let areas: Vec<String> = {
        let mut a: Vec<String> = projects::AREAS.iter().map(|a| a.name.to_string()).collect();
        a.extend(t.projects.iter().map(|p| p.area.clone()));
        a.sort_by_key(|s| s.to_lowercase());
        a.dedup();
        a
    };
    let milestone_count = ed
        .editing
        .as_ref()
        .and_then(|id| t.project(id))
        .map(|p| p.milestones.len())
        .or_else(|| ed.template.as_deref().and_then(projects::template).map(|t| t.steps.len()))
        .unwrap_or(0);
    let template_steps: Vec<&'static str> = ed.template.as_deref().and_then(projects::template).map(|t| t.steps.to_vec()).unwrap_or_default();
    let mut keep = true;
    let mut save = false;
    let mut archive = false;
    let mut open_note = None;
    let title = if ed.editing.is_some() { "Editar projeto" } else { "Novo projeto" };
    egui::Window::new(RichText::new(title).font(kit::bold(16.0)))
        .id(egui::Id::new("tracker-project-editor"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(620.0)
        .frame(egui::Frame::window(&ctx.global_style()).fill(p.bg).stroke(Stroke::new(1.0_f32, p.border_strong)).corner_radius(12).inner_margin(egui::Margin::symmetric(20, 16)))
        .show(ctx, |ui| {
            ui.set_width(580.0);
            if ed.editing.is_none() {
                form_label(ui, "Começar de um modelo", p);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    if widgets::chip(ui, "Em branco", ed.template.is_none(), p).clicked() {
                        ed.template = None;
                        ed.name.clear();
                        ed.area = "Geral".into();
                        ed.icon = "alvo".into();
                        ed.color = projects::area_color("Geral");
                    }
                    for tpl in projects::TEMPLATES {
                        if widgets::chip(ui, tpl.name, ed.template.as_deref() == Some(tpl.key), p).clicked() {
                            let previous = ed.template.as_deref().and_then(projects::template).map(|t| t.name);
                            ed.template = Some(tpl.key.to_string());
                            ed.area = tpl.area.into();
                            ed.icon = tpl.icon.into();
                            ed.color = tpl.color.into();
                            if ed.name.trim().is_empty() || previous.is_some_and(|n| n == ed.name.as_str()) {
                                ed.name = tpl.name.into();
                            }
                        }
                    }
                });
                if !template_steps.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(template_steps.iter().map(|s| *s).collect::<Vec<_>>().join("  ·  "))
                            .font(egui::FontId::proportional(10.0))
                            .color(p.faint),
                    );
                }
                ui.add_space(10.0);
            }
            form_label(ui, "Nome", p);
            let name = ui.add(egui::TextEdit::singleline(&mut ed.name).hint_text("Noite Clara, jogo da torre, placa do sintetizador…").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 6)));
            if name.changed() {
                ed.error = None;
            }
            if ed.first {
                name.request_focus();
                ed.first = false;
            }
            ui.add_space(8.0);
            form_label(ui, "Frente", p);
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut ed.area).hint_text("Música, jogos, eletrônica…").desired_width(190.0).margin(egui::Margin::symmetric(9, 6)));
                for area in areas.iter().take(8) {
                    if widgets::chip(ui, area, ed.area == *area, p).clicked() {
                        ed.area = area.clone();
                        ed.color = projects::area_color(area);
                        ed.icon = projects::area_icon(area).to_string();
                    }
                }
            });
            ui.add_space(8.0);
            form_label(ui, "Estágio", p);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                for stage in [Stage::Idea, Stage::Exploring, Stage::Building, Stage::Polishing, Stage::Shipping, Stage::Paused, Stage::Done] {
                    if widgets::chip(ui, stage.label(), ed.stage == stage, p).clicked() {
                        ed.stage = stage;
                    }
                }
            });
            ui.add_space(8.0);
            form_label(ui, "Prioridade", p);
            ui.horizontal_wrapped(|ui| {
                for priority in [Priority::None, Priority::Low, Priority::Medium, Priority::High] {
                    if widgets::chip(ui, priority.label(), ed.priority == priority, p).clicked() {
                        ed.priority = priority;
                    }
                }
            });
            ui.add_space(8.0);
            form_label(ui, "Prazo e progresso", p);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut ed.due_text).hint_text("AAAA-MM-DD").desired_width(130.0).margin(egui::Margin::symmetric(9, 6)));
                ui.label(RichText::new("prazo").font(egui::FontId::proportional(11.0)).color(p.faint));
                if milestone_count == 0 {
                    ui.add_space(12.0);
                    ui.add(egui::TextEdit::singleline(&mut ed.progress_text).hint_text("0–100").desired_width(70.0).margin(egui::Margin::symmetric(9, 6)));
                    ui.label(RichText::new("% sem etapas").font(egui::FontId::proportional(11.0)).color(p.faint));
                } else {
                    ui.label(RichText::new(format!("{milestone_count} etapas dão o progresso sozinhas")).font(egui::FontId::proportional(11.0)).color(p.faint));
                }
            });
            ui.add_space(8.0);
            form_label(ui, "Uma frase sobre o projeto", p);
            ui.add(egui::TextEdit::multiline(&mut ed.description).hint_text("O que é, para quem, por que agora…").desired_rows(2).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 6)));
            ui.add_space(12.0);
            form_label(ui, "Ícone", p);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for (key, label, glyph) in widgets::PROJECT_ICONS {
                    let selected = ed.icon == *key;
                    let r = ui.add(egui::Button::new(kit::icon(glyph, 16.0).color(if selected { p.on_accent } else { p.muted })).fill(if selected { p.accent_strong } else { p.bg_secondary }).stroke(Stroke::new(1.0_f32, if selected { p.accent_strong } else { p.border })).corner_radius(8.0).min_size(egui::vec2(30.0, 30.0)));
                    if r.on_hover_text(*label).clicked() {
                        ed.icon = key.to_string();
                    }
                }
            });
            ui.add_space(10.0);
            form_label(ui, "Cor", p);
            ui.horizontal(|ui| {
                for c in ["#b07a7a", "#7a8fb0", "#6f9a8a", "#b08a5a", "#8a7ab8", "#6a8fa8", "#a06a8a", "#8a9a5a", "#7a8290", "#7c8f6a"] {
                    let col = widgets::color(c, p.accent);
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
                    ui.painter().circle_filled(r.center(), 10.0, col);
                    if ed.color.eq_ignore_ascii_case(c) {
                        ui.painter().circle_stroke(r.center(), 12.0, Stroke::new(2.0_f32, p.text));
                    }
                    if resp.clicked() {
                        ed.color = c.to_string();
                    }
                    resp.on_hover_text(c);
                }
            });
            if let Some(err) = &ed.error {
                ui.add_space(8.0);
                ui.label(RichText::new(err).font(egui::FontId::proportional(11.5)).color(p.error));
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if kit::primary(ui, if ed.editing.is_some() { "Salvar" } else { "Criar projeto" }, p).clicked() {
                    save = true;
                }
                if kit::button(ui, None, "Cancelar", p).clicked() {
                    keep = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(id) = &ed.editing {
                        if kit::quiet(ui, Some(crate::icons::FILE_TEXT), "Abrir nota", p).clicked() {
                            if let Some(pr) = t.project(id) {
                                open_note = Some(pr.path.clone());
                            }
                        }
                        if kit::quiet(ui, Some(crate::icons::ARCHIVE), "Arquivar", p).clicked() {
                            archive = true;
                        }
                    }
                });
            });
        });
    if save {
        if !ed.valid() {
            ed.error = Some(if ed.name.trim().is_empty() {
                "Dê um nome ao projeto.".into()
            } else if !ed.due_text.trim().is_empty() {
                "O prazo precisa estar no formato AAAA-MM-DD.".into()
            } else {
                "O progresso precisa ser um número entre 0 e 100.".into()
            });
            t.project_editor = Some(ed);
            return;
        }
        t.project_editor = Some(ed);
        t.save_project_editor(vault);
        return;
    }
    if archive {
        if let Some(id) = ed.editing.clone() {
            t.archive_project(vault, &id);
        }
        t.project_editor = None;
        return;
    }
    if let Some(path) = open_note {
        out.push(Out::Open(path));
        t.project_editor = None;
        return;
    }
    if keep {
        t.project_editor = Some(ed);
    }
}

// ── session form ─────────────────────────────────────────────────────────────

pub struct SessionEditor {
    pub project: String,
    pub date: NaiveDate,
    pub date_text: String,
    pub minutes: String,
    pub note: String,
    pub error: Option<String>,
}

impl SessionEditor {
    pub fn new(p: &Project, date: NaiveDate) -> SessionEditor {
        SessionEditor {
            project: p.id.clone(),
            date,
            date_text: date.format("%Y-%m-%d").to_string(),
            minutes: "30".into(),
            note: String::new(),
            error: None,
        }
    }
}

pub fn session_editor(ctx: &egui::Context, t: &mut Tracker, vault: &Vault, p: Palette, _loc: &Locale, _out: &mut Vec<Out>) {
    let Some(mut ed) = t.session_editor.take() else { return };
    let Some(project) = t.project(&ed.project).cloned() else { return };
    crate::kit::scrim(ctx, p);
    let mut keep = true;
    let mut apply = false;
    egui::Window::new(RichText::new("Registrar sessão").font(kit::bold(16.0)))
        .id(egui::Id::new("tracker-session-editor"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(470.0)
        .frame(egui::Frame::window(&ctx.global_style()).fill(p.bg).stroke(Stroke::new(1.0_f32, p.border_strong)).corner_radius(12).inner_margin(egui::Margin::symmetric(20, 16)))
        .show(ctx, |ui| {
            ui.set_width(430.0);
            ui.horizontal(|ui| {
                let c = widgets::color(&project.color, p.accent);
                let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 14.0, widgets::tone(c, p, 0.25));
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, widgets::project_icon(&project.icon), kit::icon_font(14.0), c);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&project.name).font(kit::medium(14.5)).color(p.text));
                    ui.label(RichText::new(format!("{} · {}", project.area, project.stage.label())).font(egui::FontId::proportional(11.0)).color(p.faint));
                });
            });
            ui.add_space(14.0);
            form_label(ui, "Tempo", p);
            ui.horizontal(|ui| {
                for m in [15u32, 25, 30, 45, 60, 90] {
                    if widgets::chip(ui, &format!("{m} min"), ed.minutes == m.to_string(), p).clicked() {
                        ed.minutes = m.to_string();
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut ed.minutes).hint_text("minutos").desired_width(90.0).margin(egui::Margin::symmetric(9, 6)));
                ui.label(RichText::new("minutos em").font(egui::FontId::proportional(11.5)).color(p.faint));
                ui.add(egui::TextEdit::singleline(&mut ed.date_text).hint_text("AAAA-MM-DD").desired_width(120.0).margin(egui::Margin::symmetric(9, 6)));
            });
            ui.add_space(8.0);
            form_label(ui, "O que avançou", p);
            ui.add(egui::TextEdit::multiline(&mut ed.note).hint_text("Mixei a ponte, refiz o layout, li a referência…").desired_rows(2).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 6)));
            if let Some(err) = &ed.error {
                ui.add_space(8.0);
                ui.label(RichText::new(err).font(egui::FontId::proportional(11.5)).color(p.error));
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if kit::primary(ui, "Registrar", p).clicked() {
                    apply = true;
                }
                if kit::button(ui, None, "Cancelar", p).clicked() {
                    keep = false;
                }
            });
        });
    if apply {
        let minutes = ed.minutes.trim().replace(',', ".").parse::<f32>().ok().map(|v| v.round().max(1.0) as u32);
        let date = model::parse_date(ed.date_text.trim());
        match (minutes, date) {
            (Some(minutes), Some(date)) => {
                let id = ed.project.clone();
                let note = ed.note.trim().to_string();
                t.add_session(vault, &id, date, minutes, &note);
                t.session_editor = None;
                return;
            }
            _ => {
                ed.error = Some("Use minutos (um número) e uma data AAAA-MM-DD.".into());
                keep = true;
            }
        }
    }
    if keep {
        t.session_editor = Some(ed);
    }
}

fn form_label(ui: &mut egui::Ui, text: &str, p: Palette) {
    ui.label(RichText::new(text).font(kit::medium(UI_SMALL)).color(p.faint));
    ui.add_space(3.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadence_kinds_round_trip() {
        for cadence in [Cadence::Daily, Cadence::Days(vec![2, 4]), Cadence::Weekly(3), Cadence::Monthly(6), Cadence::Every(4)] {
            let mut h = Habit::new("Rotina/Teste.md", "Teste", "Geral", NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
            h.cadence = cadence.clone();
            let ed = HabitEditor::from_habit(&h);
            assert_eq!(ed.cadence(), cadence);
        }
    }

    #[test]
    fn invalid_forms_are_rejected() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let mut ed = HabitEditor::new(today, None);
        assert!(!ed.valid());
        ed.name = "Ler".into();
        assert!(ed.valid());
        ed.days = [false; 7];
        ed.kind = CadenceKind::Days;
        assert!(!ed.valid());
    }

    #[test]
    fn entry_editor_reads_the_day() {
        let mut h = Habit::new("Rotina/Ler.md", "Ler", "Geral", NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        h.target = 20.0;
        h.entries.insert(NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(), Entry { value: 12.0, skip: false, note: "meio".into() });
        let ed = EntryEditor::from_habit(&h, NaiveDate::from_ymd_opt(2026, 12, 2).unwrap());
        assert_eq!(ed.value, "12");
        assert_eq!(ed.note, "meio");
    }
}
