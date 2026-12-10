//! The habits screen: the full list, the archive and the file that holds it.

use super::widgets;
use super::{Out, Tracker};
use crate::icons;
use crate::kit;
use crate::theme::{Palette, UI_SMALL};
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::tracker::model::{self, Habit};
use ateliet_core::tracker::stats;
use chrono::NaiveDate;
use eframe::egui::{self, Align2, FontId, RichText, Sense, Stroke};

pub fn ui(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, loc: &Locale, today: NaiveDate, out: &mut Vec<Out>) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Hábitos").font(kit::bold(23.0)).color(p.text));
            ui.add_space(2.0);
            let active = t.habits.iter().filter(|h| !h.archived).count();
            let archived = t.habits.iter().filter(|h| h.archived).count();
            ui.label(RichText::new(format!("{active} ativos · {archived} arquivados · cada um é uma nota do cofre")).font(FontId::proportional(11.5)).color(p.muted));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::primary_icon(ui, icons::PLUS, "Novo hábito", p).clicked() {
                t.new_habit(today);
            }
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
    ui.add_space(16.0);

    let ids = t.filtered_habits();
    if ids.is_empty() {
        empty(t, ui, vault, p, today);
    } else {
        // grouped when no group filter is active
        let groups: Vec<(String, Vec<String>)> = {
            let mut out: Vec<(String, Vec<String>)> = Vec::new();
            for id in &ids {
                let Some(h) = t.habit(id) else { continue };
                match out.iter_mut().find(|(g, _)| g == &h.group) {
                    Some((_, list)) => list.push(id.clone()),
                    None => out.push((h.group.clone(), vec![id.clone()])),
                }
            }
            out
        };
        for (group, ids) in groups {
            let active_group = t.habits.iter().any(|h| h.group == group && !h.archived);
            if !active_group && !t.show_archived {
                continue;
            }
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), Sense::hover());
                let color = t.habits.iter().find(|h| h.group == group).map(|h| widgets::color(&h.color, p.accent)).unwrap_or(p.accent);
                ui.painter().circle_filled(r.center(), 3.0, color);
                ui.label(RichText::new(&group).font(kit::medium(UI_SMALL)).color(p.muted));
                ui.label(RichText::new(format!("{}", ids.len())).font(FontId::proportional(10.0)).color(p.faint));
            });
            ui.add_space(4.0);
            for id in ids {
                if let Some(h) = t.habit(&id).cloned() {
                    habit_card(t, ui, &h, vault, p, loc, today, out);
                    ui.add_space(6.0);
                }
            }
            ui.add_space(8.0);
        }
    }

    ui.add_space(12.0);
    crate::kit::hairline(ui, p);
    ui.add_space(14.0);
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).inner_margin(egui::Margin::symmetric(16, 14)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(kit::icon(icons::INFO, 15.0).color(p.faint));
            ui.vertical(|ui| {
                ui.label(RichText::new("Como o tracker guarda os dados").font(kit::medium(12.0)).color(p.text));
                ui.add_space(2.0);
                ui.label(RichText::new("Cada hábito é uma nota com propriedades no topo e uma tabela Registros. Nada fica num banco à parte: no Obsidian a nota abre, o histórico é legível e o Dataview pode consultá-lo.").font(FontId::proportional(10.5)).color(p.muted));
                ui.add_space(2.0);
                ui.label(RichText::new("Pular um dia não quebra a sequência. Cota (3x por semana) conta semanas, não dias.").font(FontId::proportional(10.5)).color(p.faint));
            });
        });
    });
    let _ = loc;
}

fn habit_card(t: &mut Tracker, ui: &mut egui::Ui, h: &Habit, vault: &Vault, p: Palette, loc: &Locale, today: NaiveDate, out: &mut Vec<Out>) {
    let st = stats::stats(h, today);
    let c = widgets::color(&h.color, p.accent);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), Sense::hover());
    let fill = if resp.hovered() { p.bg_hover } else { p.bg_secondary };
    ui.painter().rect_filled(rect, 10.0, fill);
    ui.painter().rect_stroke(rect, 10.0, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
    let content = rect.shrink2(egui::vec2(14.0, 9.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing.x = 10.0;
    let (ir, _) = child.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::hover());
    child.painter().circle_filled(ir.center(), 17.0, widgets::tone(c, p, 0.2));
    child.painter().text(ir.center(), Align2::CENTER_CENTER, widgets::habit_icon(&h.icon), kit::icon_font(16.0), c);
    let mid_w = (content.width() - 34.0 - 260.0).max(160.0);
    child.allocate_ui_with_layout(egui::vec2(mid_w, 44.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&h.name).font(kit::medium(13.5)).color(if h.archived { p.faint } else { p.text }));
            if h.archived {
                ui.label(RichText::new("arquivado").font(FontId::proportional(9.0)).color(p.faint));
            }
        });
        let target = if h.target > 1.0 {
            if h.unit.trim().is_empty() {
                format!("{}× por dia", model::fmt_number(h.target))
            } else {
                format!("{} {}", model::fmt_number(h.target), h.unit)
            }
        } else {
            "um toque".to_string()
        };
        let mut line = format!("{} · {}", h.cadence.label(), target);
        if !h.description.trim().is_empty() {
            line.push_str(" · ");
            line.push_str(h.description.trim());
        }
        ui.add(egui::Label::new(RichText::new(line).font(FontId::proportional(10.0)).color(p.faint)).truncate());
    });
    child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        if kit::icon_button(ui, icons::ARCHIVE, if h.archived { "Desarquivar" } else { "Arquivar" }, false, p).clicked() {
            t.archive(vault, &h.id);
        }
        if kit::icon_button(ui, icons::FILE_TEXT, "Abrir a nota", false, p).clicked() {
            out.push(Out::Open(h.path.clone()));
        }
        if kit::icon_button(ui, icons::PEN_LINE, "Editar hábito", false, p).clicked() {
            t.edit_habit(&h.id);
        }
        let mut job = egui::text::LayoutJob::default();
        job.append(icons::FLAME, 0.0, egui::TextFormat { font_id: kit::icon_font(10.0), color: if st.current > 0 { p.accent_strong } else { p.faint }, valign: egui::Align::Center, ..Default::default() });
        job.append(&format!("{}", st.current), 3.0, egui::TextFormat { font_id: kit::medium(10.5), color: p.muted, valign: egui::Align::Center, ..Default::default() });
        ui.add(egui::Label::new(job).selectable(false)).on_hover_text("Sequência atual");
        let mut job = egui::text::LayoutJob::default();
        job.append(icons::TARGET, 0.0, egui::TextFormat { font_id: kit::icon_font(10.0), color: p.faint, valign: egui::Align::Center, ..Default::default() });
        job.append(&format!("{}%", (st.consistency * 100.0).round() as u32), 3.0, egui::TextFormat { font_id: kit::medium(10.5), color: p.muted, valign: egui::Align::Center, ..Default::default() });
        ui.add(egui::Label::new(job).selectable(false)).on_hover_text(format!("Consistência em {} dias", st.consistency_days));
    });
    let _ = loc;
}

fn empty(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate) {
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(24, 24)).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.label(kit::icon(icons::TARGET, 28.0).color(p.accent_strong));
            ui.add_space(8.0);
            ui.label(RichText::new("A rotina começa com um hábito").font(kit::medium(17.0)).color(p.text));
            ui.add_space(4.0);
            ui.label(RichText::new("Dê um nome, escolha a cadência e uma meta. O resto é feito de dias.").font(FontId::proportional(11.0)).color(p.muted));
            ui.add_space(14.0);
            if kit::primary_icon(ui, icons::PLUS, "Criar o primeiro hábito", p).clicked() {
                t.new_habit(today);
            }
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for s in super::SUGGESTIONS.iter().take(4) {
                    if widgets::icon_chip(ui, widgets::habit_icon(s.icon), s.name, false, p).clicked() {
                        t.create_suggestion(vault, s);
                    }
                }
            });
        });
    });
}
