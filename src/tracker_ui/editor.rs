//! The two forms: a habit (new or edited) and one day's record.

use super::widgets::{self, HABIT_ICONS};
use super::{Out, Tracker};
use crate::kit;
use crate::theme::{Palette, UI_SMALL};
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::tracker::model::{self, parse_value, Cadence, Entry, Habit};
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
