//! Cronograma: timeline de carga por dia, diárias (stripboard), strips
//! coloridos, planos sem dia e call sheet.

use super::widgets as w;
use crate::film_mode::{ConfirmAction, FilmMode, FilmOut, Section};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette};
use crate::vault::Vault;
use ateliet_core::film::{self, DayNight, FilmProject, IntExt, Shot};
use eframe::egui::{self, Align2, FontId, RichText, Sense, Stroke};

const ROW_H: f32 = 46.0;

impl FilmMode {
    pub(super) fn schedule_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let total = proj.shots.len();
        let unscheduled = proj.unscheduled_shots().len();
        let scheduled = total.saturating_sub(unscheduled);
        let subtitle = if proj.days.is_empty() {
            "crie diárias, puxe os planos da lista para cada dia e acompanhe a carga: acima de 8 h é jornada longa, acima de 10 h é alerta.".to_string()
        } else {
            format!(
                "{} diária(s) · {} de {} planos marcados · {} sem dia",
                proj.days.len(),
                scheduled,
                total,
                unscheduled
            )
        };
        w::section_header(
            ui,
            Section::Schedule.kicker(),
            "cronograma",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "nova diária", p).clicked() {
                    let id = proj.add_day();
                    self.selected_day = Some(id);
                }
            },
        );

        if proj.days.is_empty() && proj.shots.is_empty() {
            w::empty_state(ui, icons::CALENDAR_RANGE, "o cronograma começa com uma diária.", "crie o primeiro dia de gravação e depois puxe os planos da lista de planos para montar o stripboard.", p, |ui| {
                if kit::primary_icon(ui, icons::PLUS, "nova diária", p).clicked() {
                    let id = proj.add_day();
                    self.selected_day = Some(id);
                }
            });
            return;
        }

        // timeline de carga por dia
        if !proj.days.is_empty() {
            w::micro(ui, "carga por dia · 8 h e 10 h como referência", p);
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(p.bg_secondary)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    if let Some(clicked) = day_timeline(ui, proj, self.selected_day.as_deref(), p) {
                        self.selected_day = Some(clicked);
                    }
                });
            ui.add_space(10.0);
        }

        if proj.days.is_empty() {
            w::empty_state(
                ui,
                icons::CALENDAR_RANGE,
                "nenhuma diária ainda.",
                "crie a primeira diária para distribuir os planos e gerar o call sheet.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::PLUS, "nova diária", p).clicked() {
                        let id = proj.add_day();
                        self.selected_day = Some(id);
                    }
                },
            );
        } else {
            // cartões de diária
            let day_ids: Vec<String> = proj.days.iter().map(|d| d.id.clone()).collect();
            for day_id in day_ids {
                self.day_board_ui(ui, proj, &day_id, p, vault, out);
                ui.add_space(12.0);
            }
        }

        // bandeja de planos sem dia
        let uns: Vec<String> = proj
            .unscheduled_shots()
            .into_iter()
            .map(|s| s.id.clone())
            .collect();
        if !uns.is_empty() || !proj.shots.is_empty() {
            ui.add_space(4.0);
            w::micro(ui, &format!("planos sem dia · {}", uns.len()), p);
            ui.add_space(6.0);
            let days: Vec<(String, String)> = proj
                .days
                .iter()
                .map(|d| (d.id.clone(), d.label.clone()))
                .collect();
            if uns.is_empty() {
                ui.label(
                    RichText::new("todos os planos já têm um dia de filmagem.")
                        .font(FontId::proportional(12.0))
                        .color(p.muted),
                );
            } else {
                egui::Frame::new()
                    .fill(p.bg_secondary)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        for id in &uns {
                            let Some(shot) = proj.shot(id) else { continue };
                            let label = proj.shot_label(id);
                            let mut assign_to: Option<String> = None;
                            let mut select_shot = false;
                            ui.horizontal(|ui| {
                                w::badge(ui, &label, w::priority_color(shot.priority), p);
                                let desc = if shot.description.trim().is_empty() {
                                    "sem descrição"
                                } else {
                                    shot.description.trim()
                                };
                                let resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(super::short(desc, 54))
                                            .font(kit::medium(12.5))
                                            .color(p.text),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                );
                                if resp.clicked() {
                                    select_shot = true;
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {}",
                                        film::minutes_label(shot.minutes),
                                        if shot.location.trim().is_empty() {
                                            "sem locação"
                                        } else {
                                            shot.location.trim()
                                        }
                                    ))
                                    .font(FontId::proportional(11.0))
                                    .color(p.faint),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if days.is_empty() {
                                            ui.label(
                                                RichText::new("crie uma diária")
                                                    .font(FontId::proportional(10.5))
                                                    .color(p.faint),
                                            );
                                        } else {
                                            let btn = ui.add(
                                                egui::Button::new(
                                                    RichText::new(format!(
                                                        "{}  atribuir a",
                                                        icons::CALENDAR
                                                    ))
                                                    .font(kit::medium(11.0))
                                                    .color(p.muted),
                                                )
                                                .frame(false)
                                                .min_size(egui::vec2(0.0, 26.0)),
                                            );
                                            egui::Popup::from_toggle_button_response(&btn)
                                                .close_behavior(
                                                    egui::PopupCloseBehavior::CloseOnClick,
                                                )
                                                .show(|ui| {
                                                    ui.set_min_width(150.0);
                                                    for (did, dlabel) in &days {
                                                        if kit::menu_item(
                                                            ui,
                                                            icons::CALENDAR,
                                                            dlabel,
                                                            p,
                                                        ) {
                                                            assign_to = Some(did.clone());
                                                        }
                                                    }
                                                });
                                        }
                                    },
                                );
                            });
                            if select_shot {
                                self.selected_shot = Some(id.clone());
                            }
                            if let Some(did) = assign_to {
                                self.push_undo(proj, "atribuir plano a uma diária");
                                proj.assign_shot_to_day(id, &did);
                                self.selected_day = Some(did);
                            }
                            ui.add_space(3.0);
                        }
                    });
            }
        }
    }

    fn day_board_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        day_id: &str,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let Some(day) = proj.day(day_id) else { return };
        let label = if day.label.trim().is_empty() {
            day.id.clone()
        } else {
            day.label.clone()
        };
        let date = day.date.clone();
        let call = day.call.clone();
        let location = day.location.clone();
        let crew_n = day.crew.len();
        let selected = self.selected_day.as_deref() == Some(day_id);
        let load = proj.day_load(day_id);
        let strips: Vec<(String, String)> = proj
            .day_strips(day_id)
            .iter()
            .map(|s| (s.shot_id.clone(), proj.shot_label(&s.shot_id)))
            .collect();
        let day_color = w::day_color(&load);
        let mut add_shot: Option<String> = None;
        let mut delete_day = false;
        let mut export_call = false;
        let mut select_day = false;

        let frame = egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(
                1.0_f32,
                if selected { p.accent_strong } else { p.border },
            ))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(16, 14));
        frame.show(ui, |ui| {
            // cabeçalho do dia
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), Sense::hover());
                ui.painter().rect(
                    r,
                    8.0,
                    mix(p.bg, day_color, 0.16),
                    Stroke::new(1.0_f32, mix(p.bg, day_color, 0.5)),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    icons::SUN,
                    kit::icon_font(16.0),
                    day_color,
                );
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let title = ui.add(
                            egui::Label::new(
                                RichText::new(&label).font(kit::bold(16.0)).color(p.text),
                            )
                            .sense(Sense::click()),
                        );
                        if title.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if title.clicked() {
                            select_day = true;
                        }
                        w::badge(
                            ui,
                            &format!(
                                "{} · {}",
                                film::minutes_label(load.minutes),
                                load.shots.max(0)
                            ),
                            day_color,
                            p,
                        );
                        if load.over_ten {
                            w::badge(ui, "acima de 10 h", p.error, p);
                        } else if load.over_eight {
                            w::badge(ui, "jornada longa", w::FERRUGEM, p);
                        }
                    });
                    let mut info: Vec<String> = Vec::new();
                    if !date.trim().is_empty() {
                        info.push(date.trim().to_string());
                    }
                    if !call.trim().is_empty() {
                        info.push(format!("chamada {}", call.trim()));
                    }
                    if !location.trim().is_empty() {
                        info.push(location.trim().to_string());
                    }
                    if crew_n > 0 {
                        info.push(format!("{crew_n} convocado(s)"));
                    }
                    if info.is_empty() {
                        info.push("sem data, locação ou equipe ainda".into());
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(info.join("  ·  "))
                                .font(FontId::proportional(11.5))
                                .color(p.muted),
                        )
                        .wrap(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button_sized(
                        ui,
                        icons::TRASH_2,
                        "excluir diária",
                        false,
                        p,
                        28.0,
                        13.0,
                    )
                    .clicked()
                    {
                        delete_day = true;
                    }
                    if kit::icon_button_sized(
                        ui,
                        icons::DOWNLOAD,
                        "exportar call sheet",
                        false,
                        p,
                        28.0,
                        13.0,
                    )
                    .clicked()
                    {
                        export_call = true;
                    }
                    if kit::icon_button_sized(
                        ui,
                        icons::PEN_LINE,
                        "editar diária",
                        false,
                        p,
                        28.0,
                        13.0,
                    )
                    .clicked()
                    {
                        select_day = true;
                    }
                });
            });
            ui.add_space(6.0);
            w::bar(
                ui,
                (load.minutes / 600.0).clamp(0.0, 1.0),
                day_color,
                p,
                4.0,
            );
            ui.add_space(8.0);

            if strips.is_empty() {
                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(12, 14))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("nenhum plano neste dia ainda.")
                                    .font(FontId::proportional(12.0))
                                    .color(p.faint),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    add_menu(ui, proj, day_id, p, &mut add_shot, "adicionar plano");
                                },
                            );
                        });
                    });
            } else {
                let mut reorder: Option<(String, i32)> = None;
                let mut unassign: Option<String> = None;
                let mut select_shot: Option<String> = None;
                for (shot_id, shot_label) in &strips {
                    let Some(shot) = proj.shot(shot_id) else {
                        continue;
                    };
                    let r = strip_row(ui, shot, shot_label, p);
                    if r.select {
                        select_shot = Some(shot_id.clone());
                    }
                    if r.up {
                        reorder = Some((shot_id.clone(), -1));
                    }
                    if r.down {
                        reorder = Some((shot_id.clone(), 1));
                    }
                    if r.unassign {
                        unassign = Some(shot_id.clone());
                    }
                    ui.add_space(4.0);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    add_menu(ui, proj, day_id, p, &mut add_shot, "puxar plano");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} · {} páginas",
                                film::minutes_label(load.minutes),
                                film::pages_label(load.pages)
                            ))
                            .font(FontId::monospace(10.5))
                            .size(10.5)
                            .color(p.muted),
                        );
                    });
                });
                if let Some(id) = select_shot {
                    self.selected_shot = Some(id);
                    self.selected_day = Some(day_id.to_string());
                }
                if let Some((id, delta)) = reorder {
                    proj.reorder_strip(&id, delta);
                }
                if let Some(id) = unassign {
                    self.push_undo(proj, "tirar plano do dia");
                    proj.unassign_shot(&id);
                }
            }
        });
        let _ = frame;
        if select_day {
            self.selected_day = Some(day_id.to_string());
        }
        if let Some(id) = add_shot {
            self.push_undo(proj, "adicionar plano à diária");
            if proj.assign_shot_to_day(&id, day_id) {
                self.selected_day = Some(day_id.to_string());
            }
        }
        if export_call {
            if let Some(md) = proj.export_call_sheet_md(day_id) {
                let safe = film::sanitize_slug(&label);
                let id_safe = film::sanitize_slug(day_id);
                let name = format!("call-sheet-{safe}-{id_safe}.md");
                self.selected_day = Some(day_id.to_string());
                self.export(vault, &name, &md, out);
            }
        }
        if delete_day {
            self.ask_confirm(
                ConfirmAction::Day(day_id.to_string()),
                format!("excluir {label}?"),
                "os planos do dia voltam para \"sem dia\"; nenhum plano é apagado.",
            );
        }
    }

    pub(super) fn schedule_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let Some(id) = self.selected_day.clone() else {
            let mut close = false;
            w::inspector_head(
                ui,
                "cronograma · inspetor",
                "nenhuma diária selecionada",
                p,
                &mut close,
            );
            if close {
                self.show_inspector = false;
            }
            w::body(ui, "clique no título de uma diária para editar data, chamada, locação, equipe e notas.", p);
            ui.add_space(12.0);
            if kit::primary_icon(ui, icons::PLUS, "nova diária", p).clicked() {
                let new_id = proj.add_day();
                self.selected_day = Some(new_id);
            }
            return;
        };
        let Some(idx) = proj.days.iter().position(|d| d.id == id) else {
            self.selected_day = None;
            return;
        };
        let loc_names: Vec<String> = proj.locations.iter().map(|l| l.name.clone()).collect();
        let crew_options: Vec<String> = proj
            .crew
            .iter()
            .map(|c| c.name.clone())
            .filter(|n| !n.trim().is_empty())
            .collect();
        let name = proj.days[idx].label.clone();
        let mut close = false;
        w::inspector_head(
            ui,
            "diária · cronograma",
            if name.trim().is_empty() {
                "diária"
            } else {
                &name
            },
            p,
            &mut close,
        );
        if close {
            self.show_inspector = false;
        }
        let mut ask_delete = false;
        let mut remove_crew: Option<usize> = None;
        let day = &mut proj.days[idx];
        w::field_label(ui, "nome do dia", p);
        w::input(ui, &mut day.label, "Dia 1");
        ui.columns(2, |cols| {
            w::field_label(&mut cols[0], "data", p);
            w::input(&mut cols[0], &mut day.date, "AAAA-MM-DD");
            w::field_label(&mut cols[1], "chamada", p);
            w::input(&mut cols[1], &mut day.call, "07:00");
        });
        w::field_label(ui, "locação principal", p);
        w::input_presets(
            ui,
            "day-loc",
            &mut day.location,
            "locação do dia",
            &loc_names,
            p,
        );
        w::field_label(ui, &format!("equipe convocada · {}", day.crew.len()), p);
        for (i, member) in day.crew.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(member)
                        .font(FontId::proportional(12.0))
                        .color(p.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button_sized(
                        ui,
                        icons::X,
                        "remover convocado",
                        false,
                        p,
                        26.0,
                        12.0,
                    )
                    .clicked()
                    {
                        remove_crew = Some(i);
                    }
                });
            });
        }
        if let Some(i) = remove_crew {
            if i < day.crew.len() {
                day.crew.remove(i);
            }
        }
        ui.horizontal(|ui| {
            let field_w = (ui.available_width() - 36.0).max(90.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.new_crew_ref)
                    .hint_text("nome de quem foi convocado")
                    .desired_width(field_w)
                    .margin(egui::Margin::symmetric(8, 5)),
            );
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if kit::icon_button_sized(ui, icons::PLUS, "convocar", false, p, 28.0, 14.0).clicked()
                || enter
            {
                let name = self.new_crew_ref.trim().to_string();
                if !name.is_empty() && !day.crew.iter().any(|c| c == &name) {
                    day.crew.push(name);
                }
                self.new_crew_ref.clear();
            }
        });
        if !crew_options.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for name in &crew_options {
                    let on = day.crew.iter().any(|c| c == name);
                    if kit::chip(
                        ui,
                        Some(if on { icons::CHECK } else { icons::PLUS }),
                        name,
                        on,
                        p,
                    )
                    .clicked()
                    {
                        if on {
                            day.crew.retain(|c| c != name);
                        } else {
                            day.crew.push(name.clone());
                        }
                    }
                }
            });
        }
        w::field_label(ui, "notas do dia", p);
        w::textarea(
            ui,
            &mut day.notes,
            "ordem especial, clima, autorizações…",
            3,
        );
        ui.add_space(10.0);
        let load = proj.day_load(&id);
        w::micro(
            ui,
            &format!(
                "carga: {} · {} páginas · {} plano(s)",
                film::minutes_label(load.minutes),
                film::pages_label(load.pages),
                load.shots
            ),
            p,
        );
        ui.add_space(10.0);
        if kit::quiet(ui, Some(icons::DOWNLOAD), "exportar call sheet", p).clicked() {
            if let Some(md) = proj.export_call_sheet_md(&id) {
                let safe = film::sanitize_slug(&name);
                let id_safe = film::sanitize_slug(&id);
                self.export(
                    _vault,
                    &format!("call-sheet-{safe}-{id_safe}.md"),
                    &md,
                    out,
                );
            }
        }
        if kit::quiet(ui, Some(icons::TRASH_2), "excluir diária", p).clicked() {
            ask_delete = true;
        }
        if ask_delete {
            self.ask_confirm(
                ConfirmAction::Day(id.clone()),
                format!("excluir {name}?"),
                "os planos do dia voltam para \"sem dia\"; nenhum plano é apagado.",
            );
        }
    }
}

struct StripHit {
    select: bool,
    up: bool,
    down: bool,
    unassign: bool,
}

fn strip_row(ui: &mut egui::Ui, shot: &Shot, label: &str, p: Palette) -> StripHit {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, ROW_H), Sense::click());
    let mut hit = StripHit {
        select: resp.clicked(),
        up: false,
        down: false,
        unassign: false,
    };
    if !ui.is_rect_visible(rect) {
        return hit;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if resp.is_pointer_button_down_on() {
        p.bg_active
    } else if resp.hovered() {
        p.bg_hover
    } else {
        p.bg
    };
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        7.0,
        fill,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    let stripe_c = match shot.int_ext {
        IntExt::Int => w::AZUL_SOMBRA,
        IntExt::Ext => w::FERRUGEM,
        IntExt::Both => w::AMEIXA,
    };
    let stripe = egui::Rect::from_min_size(
        rect.left_top() + egui::vec2(0.0, 5.0),
        egui::vec2(4.0, ROW_H - 10.0),
    );
    painter.rect_filled(stripe, 2.0, mix(p.bg, stripe_c, 0.85));
    // número
    let num = egui::Rect::from_min_size(
        rect.left_top() + egui::vec2(12.0, 11.0),
        egui::vec2(36.0, 24.0),
    );
    painter.rect_filled(num, 5.0, p.bg_active);
    painter.text(
        num.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(12.0, eframe::egui::FontFamily::Name("bold".into())),
        p.text,
    );
    // botões à direita (desenhados e interativos por retângulo)
    let btn = 22.0;
    let gap = 4.0;
    let right = rect.right() - 10.0;
    let unassign_rect = egui::Rect::from_center_size(
        egui::pos2(right - btn / 2.0, rect.center().y),
        egui::vec2(btn, btn),
    );
    let down_rect = unassign_rect.translate(egui::vec2(-(btn + gap), 0.0));
    let up_rect = down_rect.translate(egui::vec2(-(btn + gap), 0.0));
    for (r, glyph, tip) in [
        (up_rect, icons::ARROW_UP, "subir"),
        (down_rect, icons::ARROW_DOWN, "descer"),
        (unassign_rect, icons::X, "tirar do dia"),
    ] {
        let id = ui.id().with(("strip-btn", shot.id.as_str(), glyph));
        let rr = ui.interact(r, id, Sense::click());
        if rr.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            painter.rect_filled(r, 5.0, p.bg_active);
        }
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            glyph,
            kit::icon_font(12.0),
            if rr.hovered() { p.text } else { p.muted },
        );
        let _ = tip;
        if rr.clicked() {
            match glyph {
                g if g == icons::ARROW_UP => hit.up = true,
                g if g == icons::ARROW_DOWN => hit.down = true,
                _ => hit.unassign = true,
            }
        }
    }
    let right_edge = up_rect.left() - 8.0;
    // ícone dia/noite + tempo
    let dnc = if shot.day_night == DayNight::Day {
        w::FERRUGEM
    } else {
        w::AZUL_SOMBRA
    };
    let time_text = if shot.minutes > 0.0 {
        film::minutes_label(shot.minutes)
    } else {
        "—".into()
    };
    painter.text(
        egui::pos2(right_edge, rect.center().y),
        Align2::RIGHT_CENTER,
        time_text,
        FontId::monospace(10.5),
        p.text,
    );
    let time_w = 46.0;
    let dn_glyph = if shot.day_night == DayNight::Day {
        icons::SUN
    } else {
        icons::MOON
    };
    painter.text(
        egui::pos2(right_edge - time_w, rect.center().y),
        Align2::CENTER_CENTER,
        dn_glyph,
        kit::icon_font(12.5),
        dnc,
    );
    // descrição e meta
    let x = rect.left() + 56.0;
    let max_w = (right_edge - time_w - 16.0 - x - 30.0).max(50.0);
    let desc = if shot.description.trim().is_empty() {
        "sem descrição".to_string()
    } else {
        shot.description.trim().replace('\n', " ")
    };
    let desc_color = if shot.description.trim().is_empty() {
        p.faint
    } else {
        p.text
    };
    let mut job = egui::text::LayoutJob::single_section(
        desc,
        egui::TextFormat {
            font_id: kit::medium(12.5),
            color: desc_color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    painter.galley(egui::pos2(x, rect.top() + 7.0), g, desc_color);
    let meta = format!(
        "{} · {} · {} · {}",
        shot.int_ext.label(),
        if shot.location.trim().is_empty() {
            "sem locação"
        } else {
            shot.location.trim()
        },
        if shot.pages > 0.0 {
            format!("{} pág.", shot.pages_label())
        } else {
            "— pág.".into()
        },
        shot.size.trim()
    );
    let mut job = egui::text::LayoutJob::single_section(
        meta,
        egui::TextFormat {
            font_id: FontId::proportional(10.5),
            color: p.muted,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w + 12.0);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    painter.galley(egui::pos2(x, rect.top() + 25.0), g, p.muted);
    hit
}

fn add_menu(
    ui: &mut egui::Ui,
    proj: &FilmProject,
    day_id: &str,
    p: Palette,
    out: &mut Option<String>,
    label: &str,
) {
    let btn = ui.add(
        egui::Button::new(
            RichText::new(format!("{}  {label}", icons::PLUS))
                .font(kit::medium(11.5))
                .color(p.muted),
        )
        .frame(false)
        .min_size(egui::vec2(0.0, 28.0)),
    );
    egui::Popup::from_toggle_button_response(&btn)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.set_min_width(250.0);
            w::micro(ui, "planos", p);
            let here: std::collections::BTreeSet<&str> = proj
                .strips
                .iter()
                .filter(|s| s.day_id == day_id)
                .map(|s| s.shot_id.as_str())
                .collect();
            let mut any = false;
            for shot in proj.ordered_shots() {
                let label = proj.shot_label(&shot.id);
                let desc = if shot.description.trim().is_empty() {
                    "sem descrição"
                } else {
                    shot.description.trim()
                };
                let here_mark = here.contains(shot.id.as_str());
                if kit::menu_item(
                    ui,
                    if here_mark {
                        icons::CHECK
                    } else {
                        icons::CLAPPERBOARD
                    },
                    &format!("{label}  {}", super::short(desc, 32)),
                    p,
                ) {
                    *out = Some(shot.id.clone());
                }
                any = true;
            }
            if !any {
                ui.label(
                    RichText::new("nenhum plano na lista ainda.")
                        .font(FontId::proportional(11.5))
                        .color(p.faint),
                );
            }
        });
}

fn day_timeline(
    ui: &mut egui::Ui,
    proj: &FilmProject,
    selected: Option<&str>,
    p: Palette,
) -> Option<String> {
    let n = proj.days.len();
    if n == 0 {
        return None;
    }
    let max_minutes = proj
        .days
        .iter()
        .map(|d| proj.day_minutes(&d.id))
        .fold(600.0f32, f32::max)
        .max(600.0);
    let col_w = 66.0;
    let h = 146.0;
    let total_w = n as f32 * col_w;
    let mut clicked = None;
    egui::ScrollArea::horizontal()
        .id_salt("film-timeline")
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(total_w.max(ui.available_width()), h),
                Sense::hover(),
            );
            let painter = ui.painter_at(rect);
            let base_y = rect.bottom() - 34.0;
            let top_pad = 22.0;
            let plot_h = (base_y - rect.top() - top_pad).max(40.0);
            // linhas de 8 h e 10 h
            for (mins, lbl, col) in [(480.0f32, "8h", w::FERRUGEM), (600.0, "10h", p.error)] {
                if mins <= max_minutes * 1.02 {
                    let y = base_y - (mins / max_minutes) * plot_h;
                    let x0 = rect.left();
                    let x1 = rect.left() + total_w;
                    let mut x = x0;
                    while x < x1 {
                        painter.hline(
                            egui::Rangef::new(x, (x + 4.0).min(x1)),
                            y,
                            Stroke::new(1.0_f32, mix(p.bg, col, 0.6)),
                        );
                        x += 8.0;
                    }
                    painter.text(
                        egui::pos2(x1 + 2.0, y),
                        Align2::LEFT_CENTER,
                        lbl,
                        FontId::monospace(10.5),
                        p.faint,
                    );
                }
            }
            painter.hline(
                egui::Rangef::new(rect.left(), rect.left() + total_w),
                base_y,
                Stroke::new(1.0_f32, p.border_strong),
            );
            for (i, day) in proj.days.iter().enumerate() {
                let load = proj.day_load(&day.id);
                let cx = rect.left() + i as f32 * col_w + col_w / 2.0;
                let frac = (load.minutes / max_minutes).clamp(0.0, 1.0);
                let bh = (frac * plot_h).max(if load.minutes > 0.0 { 3.0 } else { 0.0 });
                let col = w::day_color(&load);
                let is_sel = selected == Some(day.id.as_str());
                let bar = egui::Rect::from_min_max(
                    egui::pos2(cx - 13.0, base_y - bh),
                    egui::pos2(cx + 13.0, base_y),
                );
                if load.minutes > 0.0 {
                    painter.rect_filled(bar, 4.0, mix(p.bg, col, if is_sel { 0.9 } else { 0.65 }));
                }
                if is_sel {
                    painter.rect_stroke(
                        egui::Rect::from_min_max(
                            egui::pos2(cx - 22.0, base_y - plot_h - 2.0),
                            egui::pos2(cx + 22.0, base_y + 4.0),
                        ),
                        6.0,
                        Stroke::new(1.5_f32, p.accent_strong),
                        egui::StrokeKind::Inside,
                    );
                }
                let mins = if load.minutes > 0.0 {
                    film::minutes_label(load.minutes)
                } else {
                    "livre".into()
                };
                painter.text(
                    egui::pos2(cx, (base_y - plot_h - 10.0).max(rect.top() + 10.0)),
                    Align2::CENTER_CENTER,
                    film::minutes_label(load.minutes),
                    FontId::monospace(10.5),
                    if load.over_ten {
                        p.error
                    } else if load.over_eight {
                        w::FERRUGEM
                    } else {
                        p.muted
                    },
                );
                let _ = mins;
                let lbl = if day.label.trim().is_empty() {
                    day.id.clone()
                } else {
                    day.label.clone()
                };
                painter.text(
                    egui::pos2(cx, base_y + 12.0),
                    Align2::CENTER_CENTER,
                    super::short(&lbl, 9),
                    kit::medium(10.5),
                    if is_sel { p.text } else { p.muted },
                );
                if !day.date.trim().is_empty() {
                    painter.text(
                        egui::pos2(cx, base_y + 25.0),
                        Align2::CENTER_CENTER,
                        super::short(day.date.trim(), 9),
                        FontId::monospace(10.5),
                        p.faint,
                    );
                }
                let hit = ui.interact(
                    egui::Rect::from_min_size(
                        egui::pos2(rect.left() + i as f32 * col_w, rect.top()),
                        egui::vec2(col_w, h),
                    ),
                    ui.id().with(("timeline-day", day.id.as_str())),
                    Sense::click(),
                );
                if hit.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if hit.clicked() {
                    clicked = Some(day.id.clone());
                }
            }
        });
    clicked
}
