//! The atelier: the portfolio board, its lenses, the project sheet and the
//! small pieces that make a project legible at a glance.
//!
//! The board is the main surface: five stages, cards that carry the next step
//! and the pulse of the work, and a drag that moves a project between stages.
//! The lens chips on top answer the questions that matter to a polymath:
//! what is moving, what stopped, what is nearly done.

use super::editor;
use super::widgets;
use super::{Out, ProjectLens, ProjectView, Tracker};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette, UI_SMALL};
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::tracker::projects::{self, Project, Stage};
use ateliet_core::tracker::tasks::Priority;
use chrono::{Datelike, NaiveDate};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};

// ── the panorama ────────────────────────────────────────────────────────────

pub fn ui(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, loc: &Locale, today: NaiveDate, out: &mut Vec<Out>) {
    header(t, ui, vault, p, today, out);
    ui.add_space(12.0);
    if t.projects.is_empty() {
        welcome(t, ui, p, today);
        return;
    }
    lenses(t, ui, p, today);
    ui.add_space(12.0);
    match t.project_view {
        ProjectView::Board if t.project_lens != ProjectLens::Archived => board(t, ui, vault, p, today, out),
        _ => list(t, ui, vault, p, today, out),
    }
    let _ = loc;
}

fn header(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
    let active = t.projects.iter().filter(|p| p.stage.is_active() && !p.archived).count();
    let total = t.projects.iter().filter(|p| !p.archived).count();
    let attention = t.projects.iter().filter(|p| p.needs_attention(today)).count();
    let areas = t.project_areas().len();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            let title = match t.project_lens {
                ProjectLens::Active => "O que está em obra",
                ProjectLens::Attention => "Para retomar",
                ProjectLens::Nearly => "Quase lá",
                ProjectLens::Paused => "Guardados",
                ProjectLens::Done => "No mundo",
                ProjectLens::All => "Tudo",
                ProjectLens::Archived => "Arquivados",
            };
            ui.label(RichText::new(title).font(kit::bold(23.0)).color(p.text));
            ui.add_space(2.0);
            let mut sub = format!("{total} projeto{} · {active} em obra · {areas} frente{}", if total == 1 { "" } else { "s" }, if areas == 1 { "" } else { "s" });
            if attention > 0 {
                sub.push_str(&format!(" · {attention} pedindo atenção"));
            }
            ui.label(RichText::new(sub).font(FontId::proportional(11.5)).color(if attention > 0 { p.accent_strong } else { p.muted }));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::primary_icon(ui, icons::PLUS, "Novo projeto", p).clicked() {
                t.new_project(today);
            }
            if !t.projects.is_empty() {
                ui.add_space(4.0);
                if kit::icon_button(ui, icons::NOTEBOOK_PEN, "Escrever a revisão do mês", false, p).clicked() {
                    if let Some(path) = t.write_project_review(vault, today) {
                        out.push(Out::Open(path));
                    }
                }
                if kit::icon_button(ui, icons::LAYOUT_LIST, "Lista (L)", t.project_view == ProjectView::List, p).clicked() {
                    t.project_view = ProjectView::List;
                }
                if kit::icon_button(ui, icons::KANBAN, "Quadro (B)", t.project_view == ProjectView::Board, p).clicked() {
                    t.project_view = ProjectView::Board;
                }
                ui.add_space(6.0);
                let search = ui.add(
                    egui::TextEdit::singleline(&mut t.project_query)
                        .hint_text("Buscar projeto…")
                        .desired_width(168.0)
                        .margin(egui::Margin::symmetric(9, 5)),
                );
                if search.changed() {
                    // the filtered lists are recomputed from the query each frame
                }
            }
        });
    });
}

fn lenses(t: &mut Tracker, ui: &mut egui::Ui, p: Palette, today: NaiveDate) {
    let counts: Vec<(ProjectLens, usize)> = [
        ProjectLens::Active,
        ProjectLens::Attention,
        ProjectLens::Nearly,
        ProjectLens::Paused,
        ProjectLens::Done,
        ProjectLens::All,
    ]
    .into_iter()
    .map(|lens| (lens, t.projects.iter().filter(|x| lens_matches(x, lens, today)).count()))
    .collect();
    let archived = t.projects.iter().filter(|x| lens_matches(x, ProjectLens::Archived, today)).count();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
        for (lens, n) in &counts {
            if *n == 0 && matches!(lens, ProjectLens::Attention | ProjectLens::Nearly | ProjectLens::Paused | ProjectLens::Done) {
                continue;
            }
            let label = format!("{}  {}", lens.label(), n);
            if widgets::icon_chip(ui, lens.icon(), &label, t.project_lens == *lens, p).clicked() {
                t.project_lens = *lens;
            }
        }
        if archived > 0 {
            let label = format!("Arquivados  {archived}");
            if widgets::icon_chip(ui, icons::ARCHIVE, &label, t.project_lens == ProjectLens::Archived, p).clicked() {
                t.project_lens = ProjectLens::Archived;
            }
        }
    });
    ui.add_space(5.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
        ui.label(RichText::new("Frentes").font(kit::medium(9.0)).color(p.faint));
        ui.add_space(2.0);
        if widgets::chip(ui, "Todas", t.project_area.is_none(), p).clicked() {
            t.project_area = None;
        }
        for (area, color, n) in t.project_areas() {
            if area_chip(ui, &area, color, n, t.project_area.as_deref() == Some(area.as_str()), p).clicked() {
                t.project_area = if t.project_area.as_deref() == Some(area.as_str()) { None } else { Some(area) };
            }
        }
    });
}

fn lens_matches(p: &Project, lens: ProjectLens, today: NaiveDate) -> bool {
    match lens {
        ProjectLens::Active => p.stage.is_active() && !p.archived,
        ProjectLens::Attention => p.needs_attention(today) && !p.archived,
        ProjectLens::Nearly => p.stage.is_active() && !p.archived && p.progress() >= 0.7,
        ProjectLens::Paused => p.stage == Stage::Paused && !p.archived,
        ProjectLens::Done => p.stage == Stage::Done && !p.archived,
        ProjectLens::All => !p.archived,
        ProjectLens::Archived => p.archived,
    }
}

// ── board ───────────────────────────────────────────────────────────────────

fn board(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
    let ids = t.filtered_projects(today);
    if ids.is_empty() {
        empty_lens(t, ui, p, today);
        return;
    }
    let stages: Vec<Stage> = match t.project_lens {
        ProjectLens::Paused => vec![Stage::Paused],
        ProjectLens::Done => vec![Stage::Done],
        ProjectLens::All => Stage::BOARD.iter().copied().chain([Stage::Paused, Stage::Done]).collect(),
        ProjectLens::Archived => vec![Stage::Done],
        _ => Stage::BOARD.to_vec(),
    };
    let n = stages.len().max(1) as f32;
    let gap = 10.0;
    let avail = ui.available_width();
    let col_w = ((avail - gap * (n - 1.0)) / n).clamp(176.0, 320.0);
    let total = col_w * n + gap * (n - 1.0);

    egui::ScrollArea::horizontal().id_salt("atelier-board").auto_shrink([false, true]).show(ui, |ui| {
        ui.set_min_width(avail.max(total));
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let mut rects: Vec<(Stage, egui::Rect)> = Vec::new();
            for stage in stages {
                let stage_ids: Vec<String> = ids
                    .iter()
                    .filter(|id| t.project(id).is_some_and(|pr| pr.stage == stage))
                    .cloned()
                    .collect();
                let col = ui.allocate_ui_with_layout(egui::vec2(col_w, 80.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(col_w);
                    column(t, ui, vault, p, today, stage, &stage_ids, out);
                    ui.min_rect()
                });
                rects.push((stage, col.inner));
            }

            // Drop and ghost share the same pointer; both are resolved after
            // the columns are laid out, so the rectangles are known.
            let pointer = ui.input(|i| i.pointer.interact_pos());
            let released = ui.input(|i| i.pointer.any_released());
            if t.project_drag.is_some() {
                if let Some(pos) = pointer {
                    t.project_drop = rects.iter().find(|(_, r)| r.contains(pos)).map(|(s, _)| *s);
                }
                if released {
                    if let (Some(drag), Some(stage)) = (t.project_drag.clone(), t.project_drop) {
                        t.move_project(vault, &drag.id, stage);
                    }
                    t.project_drag = None;
                    t.project_drop = None;
                } else {
                    ui.ctx().request_repaint();
                    if let (Some(drag), Some(pos)) = (t.project_drag.clone(), pointer) {
                        ghost(ui, t, p, &drag, pos);
                    }
                }
            } else {
                t.project_drop = None;
            }
            let _ = out;
        });
    });
}

fn column(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, stage: Stage, ids: &[String], out: &mut Vec<Out>) {
    let color = stage_color(stage, p);
    let active_drop = t.project_drop == Some(stage) && t.project_drag.is_some();
    if active_drop {
        let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), Sense::hover());
        ui.painter().rect_filled(r.expand2(egui::vec2(0.0, 2.0)), 2.0, color);
        ui.add_space(4.0);
    }
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.5, color);
        ui.label(RichText::new(stage.label()).font(kit::medium(12.0)).color(p.text));
        ui.label(RichText::new(format!("{}", ids.len())).font(FontId::proportional(10.0)).color(p.faint));
        if active_drop {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("soltar").font(FontId::proportional(9.5)).color(color));
            });
        }
    });
    if ids.is_empty() || stage.is_active() {
        ui.label(RichText::new(stage.hint()).font(FontId::proportional(9.5)).color(p.faint));
    }
    ui.add_space(7.0);
    if ids.is_empty() {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 74.0), Sense::hover());
        ui.painter().rect_filled(rect, 9.0, if active_drop { widgets::tone(color, p, 0.12) } else { mix(p.bg, p.border, 0.18) });
        if active_drop {
            ui.painter().rect_stroke(rect, 9.0, Stroke::new(1.0_f32, color), egui::StrokeKind::Inside);
        }
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Solte um projeto aqui", FontId::proportional(10.0), p.faint);
        ui.add_space(4.0);
    } else {
        for id in ids {
            card(t, ui, vault, p, today, id, out);
            ui.add_space(7.0);
        }
    }
    if stage.is_active() {
        if kit::quiet(ui, Some(icons::PLUS), "Projeto nesta etapa", p).clicked() {
            let mut ed = editor::ProjectEditor::new(today);
            ed.stage = stage;
            if let Some(area) = &t.project_area {
                ed.area = area.clone();
                ed.color = projects::area_color(area);
                ed.icon = projects::area_icon(area).to_string();
            }
            t.project_editor = Some(ed);
        }
    }
}

fn card(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, id: &str, out: &mut Vec<Out>) {
    let Some(pr) = t.project(id).cloned() else { return };
    let width = ui.available_width();
    let height = 126.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let selected = t.selected_project.as_deref() == Some(id);
    let hovered = ui.rect_contains_pointer(rect);
    let being_dragged = t.project_drag.as_ref().is_some_and(|d| d.id == id);
    let color = widgets::color(&pr.color, p.accent);
    let fill = if being_dragged {
        mix(p.bg, p.bg_secondary, 0.5)
    } else if hovered {
        p.bg_hover
    } else {
        p.bg_secondary
    };
    let border = if selected {
        Stroke::new(1.5_f32, mix(p.border, color, 0.7))
    } else if hovered {
        Stroke::new(1.0_f32, mix(p.border, p.text, 0.16))
    } else {
        Stroke::new(1.0_f32, p.border)
    };
    ui.painter().rect_filled(rect, 10.0, fill);
    ui.painter().rect_stroke(rect, 10.0, border, egui::StrokeKind::Inside);
    let spine = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 11.0), egui::vec2(3.0, rect.height() - 22.0));
    ui.painter().rect_filled(spine, 2.0, color);

    let left = rect.left() + 16.0;
    let right = rect.right() - 12.0;
    // name, area and priority
    let content = egui::Rect::from_min_max(egui::pos2(left, rect.top() + 9.0), egui::pos2(right, rect.top() + 42.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing.y = 1.0;
    child.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::hover());
        ui.painter().circle_filled(ir.center(), 12.0, widgets::tone(color, p, 0.2));
        ui.painter().text(ir.center(), Align2::CENTER_CENTER, widgets::project_icon(&pr.icon), kit::icon_font(12.5), color);
        ui.add_space(1.0);
        ui.vertical(|ui| {
            ui.add(egui::Label::new(RichText::new(&pr.name).font(kit::medium(13.0)).color(p.text)).truncate());
            let mut meta = pr.area.clone();
            if let Some(due) = due_label(&pr, today) {
                meta.push_str(" · ");
                meta.push_str(&due);
            }
            ui.add(egui::Label::new(RichText::new(meta).font(FontId::proportional(9.5)).color(p.faint)).truncate());
        });
        if pr.priority != Priority::None {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                let (dr, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                ui.painter().circle_filled(dr.center(), 3.5, priority_color(pr.priority, p));
            });
        }
    });

    // progress bar and percentage, drawn by hand so they never escape the card
    let bar = egui::Rect::from_min_size(egui::pos2(left, rect.top() + 56.0), egui::vec2((right - left - 36.0).max(20.0), 4.0));
    ui.painter().rect_filled(bar, 2.0, mix(p.bg, p.border, 0.55));
    if pr.progress() > 0.0 {
        ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * pr.progress(), 4.0)), 2.0, color);
    }
    ui.painter().text(egui::pos2(right, bar.center().y), Align2::RIGHT_CENTER, format!("{}%", pr.progress_percent()), kit::medium(9.5), p.muted);

    // next step, with the first open task of that stage when there is one
    let next = pr.next_action();
    let step = match &next {
        Some((_, m, task)) => task.map(|t| t.text.clone()).unwrap_or_else(|| m.text.clone()),
        None if pr.milestones.is_empty() => "Definir as etapas".to_string(),
        None => "Tudo cumprido".to_string(),
    };
    let has_step = next.is_some();
    ui.painter().text(egui::pos2(left, rect.top() + 74.0), Align2::LEFT_CENTER, icons::ARROW_RIGHT, kit::icon_font(9.5), if has_step { color } else { p.faint });
    let galley = ui.painter().layout(step, FontId::proportional(10.5), if has_step { p.text } else { p.faint }, (right - left - 14.0).max(20.0));
    ui.painter().galley(egui::pos2(left + 14.0, rect.top() + 68.0), galley, if has_step { p.text } else { p.faint });

    // footer: last session, total time, done milestones
    let last = match pr.last_worked() {
        Some(d) => widgets::relative(d, today),
        None => "sem sessões".into(),
    };
    let time = if pr.minutes_total() > 0 { format!("{} · {}", last, minutes_label(pr.minutes_total())) } else { last };
    ui.painter().text(egui::pos2(left, rect.bottom() - 11.0), Align2::LEFT_CENTER, time, FontId::proportional(9.0), p.faint);
    if !pr.milestones.is_empty() {
        ui.painter().text(egui::pos2(right, rect.bottom() - 11.0), Align2::RIGHT_CENTER, format!("{}/{}", pr.done_milestones(), pr.milestones.len()), FontId::proportional(9.0), p.faint);
    }

    let resp = ui.interact(rect, ui.scope_id().with(("project-card", id)), Sense::click_and_drag());
    if resp.clicked() && !resp.dragged() {
        t.open_obra(vault, id);
    }
    if resp.drag_started() {
        if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
            t.project_drag = Some(super::ProjectDrag { id: id.to_string(), offset: pos - rect.min });
        }
    }
    resp.context_menu(|ui| card_menu(t, ui, vault, p, id, out));
}

fn card_menu(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, id: &str, out: &mut Vec<Out>) {
    let Some(pr) = t.project(id).cloned() else { return };
    if kit::menu_item(ui, icons::NOTEBOOK_PEN, "Entrar na obra", p) {
        t.open_obra(vault, id);
        ui.close();
    }
    if kit::menu_item(ui, icons::PEN_LINE, "Editar projeto…", p) {
        t.edit_project(id);
        ui.close();
    }
    if kit::menu_item(ui, icons::FILE_TEXT, "Abrir nota", p) {
        out.push(Out::Open(pr.path.clone()));
        ui.close();
    }
    if kit::menu_item(ui, icons::TIMER, if t.project_timer_running(id) { "Parar o foco" } else { "Iniciar o foco" }, p) {
        t.toggle_project_timer(vault, id);
        ui.close();
    }
    if kit::menu_item(ui, icons::PLUS, "Registrar 30 min", p) {
        t.add_session(vault, id, ateliet_core::datefmt::today().date(), 30, "");
        ui.close();
    }
    ui.separator();
    ui.menu_button("Mover para", |ui| {
        for stage in [Stage::Idea, Stage::Exploring, Stage::Building, Stage::Polishing, Stage::Shipping, Stage::Paused, Stage::Done] {
            if stage == pr.stage {
                continue;
            }
            if ui.button(stage.label()).clicked() {
                t.move_project(vault, id, stage);
                ui.close();
            }
        }
    });
    if pr.stage == Stage::Paused {
        if kit::menu_item(ui, icons::PLAY, "Retomar", p) {
            t.move_project(vault, id, Stage::Building);
            ui.close();
        }
    } else if pr.stage.is_active() {
        if kit::menu_item(ui, icons::PAUSE, "Pausar", p) {
            t.move_project(vault, id, Stage::Paused);
            ui.close();
        }
    }
    if pr.stage != Stage::Done {
        if kit::menu_item(ui, icons::CHECK, "Concluir", p) {
            t.move_project(vault, id, Stage::Done);
            ui.close();
        }
    }
    ui.separator();
    if kit::menu_item(ui, icons::ARCHIVE, if pr.archived { "Desarquivar" } else { "Arquivar" }, p) {
        t.archive_project(vault, id);
        ui.close();
    }
}

fn ghost(ui: &egui::Ui, t: &Tracker, p: Palette, drag: &super::ProjectDrag, pos: egui::Pos2) {
    let Some(pr) = t.project(&drag.id) else { return };
    let color = widgets::color(&pr.color, p.accent);
    let rect = egui::Rect::from_min_size(pos - drag.offset, egui::vec2(220.0, 96.0));
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("tracker-project-ghost")));
    painter.rect_filled(rect, 10.0, p.bg);
    painter.rect_stroke(rect, 10.0, Stroke::new(1.5_f32, color), egui::StrokeKind::Inside);
    painter.rect_filled(egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 10.0), egui::vec2(3.0, rect.height() - 20.0)), 2.0, color);
    painter.text(rect.min + egui::vec2(14.0, 12.0), Align2::LEFT_TOP, &pr.name, kit::medium(12.5), p.text);
    painter.text(rect.min + egui::vec2(14.0, 34.0), Align2::LEFT_TOP, format!("{} · {}", pr.area, pr.stage.label()), FontId::proportional(10.0), p.faint);
    let bar = egui::Rect::from_min_size(rect.min + egui::vec2(14.0, 60.0), egui::vec2(rect.width() - 28.0, 4.0));
    painter.rect_filled(bar, 2.0, p.bg_active);
    painter.rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * pr.progress(), 4.0)), 2.0, color);
    let step = pr.next_action().map(|(_, m, task)| task.map(|t| t.text.clone()).unwrap_or_else(|| m.text.clone())).unwrap_or_else(|| "sem próximo passo".into());
    painter.text(rect.min + egui::vec2(14.0, 72.0), Align2::LEFT_TOP, step, FontId::proportional(10.0), p.muted);
}

// ── list ────────────────────────────────────────────────────────────────────

fn list(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
    let ids = t.filtered_projects(today);
    if ids.is_empty() {
        empty_lens(t, ui, p, today);
        return;
    }
    let w = ui.available_width();
    let area_w = 92.0;
    let stage_w = 104.0;
    let prog_w = 130.0;
    let last_w = 92.0;
    let name_w = (w - 24.0 - 28.0 - 40.0 - area_w - stage_w - prog_w - last_w).max(160.0);
    ui.horizontal(|ui| {
        ui.add_space(40.0);
        ui.allocate_ui_with_layout(egui::vec2(name_w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_width(name_w);
            ui.label(RichText::new("Projeto").font(kit::medium(9.5)).color(p.faint));
        });
        ui.allocate_ui_with_layout(egui::vec2(area_w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_width(area_w);
            ui.label(RichText::new("Frente").font(kit::medium(9.5)).color(p.faint));
        });
        ui.allocate_ui_with_layout(egui::vec2(stage_w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_width(stage_w);
            ui.label(RichText::new("Estágio").font(kit::medium(9.5)).color(p.faint));
        });
        ui.allocate_ui_with_layout(egui::vec2(prog_w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_width(prog_w);
            ui.label(RichText::new("Progresso").font(kit::medium(9.5)).color(p.faint));
        });
        ui.allocate_ui_with_layout(egui::vec2(last_w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_width(last_w);
            ui.label(RichText::new("Última sessão").font(kit::medium(9.5)).color(p.faint));
        });
    });
    ui.add_space(5.0);
    for id in ids {
        if let Some(pr) = t.project(&id).cloned() {
            list_row(t, ui, vault, p, today, &pr, name_w, area_w, stage_w, prog_w, last_w, out);
            ui.add_space(5.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn list_row(
    t: &mut Tracker,
    ui: &mut egui::Ui,
    vault: &Vault,
    p: Palette,
    today: NaiveDate,
    pr: &Project,
    name_w: f32,
    area_w: f32,
    stage_w: f32,
    prog_w: f32,
    last_w: f32,
    out: &mut Vec<Out>,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 58.0), Sense::hover());
    let selected = t.selected_project.as_deref() == Some(pr.id.as_str());
    let hovered = ui.rect_contains_pointer(rect);
    let color = widgets::color(&pr.color, p.accent);
    let fill = if selected { mix(p.bg_secondary, color, 0.08) } else if hovered { p.bg_hover } else { p.bg_secondary };
    ui.painter().rect_filled(rect, 9.0, fill);
    ui.painter().rect_stroke(rect, 9.0, Stroke::new(if selected { 1.4 } else { 1.0 }, if selected { mix(p.border, color, 0.7) } else { p.border }), egui::StrokeKind::Inside);
    let content = rect.shrink2(egui::vec2(12.0, 8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing.x = 8.0;
    let (ir, _) = child.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::hover());
    child.painter().circle_filled(ir.center(), 14.0, widgets::tone(color, p, 0.2));
    child.painter().text(ir.center(), Align2::CENTER_CENTER, widgets::project_icon(&pr.icon), kit::icon_font(13.0), color);
    child.allocate_ui_with_layout(egui::vec2(name_w, 40.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(name_w);
        ui.add(egui::Label::new(RichText::new(&pr.name).font(kit::medium(12.5)).color(p.text)).truncate());
        let step = match pr.next_action() {
            Some((_, m, task)) => task.map(|t| t.text.clone()).unwrap_or_else(|| m.text.clone()),
            None if pr.milestones.is_empty() => "Sem etapas".into(),
            None => "Tudo cumprido".into(),
        };
        ui.add(egui::Label::new(RichText::new(step).font(FontId::proportional(10.0)).color(p.faint)).truncate());
    });
    child.allocate_ui_with_layout(egui::vec2(area_w, 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(area_w);
        ui.add(egui::Label::new(RichText::new(&pr.area).font(FontId::proportional(10.0)).color(p.muted)).truncate());
    });
    child.allocate_ui_with_layout(egui::vec2(stage_w, 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(stage_w);
        let c = stage_color(pr.stage, p);
        let (r, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 2.5, c);
        ui.label(RichText::new(pr.stage.label()).font(FontId::proportional(10.0)).color(p.text));
    });
    child.allocate_ui_with_layout(egui::vec2(prog_w, 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(prog_w);
        progress_bar(ui, (prog_w - 42.0).max(30.0), 4.0, pr.progress(), color, p);
        ui.label(RichText::new(format!("{}%", pr.progress_percent())).font(kit::medium(10.0)).color(p.muted));
    });
    child.allocate_ui_with_layout(egui::vec2(last_w, 40.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(last_w);
        let last = pr.last_worked().map(|d| widgets::relative(d, today)).unwrap_or_else(|| "—".into());
        ui.add(egui::Label::new(RichText::new(last).font(FontId::proportional(10.0)).color(p.faint)).truncate());
        ui.label(RichText::new(minutes_label(pr.minutes_total())).font(FontId::proportional(9.5)).color(p.faint));
    });
    let resp = ui.interact(rect, ui.scope_id().with(("project-row", &pr.id)), Sense::click());
    if resp.clicked() {
        t.open_obra(vault, &pr.id);
    }
    if resp.double_clicked() {
        out.push(Out::Open(pr.path.clone()));
    }
    resp.context_menu(|ui| card_menu(t, ui, vault, p, &pr.id, out));
}

// ── side panel ──────────────────────────────────────────────────────────────

pub fn side_ui(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Frentes").font(kit::medium(UI_SMALL)).color(p.faint));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button(ui, icons::PLUS, "Novo projeto", false, p).clicked() {
                    t.new_project(today);
                }
            });
        });
        ui.add_space(5.0);
        let total = t.projects.iter().filter(|p| !p.archived).count();
        if kit::Row::new("Todas as frentes").icon(icons::LAYERS).selected(t.project_area.is_none()).trailing(total.to_string()).show(ui, p).clicked() {
            t.project_area = None;
        }
        for (area, color, n) in t.project_areas() {
            let selected = t.project_area.as_deref() == Some(area.as_str());
            if kit::Row::new(&area).dot(color).selected(selected).trailing(n.to_string()).show(ui, p).clicked() {
                t.project_area = if selected { None } else { Some(area) };
            }
        }
        ui.add_space(10.0);
        kit::hairline(ui, p);
        ui.add_space(10.0);
        ui.label(RichText::new("Vistas").font(kit::medium(UI_SMALL)).color(p.faint));
        ui.add_space(2.0);
        for lens in [ProjectLens::Active, ProjectLens::Attention, ProjectLens::Nearly, ProjectLens::Paused, ProjectLens::Done, ProjectLens::All, ProjectLens::Archived] {
            let n = t.projects.iter().filter(|x| lens_matches(x, lens, today)).count();
            if n == 0 && matches!(lens, ProjectLens::Attention | ProjectLens::Nearly | ProjectLens::Paused | ProjectLens::Done | ProjectLens::Archived) {
                continue;
            }
            if kit::Row::new(lens.label()).icon(lens.icon()).selected(t.project_lens == lens).trailing(n.to_string()).show(ui, p).clicked() {
                t.project_lens = lens;
            }
        }
        ui.add_space(10.0);
        kit::hairline(ui, p);
        ui.add_space(12.0);
        let minutes: u32 = t.projects.iter().map(|p| p.minutes_recent(today, 28)).sum();
        let sessions: usize = t
            .projects
            .iter()
            .flat_map(|p| p.sessions.iter())
            .filter(|s| (today - s.date).num_days() < 7 && s.date <= today)
            .count();
        ui.label(RichText::new("Pulso").font(kit::medium(UI_SMALL)).color(p.faint));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(minutes_label(minutes)).font(kit::bold(20.0)).color(p.text));
            ui.label(RichText::new("nas últimas 4 semanas").font(FontId::proportional(9.5)).color(p.faint));
        });
        ui.label(RichText::new(format!("{sessions} sessões nesta semana")).font(FontId::proportional(10.0)).color(p.muted));
        ui.add_space(8.0);
        let values = projects::minutes_by_week(&t.projects, today, 10);
        mini_pulse(ui, &values, ui.available_width(), 34.0, p.accent_strong, p);
        ui.add_space(10.0);
        kit::hairline(ui, p);
        ui.add_space(10.0);
        if kit::Row::new("Exportar projetos").icon(icons::DOWNLOAD).show(ui, p).clicked() {
            match t.export_projects_csv(vault) {
                Ok(path) => {
                    t.notice = Some((format!("Projetos em {path}."), std::time::Instant::now()));
                    out.push(Out::Rescan);
                }
                Err(e) => t.notice = Some((format!("Não foi possível exportar: {e}"), std::time::Instant::now())),
            }
        }
        if kit::Row::new("Recarregar").icon(icons::REFRESH_CW).show(ui, p).clicked() {
            t.reload(vault);
            out.push(Out::Rescan);
        }
        ui.add_space(16.0);
        ui.label(
            RichText::new("Cada projeto é uma nota: as etapas dão o progresso, as sessões dão o ritmo. O resto fica legível no Obsidian.")
                .font(FontId::proportional(10.0))
                .color(p.faint),
        );
    });
}

// ── inspector ───────────────────────────────────────────────────────────────

pub fn inspector_ui(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
    let selected = t.selected_project.clone().filter(|id| t.project(id).is_some());
    let Some(id) = selected else {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new("O ateliê").font(kit::bold(16.0)).color(p.text));
            ui.add_space(6.0);
            ui.label(RichText::new("Escolha um projeto para ver o próximo passo, as etapas e o tempo investido.").font(FontId::proportional(11.5)).color(p.muted));
            ui.add_space(14.0);
            let first = t.projects.iter().find(|x| x.stage.is_active() && !x.archived).map(|x| x.id.clone());
            if let Some(id) = first {
                t.select_project(&id);
                ui.ctx().request_repaint();
            }
        });
        return;
    };
    let Some(pr) = t.project(&id).cloned() else { return };
    let color = widgets::color(&pr.color, p.accent);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // header
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 19.0, widgets::tone(color, p, 0.22));
            ui.painter().text(r.center(), Align2::CENTER_CENTER, widgets::project_icon(&pr.icon), kit::icon_font(17.0), color);
            ui.vertical(|ui| {
                ui.label(RichText::new(&pr.name).font(kit::bold(15.0)).color(p.text));
                ui.label(RichText::new(format!("{} · {}", pr.area, pr.stage.label())).font(FontId::proportional(10.5)).color(p.faint));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if t.project_sheet && kit::icon_button(ui, icons::X, "Fechar o painel", false, p).clicked() {
                    t.project_sheet = false;
                }
                if kit::icon_button(ui, icons::PEN_LINE, "Editar projeto", false, p).clicked() {
                    t.edit_project(&id);
                }
            });
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            widgets::ring(ui, 78.0, pr.progress(), 7.0, color, p.bg_active, &format!("{}%", pr.progress_percent()), if pr.milestones.is_empty() { "manual" } else { "etapas" });
            ui.add_space(14.0);
            ui.vertical(|ui| {
                stat_line(ui, icons::CHECK, &format!("{}/{}", pr.done_milestones(), pr.milestones.len()), "etapas", p);
                stat_line(ui, icons::TIMER, &minutes_label(pr.minutes_total()), "no total", p);
                let last = pr.last_worked().map(|d| widgets::relative(d, today)).unwrap_or_else(|| "sem sessões".into());
                stat_line(ui, icons::HISTORY, &last, "última sessão", p);
            });
        });
        ui.add_space(14.0);

        // the next step
        let next = pr.next_step().map(|(i, m)| (i, m.text.clone()));
        let header = match &next {
            Some((index, _)) => format!("PRÓXIMO PASSO · ETAPA {} DE {}", index + 1, pr.milestones.len()),
            None if pr.milestones.is_empty() && pr.explicit_progress.is_some() => "META MANUAL".to_string(),
            None => "PRÓXIMO PASSO".to_string(),
        };
        egui::Frame::new()
            .fill(widgets::tone(color, p, 0.10))
            .stroke(Stroke::new(1.0_f32, widgets::tone(color, p, 0.26)))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.label(RichText::new(header).font(kit::medium(8.5)).color(mix(color, p.text, 0.4)));
                ui.add_space(2.0);
                match &next {
                    Some((_, text)) => {
                        ui.horizontal(|ui| {
                            // The ring stays 18 px; the click target is padded to 28 px.
                            let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover());
                            let resp = ui.interact(r.expand2(egui::vec2(5.0, 5.0)), ui.scope_id().with(("finish-step", &id)), Sense::click());
                            ui.painter().circle_stroke(r.center(), 7.5, Stroke::new(1.4_f32, color));
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHECK, kit::icon_font(9.0), color);
                            if resp.clicked() {
                                t.finish_step(vault, &id);
                            }
                            let text = ui.add(egui::Label::new(RichText::new(text).font(kit::medium(12.5)).color(p.text)).wrap().sense(Sense::click()));
                            if text.clicked() {
                                t.finish_step(vault, &id);
                            }
                        });
                    }
                    None if pr.milestones.is_empty() => {
                        ui.label(RichText::new("Adicione a primeira etapa abaixo.").font(FontId::proportional(11.5)).color(p.muted));
                    }
                    None => {
                        ui.label(RichText::new("Todas as etapas cumpridas. Mova o projeto para Lançando.").font(FontId::proportional(11.5)).color(p.muted));
                        if kit::quiet(ui, Some(icons::ARROW_RIGHT), "Mover para Lançando", p).clicked() {
                            t.move_project(vault, &id, Stage::Shipping);
                        }
                    }
                }
            });
        ui.add_space(12.0);

        // sessions
        ui.horizontal(|ui| {
            ui.label(RichText::new("Registrar").font(kit::medium(UI_SMALL)).color(p.faint));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::quiet(ui, None, "outro tempo…", p).clicked() {
                    t.session_editor = Some(editor::SessionEditor::new(&pr, today));
                }
            });
        });
        ui.add_space(5.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for m in [15u32, 30, 60] {
                if widgets::chip(ui, &format!("+{m} min"), false, p).clicked() {
                    t.add_session(vault, &id, today, m, "");
                }
            }
            let running = t.project_timer_running(&id);
            if widgets::icon_chip(ui, if running { icons::PAUSE } else { icons::PLAY }, if running { "Parar" } else { "Focar" }, running, p).clicked() {
                t.toggle_project_timer(vault, &id);
            }
        });
        if let Some(secs) = t.project_timer_seconds().filter(|_| t.project_timer_running(&id)) {
            ui.add_space(3.0);
            ui.label(RichText::new(format!("{} em foco", widgets::duration_label(secs))).font(FontId::proportional(10.0)).color(color));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        ui.add_space(12.0);

        // pulse
        let values = pr.activity(today, 12);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Pulso").font(kit::medium(UI_SMALL)).color(p.faint));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{} em 12 semanas", minutes_label(values.iter().sum()))).font(FontId::proportional(9.5)).color(p.faint));
            });
        });
        ui.add_space(4.0);
        mini_pulse(ui, &values, ui.available_width(), 30.0, color, p);
        if pr.needs_attention(today) {
            ui.add_space(4.0);
            ui.label(RichText::new(format!("Sem sessões há {} dias. Vale retomar?", pr.quiet_days(today))).font(FontId::proportional(9.5)).color(p.accent_strong));
        }
        ui.add_space(14.0);

        // milestones
        ui.horizontal(|ui| {
            ui.label(RichText::new("Etapas").font(kit::medium(UI_SMALL)).color(p.faint));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{} de {}", pr.done_milestones(), pr.milestones.len())).font(FontId::proportional(9.5)).color(p.faint));
            });
        });
        ui.add_space(4.0);
        if pr.milestones.is_empty() {
            ui.label(RichText::new("Sem etapas. Uma lista curta transforma o projeto em progresso visível.").font(FontId::proportional(10.5)).color(p.muted));
            ui.add_space(4.0);
        }
        for (i, m) in pr.milestones.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::click());
            if ui.rect_contains_pointer(rect) {
                ui.painter().rect_filled(rect, 6.0, p.bg_hover);
            }
            let center = rect.center() - egui::vec2(rect.width() / 2.0 - 10.0, 0.0);
            if m.done {
                ui.painter().circle_filled(center, 7.5, color);
                ui.painter().text(center, Align2::CENTER_CENTER, icons::CHECK, kit::icon_font(8.5), p.on_accent);
            } else {
                ui.painter().circle_stroke(center, 7.5, Stroke::new(1.2_f32, p.border_strong));
            }
            ui.painter().text(
                egui::pos2(rect.left() + 24.0, rect.center().y),
                Align2::LEFT_CENTER,
                &m.text,
                FontId::proportional(11.0),
                if m.done { p.faint } else { p.text },
            );
            if resp.clicked() {
                t.toggle_milestone(vault, &id, i);
            }
            resp.context_menu(|ui| {
                if kit::menu_item(ui, icons::TRASH_2, "Remover etapa", p) {
                    t.remove_milestone(vault, &id, i);
                    ui.close();
                }
            });
        }
        ui.add_space(3.0);
        let add = ui.add(egui::TextEdit::singleline(&mut t.new_milestone).hint_text("Nova etapa…").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 5)));
        let enter = add.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if enter {
            let value = t.new_milestone.clone();
            t.add_milestone(vault, &id, &value);
            t.new_milestone.clear();
            add.request_focus();
        }
        ui.add_space(12.0);

        // recent sessions
        if !pr.sessions.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Sessões").font(kit::medium(UI_SMALL)).color(p.faint));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::quiet(ui, Some(icons::PLUS), "Registrar", p).clicked() {
                        t.session_editor = Some(editor::SessionEditor::new(&pr, today));
                    }
                });
            });
            ui.add_space(3.0);
            for (i, s) in pr.sessions.iter().take(5).enumerate() {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 25.0), Sense::hover());
                if ui.rect_contains_pointer(rect) {
                    ui.painter().rect_filled(rect, 5.0, p.bg_hover);
                }
                ui.painter().text(egui::pos2(rect.left() + 2.0, rect.center().y), Align2::LEFT_CENTER, s.date.format("%d/%m").to_string(), FontId::proportional(9.5), p.faint);
                ui.painter().text(egui::pos2(rect.left() + 38.0, rect.center().y), Align2::LEFT_CENTER, format!("{} min", s.minutes), kit::medium(9.5), p.muted);
                let note = if s.note.is_empty() { "—".to_string() } else { s.note.clone() };
                ui.painter().text(egui::pos2(rect.left() + 82.0, rect.center().y), Align2::LEFT_CENTER, note, FontId::proportional(9.5), p.faint);
                resp.context_menu(|ui| {
                    if kit::menu_item(ui, icons::TRASH_2, "Remover sessão", p) {
                        t.remove_session(vault, &id, i);
                        ui.close();
                    }
                });
            }
        }
        ui.add_space(14.0);
        kit::hairline(ui, p);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if kit::button(ui, Some(icons::FILE_TEXT), "Nota", p).clicked() {
                out.push(Out::Open(pr.path.clone()));
            }
            if kit::button(ui, Some(icons::PEN_LINE), "Editar", p).clicked() {
                t.edit_project(&id);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::quiet(ui, Some(icons::ARCHIVE), if pr.archived { "Desarquivar" } else { "Arquivar" }, p).clicked() {
                    t.archive_project(vault, &id);
                }
                if pr.stage == Stage::Paused {
                    if kit::quiet(ui, Some(icons::PLAY), "Retomar", p).clicked() {
                        t.move_project(vault, &id, Stage::Building);
                    }
                } else if pr.stage.is_active() {
                    if kit::quiet(ui, Some(icons::PAUSE), "Pausar", p).clicked() {
                        t.move_project(vault, &id, Stage::Paused);
                    }
                }
            });
        });
        ui.add_space(18.0);
        ui.label(
            RichText::new(format!("Nota: {}", pr.path))
                .font(FontId::proportional(9.0))
                .color(p.faint),
        );
    });
}

// ── today's cockpit strip ───────────────────────────────────────────────────

pub fn today_strip(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
    let focus = t.project_focus(today, 3);
    egui::Frame::new()
        .fill(p.bg_secondary)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(kit::icon(icons::LAYOUT_DASHBOARD, 15.0).color(p.accent_strong));
                ui.label(RichText::new("Projetos").font(kit::medium(13.0)).color(p.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::quiet(ui, Some(icons::ARROW_RIGHT), "Abrir o ateliê", p).clicked() {
                        t.tab = super::Tab::Panorama;
                    }
                });
            });
            ui.add_space(8.0);
            if t.projects.is_empty() {
                ui.label(RichText::new("Um ateliê começa com um projeto: um álbum, um jogo, uma placa, um livro.").font(FontId::proportional(11.0)).color(p.muted));
                ui.add_space(6.0);
                if kit::button(ui, Some(icons::PLUS), "Criar o primeiro projeto", p).clicked() {
                    t.tab = super::Tab::Panorama;
                    t.new_project(today);
                }
                return;
            }
            for id in focus {
                let Some(pr) = t.project(&id).cloned() else { continue };
                let color = widgets::color(&pr.color, p.accent);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 13.0, widgets::tone(color, p, 0.2));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, widgets::project_icon(&pr.icon), kit::icon_font(12.0), color);
                    let name = ui.add(egui::Label::new(RichText::new(&pr.name).font(kit::medium(11.5)).color(p.text)).truncate().sense(Sense::click()));
                    if name.clicked() {
                        t.tab = super::Tab::Panorama;
                        t.open_obra(vault, &id);
                    }
                    if let Some((index, _, task)) = pr.next_action() {
                        let step = task.map(|t| t.text.clone()).unwrap_or_else(|| pr.next_step().map(|(_, m)| m.text.clone()).unwrap_or_default());
                        ui.add(egui::Label::new(RichText::new(format!("· etapa {} de {} · {step}", index + 1, pr.milestones.len())).font(FontId::proportional(10.0)).color(p.faint)).truncate());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::chip(ui, "+30", false, p).clicked() {
                            t.add_session(vault, &id, today, 30, "");
                        }
                        let running = t.project_timer_running(&id);
                        if kit::icon_button(ui, if running { icons::PAUSE } else { icons::PLAY }, if running { "Parar o foco" } else { "Focar neste projeto" }, running, p).clicked() {
                            t.toggle_project_timer(vault, &id);
                        }
                        progress_bar(ui, 56.0, 3.0, pr.progress(), color, p);
                    });
                });
                ui.add_space(4.0);
            }
            let _ = out;
        });
}

// ── the first screen ────────────────────────────────────────────────────────

fn welcome(t: &mut Tracker, ui: &mut egui::Ui, p: Palette, today: NaiveDate) {
    egui::Frame::new()
        .fill(p.bg_secondary)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(14)
        .inner_margin(egui::Margin::symmetric(26, 24))
        .show(ui, |ui| {
            ui.label(RichText::new("Um ateliê, muitas frentes.").font(kit::bold(22.0)).color(p.text));
            ui.add_space(5.0);
            ui.label(
                RichText::new("Projetos são notas. Escolha um ponto de partida: cada modelo já vem com as etapas que dão forma ao progresso — depois é só mover, marcar e registrar o tempo.")
                    .font(FontId::proportional(11.5))
                    .color(p.muted),
            );
            ui.add_space(18.0);
            let mut chosen: Option<&'static str> = None;
            ui.columns(3, |cols| {
                for (i, tpl) in projects::TEMPLATES.iter().enumerate() {
                    let ui = &mut cols[i % 3];
                    let card = egui::Frame::new()
                        .fill(p.bg)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .corner_radius(10)
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_min_height(92.0);
                            let color = widgets::color(tpl.color, p.accent);
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 14.0, widgets::tone(color, p, 0.2));
                                ui.painter().text(r.center(), Align2::CENTER_CENTER, widgets::project_icon(tpl.icon), kit::icon_font(13.0), color);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(tpl.name).font(kit::medium(13.0)).color(p.text));
                                    ui.label(RichText::new(tpl.hint).font(FontId::proportional(9.5)).color(p.faint));
                                });
                            });
                            ui.add_space(8.0);
                            ui.label(RichText::new(format!("{} etapas · {}", tpl.steps.len(), tpl.area)).font(FontId::proportional(9.5)).color(p.muted));
                        });
                    if ui.rect_contains_pointer(card.response.rect) {
                        ui.painter().rect_stroke(card.response.rect, 10.0, Stroke::new(1.0_f32, p.accent_strong), egui::StrokeKind::Inside);
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if ui.interact(card.response.rect, ui.scope_id().with(("project-template", tpl.key)), Sense::click()).clicked() {
                        chosen = Some(tpl.key);
                    }
                    ui.add_space(8.0);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if let Some(key) = chosen {
                    t.new_project_from_template(today, key);
                }
                if kit::button(ui, Some(icons::PEN_LINE), "Começar do zero", p).clicked() {
                    t.new_project(today);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("Cada projeto vira uma nota em Rotina/Projetos.").font(FontId::proportional(9.5)).color(p.faint));
                });
            });
        });
    ui.add_space(14.0);
    let items = [
        (icons::MILESTONE, "Etapas", "uma lista curta; o progresso sai dela"),
        (icons::TIMER, "Sessões", "o tempo real vira ritmo e histórico"),
        (icons::FOCUS, "Foco", "um projeto por vez, com cronômetro"),
    ];
    ui.columns(3, |cols| {
        for (i, (glyph, title, text)) in items.iter().enumerate() {
            egui::Frame::new()
                .fill(p.bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(14, 12))
                .show(&mut cols[i], |ui| {
                    ui.set_min_height(46.0);
                    ui.horizontal(|ui| {
                        ui.label(kit::icon(glyph, 15.0).color(p.accent_strong));
                        ui.label(RichText::new(*title).font(kit::medium(11.5)).color(p.text));
                    });
                    ui.label(RichText::new(*text).font(FontId::proportional(9.5)).color(p.faint));
                });
        }
    });
}

fn empty_lens(t: &mut Tracker, ui: &mut egui::Ui, p: Palette, today: NaiveDate) {
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(22, 24)).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.label(kit::icon(icons::LAYOUT_DASHBOARD, 24.0).color(p.faint));
            ui.add_space(7.0);
            ui.label(RichText::new("Nada nesta vista").font(kit::medium(14.0)).color(p.text));
            ui.add_space(2.0);
            ui.label(RichText::new("Talvez outra lente mostre o que você procura.").font(FontId::proportional(11.0)).color(p.muted));
            ui.add_space(10.0);
            if kit::button(ui, None, "Ver todos os projetos", p).clicked() {
                t.project_lens = ProjectLens::All;
                t.project_area = None;
            }
            ui.add_space(4.0);
            if kit::quiet(ui, Some(icons::PLUS), "Criar um projeto", p).clicked() {
                t.new_project(today);
            }
        });
    });
}

// ── small drawing pieces ────────────────────────────────────────────────────

fn stat_line(ui: &mut egui::Ui, glyph: &str, value: &str, label: &str, p: Palette) {
    ui.horizontal(|ui| {
        ui.label(kit::icon(glyph, 11.0).color(p.faint));
        ui.label(RichText::new(value).font(kit::medium(11.0)).color(p.text));
        ui.label(RichText::new(label).font(FontId::proportional(9.5)).color(p.faint));
    });
}

fn area_chip(ui: &mut egui::Ui, area: &str, color: Color32, count: usize, selected: bool, p: Palette) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    job.append("●", 0.0, egui::TextFormat { font_id: kit::medium(10.0), color, valign: egui::Align::Center, ..Default::default() });
    job.append(area, 5.0, egui::TextFormat { font_id: kit::medium(10.0), color: if selected { p.text } else { p.muted }, valign: egui::Align::Center, ..Default::default() });
    job.append(&format!("  {count}"), 4.0, egui::TextFormat { font_id: FontId::proportional(9.0), color: p.faint, valign: egui::Align::Center, ..Default::default() });
    let fill = if selected { p.accent_soft } else { Color32::TRANSPARENT };
    let stroke = if selected { p.accent_strong } else { p.border };
    ui.add(egui::Button::new(job).fill(fill).stroke(Stroke::new(1.0_f32, stroke)).corner_radius(20.0).min_size(egui::vec2(0.0, 26.0)))
}

fn priority_color(priority: Priority, p: Palette) -> Color32 {
    match priority {
        Priority::High => p.error,
        Priority::Medium => p.accent_strong,
        Priority::Low => p.faint,
        Priority::None => p.border_strong,
    }
}

fn stage_color(stage: Stage, p: Palette) -> Color32 {
    match stage {
        Stage::Idea => p.faint,
        Stage::Exploring => Color32::from_rgb(0x6a, 0x8f, 0xa8),
        Stage::Building => p.accent_strong,
        Stage::Polishing => Color32::from_rgb(0x8a, 0x7a, 0xb8),
        Stage::Shipping => Color32::from_rgb(0x6f, 0x9a, 0x8a),
        Stage::Paused => Color32::from_rgb(0xb0, 0x8a, 0x5a),
        Stage::Done => Color32::from_rgb(0x6f, 0x8f, 0x6a),
    }
}

pub fn progress_bar(ui: &mut egui::Ui, width: f32, height: f32, fraction: f32, color: Color32, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width.max(10.0), height.max(3.0)), Sense::hover());
    ui.painter().rect_filled(rect, height / 2.0, mix(p.bg, p.border, 0.55));
    let w = rect.width() * fraction.clamp(0.0, 1.0);
    if w > 0.5 {
        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height())), height / 2.0, color);
    }
}

pub fn mini_pulse(ui: &mut egui::Ui, values: &[u32], width: f32, height: f32, color: Color32, p: Palette) {
    let n = values.len().max(1);
    let gap = 3.0;
    let bar_w = ((width - gap * (n - 1) as f32) / n as f32).max(2.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let max = values.iter().copied().max().unwrap_or(0).max(1) as f32;
    for (i, v) in values.iter().enumerate() {
        let x = rect.left() + i as f32 * (bar_w + gap);
        let h = (height - 2.0) * (*v as f32 / max).clamp(0.0, 1.0);
        if h > 0.5 {
            let track = egui::Rect::from_min_max(egui::pos2(x, rect.top() + 1.0), egui::pos2(x + bar_w, rect.bottom() - 1.0));
            ui.painter().rect_filled(track, 2.0, mix(p.bg, p.border, 0.28));
            let r = egui::Rect::from_min_max(egui::pos2(x, rect.bottom() - 1.0 - h), egui::pos2(x + bar_w, rect.bottom() - 1.0));
            ui.painter().rect_filled(r, 2.0, color);
        } else {
            let base = egui::Rect::from_min_max(egui::pos2(x, rect.bottom() - 3.0), egui::pos2(x + bar_w, rect.bottom() - 1.0));
            ui.painter().rect_filled(base, 1.0, mix(p.bg, p.border, 0.7));
        }
    }
}

pub fn pulse_chart(ui: &mut egui::Ui, projects: &[Project], today: NaiveDate, weeks: usize, p: Palette) {
    use std::collections::BTreeMap;
    let weeks = weeks.max(1);
    let last_monday = projects::week_start(today);
    let mut buckets: Vec<BTreeMap<String, u32>> = (0..weeks).map(|_| BTreeMap::new()).collect();
    let mut areas: Vec<String> = Vec::new();
    for project in projects {
        for session in &project.sessions {
            if session.date > today {
                continue;
            }
            let monday = projects::week_start(session.date);
            let back = (last_monday - monday).num_days() / 7;
            if back >= 0 && (back as usize) < weeks {
                *buckets[weeks - 1 - back as usize].entry(project.area.clone()).or_insert(0) += session.minutes;
                if !areas.contains(&project.area) {
                    areas.push(project.area.clone());
                }
            }
        }
    }
    let totals: Vec<u32> = buckets.iter().map(|b| b.values().sum()).collect();
    let max = totals.iter().copied().max().unwrap_or(0).max(1) as f32;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 126.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let bottom = rect.bottom() - 20.0;
    let top = rect.top() + 8.0;
    let slot = rect.width() / weeks as f32;
    let bw = (slot * 0.58).clamp(6.0, 40.0);
    for i in 0..weeks {
        let x = rect.left() + slot * i as f32 + (slot - bw) / 2.0;
        if totals[i] == 0 {
            let base = egui::Rect::from_min_max(egui::pos2(x, bottom - 2.0), egui::pos2(x + bw, bottom));
            painter.rect_filled(base, 1.0, mix(p.bg, p.border, 0.7));
            continue;
        }
        let track = egui::Rect::from_min_max(egui::pos2(x, top), egui::pos2(x + bw, bottom));
        painter.rect_filled(track, 3.0, mix(p.bg, p.border, 0.28));
        let mut y = bottom;
        for area in &areas {
            let v = *buckets[i].get(area).unwrap_or(&0);
            if v == 0 {
                continue;
            }
            let h = (bottom - top) * (v as f32 / max);
            let r = egui::Rect::from_min_max(egui::pos2(x, y - h), egui::pos2(x + bw, y));
            painter.rect_filled(r, 2.0, widgets::color(&projects::area_color(area), p.accent));
            y -= h;
        }
        if i == weeks - 1 || i % 3 == 0 {
            painter.text(egui::pos2(x + bw / 2.0, bottom + 3.0), Align2::CENTER_TOP, format!("{}", (last_monday - chrono::Duration::days(((weeks - 1 - i) * 7) as i64)).iso_week().week()), FontId::proportional(8.0), p.faint);
        }
    }
    painter.text(egui::pos2(rect.left(), rect.top() - 1.0), Align2::LEFT_BOTTOM, minutes_label(totals.iter().sum()), FontId::proportional(8.5), p.faint);
    let _ = painter;
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 4.0);
        for area in areas.iter().take(8) {
            let color = widgets::color(&projects::area_color(area), p.accent);
            let (r, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 3.5, color);
            ui.label(RichText::new(area).font(FontId::proportional(9.0)).color(p.faint));
        }
    });
}

pub fn minutes_label(minutes: u32) -> String {
    if minutes < 60 {
        format!("{minutes} min")
    } else if minutes % 60 == 0 {
        format!("{} h", minutes / 60)
    } else {
        format!("{}h{:02}", minutes / 60, minutes % 60)
    }
}

fn due_label(p: &Project, today: NaiveDate) -> Option<String> {
    if p.stage == Stage::Done {
        return None;
    }
    let due = p.due?;
    let days = (due - today).num_days();
    Some(match days {
        d if d < 0 => format!("{} dia{} atrasado", -d, if d == -1 { "" } else { "s" }),
        0 => "vence hoje".into(),
        1 => "vence amanhã".into(),
        d if d <= 14 => format!("vence em {d} dias"),
        _ => format!("prazo {}", due.format("%d/%m")),
    })
}
