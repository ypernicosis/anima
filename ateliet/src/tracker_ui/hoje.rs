//! The day screen: what is due, what is done, and the one click that records.

use super::widgets::{self};
use super::{Out, Tracker};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette, UI_SMALL};
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::tracker::model::{self, Habit};
use ateliet_core::tracker::stats;
use chrono::{Duration, NaiveDate};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};

pub fn ui(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, loc: &Locale, today: NaiveDate, out: &mut Vec<Out>) {
    let day = t.day;
    let (done, total) = t.day_counts(day);
    let pct = if total == 0 { 0.0 } else { done as f32 / total as f32 };

    // header
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            let title = widgets::date_long(day, loc);
            ui.label(RichText::new(title).font(kit::bold(23.0)).color(p.text));
            ui.add_space(2.0);
            let sub = if day == today {
                format!("{} hábito{} hoje, {} feito{}", total, if total == 1 { "" } else { "s" }, done, if done == 1 { "" } else { "s" })
            } else {
                format!("{} hábito{} neste dia, {} feito{}", total, if total == 1 { "" } else { "s" }, done, if done == 1 { "" } else { "s" })
            };
            ui.label(RichText::new(sub).font(FontId::proportional(12.0)).color(p.muted));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::button(ui, Some(icons::PLUS), "Novo hábito", p).clicked() {
                t.new_habit(day);
            }
            if day != today {
                if widgets::chip(ui, "Hoje", false, p).clicked() {
                    t.day = today;
                }
            }
            if kit::icon_button(ui, icons::ARROW_RIGHT, "Próximo dia", false, p).clicked() {
                t.day = day + Duration::days(1);
            }
            if kit::icon_button(ui, icons::ARROW_LEFT, "Dia anterior", false, p).clicked() {
                t.day = day - Duration::days(1);
            }
        });
    });
    ui.add_space(16.0);

    let groups = t.day_groups(day);
    let first_pending = groups.iter().flat_map(|(_, ids)| ids.iter()).find_map(|id| {
        t.habit(id).filter(|h| !(h.met(day) || h.skipped(day))).map(|h| h.name.clone())
    });

    // progress card
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(18, 14)).show(ui, |ui| {
        let wide_card = ui.available_width() > 740.0;
        ui.horizontal(|ui| {
            widgets::ring(ui, 78.0, pct, 7.0, p.accent_strong, p.bg_active, &format!("{}%", (pct * 100.0).round() as u32), "");
            ui.add_space(18.0);
            ui.vertical(|ui| {
                let title = if total == 0 {
                    "Dia livre".to_string()
                } else if done >= total {
                    "Tudo feito por hoje".to_string()
                } else {
                    match &first_pending {
                        Some(name) => format!("Faltam {} · {name}", total - done),
                        None => format!("Faltam {}", total - done),
                    }
                };
                ui.label(RichText::new(title).font(kit::medium(16.0)).color(p.text));
                ui.add_space(2.0);
                let caption = if total == 0 {
                    "Nenhum hábito vence neste dia. As tarefas continuam na aba Tarefas.".to_string()
                } else {
                    format!("{} de {} concluídos. A sequência continua amanhã.", done, total)
                };
                ui.label(RichText::new(caption).font(FontId::proportional(11.5)).color(p.muted));
                ui.add_space(10.0);
                let (today_n, overdue, open) = t.task_counts(vault, today);
                if today_n + overdue > 0 {
                    let text = match (today_n, overdue) {
                        (0, n) => format!("{n} tarefas atrasadas"),
                        (t, 0) => format!("{t} tarefas para hoje"),
                        (t, n) => format!("{t} para hoje · {n} atrasadas"),
                    };
                    if widgets::chip(ui, &text, false, p).clicked() {
                        t.tab = super::Tab::Tasks;
                        t.task_smart = ateliet_core::tracker::tasks::Smart::Today;
                    }
                }
                // Tasks without a date for today still exist: a small counter
                // keeps them from vanishing from the day screen.
                if open > today_n + overdue {
                    let text = format!("Tarefas · {open} em aberto");
                    if widgets::chip(ui, &text, false, p).clicked() {
                        t.tab = super::Tab::Tasks;
                        t.task_smart = ateliet_core::tracker::tasks::Smart::Open;
                    }
                }
            });
            if wide_card {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let val = |d: NaiveDate| {
                        let (done, total) = t.day_counts(d);
                        (total > 0 && done >= total, total > 0, if total == 0 { 0.0 } else { done as f32 / total as f32 })
                    };
                    if let Some(d) = widgets::week_strip(ui, day, today, p.accent_strong, p, val) {
                        t.day = d;
                    }
                });
            }
        });
    });

    ui.add_space(18.0);
    // The day is not only habits: a project with a next step is the other
    // half of the cockpit.
    super::projetos::today_strip(t, ui, vault, p, today, out);
    ui.add_space(18.0);
    // The onboarding stays until the second habit exists: with one habit it
    // shows "1 de 2" and the habit list below it, instead of vanishing.
    let active = t.habits.iter().filter(|h| !h.archived).count();
    if active < 2 {
        onboarding(t, ui, vault, p, day, active);
        if active == 0 {
            return;
        }
        ui.add_space(14.0);
    }

    if groups.is_empty() {
        egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(22, 24)).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(kit::icon(icons::SUN, 26.0).color(p.faint));
                ui.add_space(8.0);
                ui.label(RichText::new("Nada vence neste dia").font(kit::medium(15.0)).color(p.text));
                ui.add_space(3.0);
                ui.label(RichText::new("Ajuste o filtro de grupo ou comece um hábito novo.").font(FontId::proportional(11.5)).color(p.muted));
                ui.add_space(12.0);
                if kit::button(ui, Some(icons::PLUS), "Novo hábito", p).clicked() {
                    t.new_habit(day);
                }
            });
        });
        return;
    }

    for (group, ids) in groups {
        let group_done = ids.iter().filter(|id| t.habits.iter().find(|h| &&h.id == id).is_some_and(|h| h.met(day) || h.skipped(day))).count();
        let group_total = ids.len();
        let collapsed = t.collapsed.contains(&group);
        ui.horizontal(|ui| {
            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::click());
            ui.painter().text(egui::pos2(r.left() + 4.0, r.center().y), Align2::LEFT_CENTER, if collapsed { icons::CHEVRON_RIGHT } else { icons::CHEVRON_DOWN }, kit::icon_font(12.0), p.faint);
            ui.painter().text(egui::pos2(r.left() + 22.0, r.center().y), Align2::LEFT_CENTER, &group, kit::medium(UI_SMALL), p.muted);
            ui.painter().text(egui::pos2(r.right() - 4.0, r.center().y), Align2::RIGHT_CENTER, format!("{group_done} de {group_total}"), FontId::proportional(10.5), p.faint);
            if resp.clicked() {
                if collapsed {
                    t.collapsed.remove(&group);
                } else {
                    t.collapsed.insert(group.clone());
                }
            }
        });
        if collapsed {
            continue;
        }
        ui.add_space(4.0);
        for id in ids {
            habit_row(t, ui, &id, day, today, vault, p, out);
            ui.add_space(6.0);
        }
        ui.add_space(8.0);
    }
}

fn onboarding(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, day: NaiveDate, active: usize) {
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(24, 22)).show(ui, |ui| {
        ui.label(kit::icon(icons::TARGET, 28.0).color(p.accent_strong));
        ui.add_space(8.0);
        let (step_text, title) = if active == 0 {
            ("passo 1 de 2 · escolha o primeiro hábito", "Comece com dois hábitos".to_string())
        } else {
            ("passo 2 de 2 · escolha o segundo hábito", "1 de 2 hábitos · crie mais um".to_string())
        };
        ui.label(RichText::new(step_text).font(kit::medium(10.5)).color(p.accent_strong));
        ui.add_space(4.0);
        ui.label(RichText::new(title).font(kit::medium(19.0)).color(p.text));
        ui.add_space(4.0);
        ui.label(RichText::new("Pequenos o bastante para caber num dia difícil. O histórico de cada um fica numa nota do cofre.").font(FontId::proportional(12.0)).color(p.muted));
        ui.add_space(18.0);
        let mut chosen: Option<usize> = None;
        ui.columns(2, |cols| {
            for (i, s) in super::SUGGESTIONS.iter().enumerate() {
                let ui = &mut cols[i % 2];
                let fill = if ui.rect_contains_pointer(ui.available_rect_before_wrap()) { p.bg_hover } else { p.bg };
                egui::Frame::new().fill(fill).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).inner_margin(egui::Margin::symmetric(14, 12)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let c = widgets::color(s.color, p.accent);
                        let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 14.0, widgets::tone(c, p, 0.22));
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, widgets::habit_icon(s.icon), kit::icon_font(14.0), c);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(s.name).font(kit::medium(13.5)).color(p.text));
                            ui.label(RichText::new(format!("{} · {}", s.group, if s.target > 1.0 { format!("{} {}", model::fmt_number(s.target), s.unit) } else { "um toque".into() })).font(FontId::proportional(10.5)).color(p.faint));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::icon_button(ui, icons::PLUS, "Adicionar à rotina", false, p).clicked() {
                                chosen = Some(i);
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
        });
        if let Some(i) = chosen {
            t.create_suggestion(vault, &super::SUGGESTIONS[i]);
        }
        ui.add_space(8.0);
        if kit::button(ui, Some(icons::PEN_LINE), "Criar do zero", p).clicked() {
            t.new_habit(day);
        }
    });
}

fn habit_row(t: &mut Tracker, ui: &mut egui::Ui, id: &str, day: NaiveDate, today: NaiveDate, vault: &Vault, p: Palette, out: &mut Vec<Out>) {
    let Some(h) = t.habit(id).cloned() else { return };
    let done = h.met(day);
    let skip = h.skipped(day);
    let c = widgets::color(&h.color, p.accent);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 68.0), Sense::hover());
    let fill = if done {
        mix(p.bg_secondary, c, if p.dark { 0.10 } else { 0.07 })
    } else if resp.hovered() {
        p.bg_hover
    } else {
        p.bg_secondary
    };
    let border = if t.selected.as_deref() == Some(id) { Stroke::new(1.5_f32, mix(p.border, c, 0.75)) } else { Stroke::new(1.0_f32, p.border) };
    ui.painter().rect_filled(rect, 10.0, fill);
    ui.painter().rect_stroke(rect, 10.0, border, egui::StrokeKind::Inside);
    let content = rect.shrink2(egui::vec2(14.0, 10.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing.x = 10.0;
    let (cr, check) = check_button(&mut child, 30.0, if done && !h.done(day) { 1.0 } else { h.progress(day) }, done, skip, c, p);
    if check.clicked() {
        t.toggle(vault, id, day);
    }
    if check.secondary_clicked() {
        t.entry_editor = Some(super::editor::EntryEditor::from_habit(&h, day));
    }
    let _ = cr;
    let (ir, irresp) = child.allocate_exact_size(egui::vec2(32.0, 32.0), Sense::click());
    child.painter().circle_filled(ir.center(), 16.0, widgets::tone(c, p, 0.18));
    child.painter().text(ir.center(), Align2::CENTER_CENTER, widgets::habit_icon(&h.icon), kit::icon_font(15.0), c);
    if irresp.clicked() {
        t.select(id);
    }

    let right_w = if h.target > 1.0 {
        if super::is_time_unit(&h.unit) { 252.0 } else { 220.0 }
    } else {
        150.0
    };
    let mid_w = (content.width() - 30.0 - 32.0 - right_w - 60.0).max(120.0);
    let mid = child.allocate_ui_with_layout(egui::vec2(mid_w, 44.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        let name_color = if done { p.muted } else { p.text };
        let name = ui.add(egui::Label::new(RichText::new(&h.name).font(kit::medium(14.0)).color(name_color)).truncate().sense(Sense::click()));
        if name.clicked() {
            t.select(id);
        }
        let mut caption = h.cadence.label();
        if h.target > 1.0 && !h.unit.trim().is_empty() {
            caption = format!("{caption} · {} {}", model::fmt_number(h.target), h.unit);
        } else if h.target > 1.0 {
            caption = format!("{caption} · {}× por dia", model::fmt_number(h.target));
        }
        if skip {
            caption = format!("pulado · {caption}");
        }
        ui.add(egui::Label::new(RichText::new(caption).font(FontId::proportional(10.5)).color(p.faint)).truncate());
    });
    mid.response.context_menu(|ui| habit_menu(t, ui, &h, day, vault, out));

    child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.menu_button(kit::icon(icons::ELLIPSIS, 15.0).color(p.muted), |ui| habit_menu(t, ui, &h, day, vault, out));
        // quantity controls or the streak badge
        if h.target > 1.0 {
            if kit::icon_button(ui, icons::PLUS, "Mais um passo", false, p).clicked() {
                t.bump(vault, id, day, 1.0);
            }
            let value = widgets::value_label(h.value(day), h.target, &h.unit);
            if kit::quiet(ui, None, &value, p).on_hover_text("Registrar um valor exato").clicked() {
                t.entry_editor = Some(super::editor::EntryEditor::from_habit(&h, day));
            }
            if kit::icon_button(ui, icons::MINUS, "Menos um passo", false, p).clicked() {
                t.bump(vault, id, day, -1.0);
            }
        } else if !done && !skip {
            ui.label(RichText::new("pendente").font(FontId::proportional(10.5)).color(p.faint));
        }
        if super::is_time_unit(&h.unit) {
            let running = t.timer_running(id);
            let glyph = if running { icons::PAUSE } else { icons::PLAY };
            if kit::icon_button(ui, glyph, if running { "Parar o cronômetro" } else { "Começar o cronômetro" }, running, p).clicked() {
                t.toggle_timer(vault, id, day);
            }
        }
        let (current, _) = stats::streaks(&h, today);
        let streak_text = if h.cadence.is_weekly() {
            let (d, q) = h.week_progress(day);
            format!("{d}/{q}")
        } else if h.cadence.is_monthly() {
            let (d, q) = h.month_progress(day);
            format!("{d}/{q}")
        } else {
            format!("{current}")
        };
        let glyph = if h.cadence.quota().is_some() { icons::CALENDAR_RANGE } else { icons::FLAME };
        let tip = if h.cadence.quota().is_some() { "Progresso no período" } else { "Dias seguidos" };
        let mut job = egui::text::LayoutJob::default();
        job.append(glyph, 0.0, egui::TextFormat { font_id: kit::icon_font(11.0), color: if current > 0 { p.accent_strong } else { p.faint }, valign: egui::Align::Center, ..Default::default() });
        job.append(&streak_text, 4.0, egui::TextFormat { font_id: kit::medium(11.0), color: if current > 0 { p.muted } else { p.faint }, valign: egui::Align::Center, ..Default::default() });
        ui.add(egui::Label::new(job).selectable(false)).on_hover_text(tip);
        if done {
            ui.label(kit::icon(icons::CHECK, 12.0).color(c));
        }
    });
    let _ = resp;
    let _ = ir;
}

fn check_button(ui: &mut egui::Ui, size: f32, frac: f32, done: bool, skip: bool, c: Color32, p: Palette) -> (egui::Rect, egui::Response) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), Sense::click());
    let painter = ui.painter_at(rect);
    let center = rect.center();
    let radius = size / 2.0 - 1.5;
    if done {
        painter.circle_filled(center, radius, c);
        painter.text(center, Align2::CENTER_CENTER, icons::CHECK, kit::icon_font(size * 0.52), if crate::theme::contrast(c, Color32::WHITE) > 2.5 { Color32::WHITE } else { Color32::from_rgb(18, 18, 18) });
    } else {
        painter.circle_stroke(center, radius, Stroke::new(1.5_f32, mix(p.border_strong, c, 0.35)));
        if skip {
            painter.circle_filled(center, 2.4, c);
        } else if frac > 0.0 {
            let steps = (32.0 * frac).max(4.0) as usize;
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * (i as f32 / steps as f32);
                pts.push(center + egui::vec2(a.cos(), a.sin()) * (radius - 1.0));
            }
            painter.add(egui::Shape::line(pts, Stroke::new(2.0_f32, c)));
        }
    }
    if resp.hovered() {
        painter.circle_stroke(center, radius + 3.0, Stroke::new(1.0_f32, mix(c, p.bg, 0.5)));
    }
    (rect, resp)
}

fn habit_menu(t: &mut Tracker, ui: &mut egui::Ui, h: &Habit, day: NaiveDate, vault: &Vault, out: &mut Vec<Out>) {
    if ui.button("Registrar valor…").clicked() {
        t.entry_editor = Some(super::editor::EntryEditor::from_habit(h, day));
        ui.close();
    }
    let skip_label = if h.skipped(day) { "Desfazer o pulo" } else { "Pular este dia" };
    if ui.button(skip_label).clicked() {
        t.skip(vault, &h.id, day);
        ui.close();
    }
    if h.entries.contains_key(&day) && ui.button("Limpar o dia").clicked() {
        t.clear_day(vault, &h.id, day);
        ui.close();
    }
    ui.separator();
    if ui.button("Editar hábito").clicked() {
        t.edit_habit(&h.id);
        ui.close();
    }
    if ui.button("Abrir a nota").clicked() {
        out.push(Out::Open(h.path.clone()));
        ui.close();
    }
    if ui.button(if h.archived { "Desarquivar" } else { "Arquivar" }).clicked() {
        t.archive(vault, &h.id);
        ui.close();
    }
}
