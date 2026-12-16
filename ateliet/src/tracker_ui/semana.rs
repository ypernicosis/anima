//! The week screen: seven columns, one row per habit, and the review.

use super::widgets;
use super::{Out, Tracker};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette, UI_SMALL};
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::tracker::model::{self, week_start};
use ateliet_core::tracker::stats;
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};

pub fn ui(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, loc: &Locale, today: NaiveDate, out: &mut Vec<Out>) {
    let week = week_start(t.day);
    let end = week + Duration::days(6);
    let this_week = week == week_start(today);

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(widgets::week_label(week, loc)).font(kit::bold(22.0)).color(p.text));
            ui.add_space(2.0);
            ui.label(RichText::new(format!("Semana {} · {}", week.iso_week().week(), if this_week { "a semana em curso" } else { "uma semana para revisar" })).font(FontId::proportional(11.5)).color(p.muted));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::button(ui, Some(icons::PEN_LINE), "Escrever revisão", p).clicked() {
                if let Some(path) = t.write_review(vault, week) {
                    out.push(Out::Rescan);
                    out.push(Out::Open(path));
                }
            }
            if !this_week {
                if widgets::chip(ui, "Esta semana", false, p).clicked() {
                    t.day = today;
                }
            }
            if kit::icon_button(ui, icons::ARROW_RIGHT, "Próxima semana", false, p).clicked() {
                t.day += Duration::days(7);
            }
            if kit::icon_button(ui, icons::ARROW_LEFT, "Semana anterior", false, p).clicked() {
                t.day -= Duration::days(7);
            }
        });
    });
    ui.add_space(16.0);

    let ids = t.filtered_habits();
    if ids.is_empty() {
        egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(22, 24)).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(kit::icon(icons::CALENDAR_RANGE, 26.0).color(p.faint));
                ui.add_space(8.0);
                ui.label(RichText::new("A semana ainda está vazia").font(kit::medium(15.0)).color(p.text));
                ui.add_space(3.0);
                ui.label(RichText::new("Crie um hábito para começar a preencher a grade.").font(FontId::proportional(11.5)).color(p.muted));
                ui.add_space(12.0);
                if kit::primary(ui, "Novo hábito", p).clicked() {
                    t.new_habit(today);
                }
            });
        });
        return;
    }

    let width = ui.available_width();
    let label_w = 230.0f32.min(width * 0.36);
    let day_w = ((width - label_w) / 7.0).max(36.0);
    let head_h = 42.0;
    let header = ui.allocate_exact_size(egui::vec2(width, head_h), Sense::hover());
    let painter = ui.painter_at(header.0);
    for i in 0..7 {
        let day = week + Duration::days(i);
        let x = header.0.left() + label_w + day_w * i as f32;
        let r = egui::Rect::from_min_size(egui::pos2(x, header.0.top()), egui::vec2(day_w, head_h));
        let is_today = day == today;
        if is_today {
            painter.rect_filled(r.shrink2(egui::vec2(4.0, 2.0)), 7.0, p.accent_soft);
        }
        let name = widgets::weekday_name(day.weekday(), loc);
        painter.text(egui::pos2(r.center().x, r.top() + 10.0), Align2::CENTER_CENTER, name, kit::medium(10.0), if is_today { p.accent_strong } else { p.muted });
        painter.text(egui::pos2(r.center().x, r.top() + 27.0), Align2::CENTER_CENTER, day.day().to_string(), kit::bold(14.0), if is_today { p.text } else { p.muted });
        let resp = ui.interact(r, ui.scope_id().with(("week-head", day.num_days_from_ce())), Sense::click());
        if resp.clicked() {
            t.day = day;
            t.tab = super::Tab::Today;
        }
        if resp.hovered() {
            painter.rect_stroke(r.shrink2(egui::vec2(4.0, 2.0)), 7.0, Stroke::new(1.0_f32, p.border_strong), egui::StrokeKind::Inside);
        }
    }
    painter.text(egui::pos2(header.0.left() + 4.0, header.0.center().y), Align2::LEFT_CENTER, "Hábito", kit::medium(UI_SMALL), p.faint);

    let row_h = 48.0;
    for id in &ids {
        let Some(h) = t.habit(id).cloned() else { continue };
        let c = widgets::color(&h.color, p.accent);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, row_h), Sense::hover());
        let painter = ui.painter_at(rect);
        if resp.hovered() {
            painter.rect_filled(rect, 7.0, p.bg_hover);
        }
        let (current, _) = stats::streaks(&h, today);
        let icon_center = egui::pos2(rect.left() + 15.0, rect.center().y);
        painter.circle_filled(icon_center, 11.0, widgets::tone(c, p, 0.2));
        painter.text(icon_center, Align2::CENTER_CENTER, widgets::habit_icon(&h.icon), kit::icon_font(11.0), c);
        let name_color = if h.archived { p.faint } else { p.text };
        let g = painter.layout(h.name.clone(), kit::medium(12.5), name_color, (label_w - 64.0).max(60.0));
        painter.galley(egui::pos2(rect.left() + 32.0, rect.center().y - g.size().y / 2.0 - 5.0), g, name_color);
        let cap = if h.cadence.is_weekly() {
            let (d, q) = h.week_progress(week);
            format!("{} · {d}/{q} nesta semana", h.cadence.short())
        } else if h.cadence.is_monthly() {
            let (d, q) = h.month_progress(week);
            format!("{} · {d}/{q} neste mês", h.cadence.short())
        } else {
            format!("{} · {} seguidos", h.cadence.short(), current)
        };
        let g = painter.layout(cap, FontId::proportional(9.5), p.faint, (label_w - 64.0).max(60.0));
        painter.galley(egui::pos2(rect.left() + 32.0, rect.center().y + 5.0), g, p.faint);
        for i in 0..7 {
            let day = week + Duration::days(i);
            let x = rect.left() + label_w + day_w * i as f32;
            let cell = egui::Rect::from_center_size(egui::pos2(x + day_w / 2.0, rect.center().y), egui::vec2((day_w - 10.0).min(38.0), 30.0));
            let due = h.cadence.due_on(day, h.start);
            let done = h.done(day);
            let skip = h.skipped(day);
            let prog = h.progress(day);
            let future = day > today;
            let fill = if done {
                c
            } else if skip {
                mix(p.bg, c, 0.10)
            } else if prog > 0.0 {
                mix(p.bg, c, 0.15 + 0.45 * prog)
            } else if due {
                if day == today { p.accent_soft } else { p.bg_active }
            } else {
                mix(p.bg, p.border, 0.35)
            };
            painter.rect_filled(cell, 6.0, if future && !done { fill.gamma_multiply(0.65) } else { fill });
            if day == today {
                painter.rect_stroke(cell, 6.0, Stroke::new(1.0_f32, p.accent_strong), egui::StrokeKind::Inside);
            }
            if done {
                painter.text(cell.center(), Align2::CENTER_CENTER, icons::CHECK, kit::icon_font(13.0), if crate::theme::contrast(c, Color32::WHITE) > 2.5 { Color32::WHITE } else { Color32::from_rgb(18, 18, 18) });
            } else if skip {
                painter.circle_filled(cell.center(), 2.0, c);
            } else if h.target > 1.0 && h.value(day) > 0.0 {
                painter.text(cell.center(), Align2::CENTER_CENTER, model::fmt_number(h.value(day)), kit::medium(9.5), p.text);
            } else if due {
                painter.circle_stroke(cell.center(), 3.0, Stroke::new(1.0_f32, p.faint));
            }
            let resp = ui.interact(cell.shrink(2.0), ui.scope_id().with(("week-cell", &h.id, day.num_days_from_ce())), Sense::click());
            if resp.clicked() {
                t.toggle(vault, id, day);
            }
            if resp.secondary_clicked() {
                t.entry_editor = Some(super::editor::EntryEditor::from_habit(&h, day));
            }
            if resp.hovered() {
                painter.rect_stroke(cell, 6.0, Stroke::new(1.0_f32, mix(c, p.text, 0.3)), egui::StrokeKind::Inside);
                let state = if done { "feito" } else if skip { "pulado" } else if h.value(day) > 0.0 { "parcial" } else if due { "pendente" } else { "fora da cadência" };
                resp.clone().on_hover_text(format!("{} · {} · {}", day.format("%d/%m"), state, widgets::value_label(h.value(day), h.target, &h.unit)));
            }
        }
    }

    ui.add_space(14.0);
    let mut done_n = 0;
    let mut expected = 0;
    for id in &ids {
        if let Some(h) = t.habit(id) {
            let (d, e) = stats::week_summary(h, week);
            done_n += d;
            expected += e;
        }
    }
    let pct = if expected == 0 { 0.0 } else { (done_n as f32 / expected as f32).min(1.0) };
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(18, 14)).show(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::ring(ui, 62.0, pct, 6.0, p.accent_strong, p.bg_active, &format!("{}%", (pct * 100.0).round() as u32), "");
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(if expected == 0 { "Semana sem metas".to_string() } else { format!("{done_n} de {expected} registros") }).font(kit::medium(15.0)).color(p.text));
                ui.add_space(2.0);
                ui.label(RichText::new(format!("{} a {} · a revisão reúne os números e abre espaço para escrever.", week.format("%d/%m"), end.format("%d/%m"))).font(FontId::proportional(11.0)).color(p.muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::button(ui, Some(icons::DOWNLOAD), "Exportar CSV", p).clicked() {
                    match t.export_csv(vault) {
                        Ok(path) => {
                            t.notice = Some((format!("Histórico em {path}."), std::time::Instant::now()));
                            out.push(Out::Rescan);
                        }
                        Err(e) => t.notice = Some((format!("Não foi possível exportar: {e}"), std::time::Instant::now())),
                    }
                }
            });
        });
    });
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        legend(ui, p.accent_strong, "feito", p);
        legend(ui, mix(p.bg, p.accent_strong, 0.45), "parcial", p);
        legend(ui, p.bg_active, "pendente", p);
        legend(ui, mix(p.bg, p.border, 0.5), "fora da cadência", p);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 2.0, p.accent_strong);
            ui.label(RichText::new("pulado").font(FontId::proportional(10.5)).color(p.faint));
        });
    });
}

fn legend(ui: &mut egui::Ui, color: Color32, text: &str, p: Palette) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, color);
        ui.label(RichText::new(text).font(FontId::proportional(10.5)).color(p.faint));
    });
}
