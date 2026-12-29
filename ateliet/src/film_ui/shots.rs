//! Lista de planos: cenas, numeração automática (1A, 1B…), filtros, totais e
//! inspetor de edição do plano selecionado.

use super::widgets as w;
use crate::film_mode::{ConfirmAction, FilmMode, FilmOut, Section};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette};
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::film::{self, DayNight, FilmProject, IntExt, Priority, ShotFilter, ShotStatus};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};

impl FilmMode {
    pub(super) fn shots_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        _loc: &Locale,
        out: &mut Vec<FilmOut>,
    ) {
        let _ = out;
        let totals = proj.shot_totals();
        let subtitle = if totals.count == 0 {
            "cada plano guarda cena, enquadramento, lente, movimento, locação, tempo e prioridade. a numeração sai sozinha: 1A, 1B, 2A…".to_string()
        } else {
            format!(
                "{} planos em {} cenas · {} estimados · {} páginas",
                totals.count,
                totals.scenes,
                film::minutes_label(totals.minutes),
                film::pages_label(totals.pages)
            )
        };
        w::section_header(
            ui,
            Section::Shots.kicker(),
            "lista de planos",
            &subtitle,
            p,
            |ui| {
                if kit::quiet(ui, Some(icons::PLUS), "nova cena", p).clicked() {
                    let scene = proj.next_scene_number();
                    let id = proj.add_shot(scene);
                    self.selected_shot = Some(id);
                    self.shot_group = true;
                }
                if kit::primary_icon(ui, icons::PLUS, "novo plano", p).clicked() {
                    let scene = self
                        .selected_shot
                        .as_ref()
                        .and_then(|id| proj.shot(id))
                        .map(|s| s.scene)
                        .unwrap_or_else(|| proj.shots.iter().map(|s| s.scene).max().unwrap_or(1));
                    let id = proj.add_shot(scene);
                    self.selected_shot = Some(id);
                }
            },
        );

        if proj.shots.is_empty() {
            w::empty_state(ui, icons::CLAPPERBOARD, "a lista de planos ainda está vazia.", "comece pelo primeiro plano: escreva a ação, escolha o enquadramento e estime o tempo. dá para refinar tudo depois.", p, |ui| {
                if kit::primary_icon(ui, icons::PLUS, "novo plano", p).clicked() {
                    let id = proj.add_shot(1);
                    self.selected_shot = Some(id);
                }
            });
            return;
        }

        // barra de busca e filtros
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            let search_w = if ui.available_width() > 560.0 {
                230.0
            } else {
                ui.available_width()
            };
            ui.allocate_ui_with_layout(
                egui::vec2(search_w, 30.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    kit::search_field(ui, &mut self.query, "buscar plano, locação, som…", p);
                },
            );
            if kit::chip(ui, None, "todos", self.shot_status.is_none(), p).clicked() {
                self.shot_status = None;
            }
            for st in ShotStatus::ALL {
                let on = self.shot_status == Some(st);
                if kit::chip(
                    ui,
                    Some(if on { icons::CHECK } else { "" }),
                    st.label(),
                    on,
                    p,
                )
                .clicked()
                {
                    self.shot_status = if on { None } else { Some(st) };
                }
            }
            let current_scene = self
                .shot_scene
                .map(|s| format!("cena {s}"))
                .unwrap_or_else(|| "todas as cenas".into());
            egui::ComboBox::from_id_salt("film-shot-scene")
                .selected_text(
                    RichText::new(current_scene)
                        .font(FontId::proportional(12.0))
                        .color(p.text),
                )
                .width(128.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.shot_scene, None, "todas as cenas");
                    let mut scenes: Vec<u32> = proj.shots.iter().map(|s| s.scene).collect();
                    scenes.sort_unstable();
                    scenes.dedup();
                    for s in scenes {
                        ui.selectable_value(&mut self.shot_scene, Some(s), format!("cena {s}"));
                    }
                });
            let mut grouped = self.shot_group;
            if ui
                .checkbox(
                    &mut grouped,
                    RichText::new("agrupar por cena")
                        .font(kit::medium(11.5))
                        .color(p.muted),
                )
                .changed()
            {
                self.shot_group = grouped;
            }
        });
        ui.add_space(10.0);

        let filter = ShotFilter {
            scene: self.shot_scene,
            status: self.shot_status,
            int_ext: None,
            day_night: None,
            location: None,
            query: self.query.clone(),
        };
        let filtered: Vec<String> = proj
            .filter_shots(&filter)
            .into_iter()
            .map(|s| s.id.clone())
            .collect();
        if filtered.is_empty() {
            w::empty_state(
                ui,
                icons::FILTER,
                "nenhum plano com esses filtros.",
                "limpe a busca ou troque o status para ver a lista inteira.",
                p,
                |ui| {
                    if kit::button(ui, None, "limpar filtros", p).clicked() {
                        self.query.clear();
                        self.shot_status = None;
                        self.shot_scene = None;
                    }
                },
            );
            return;
        }

        if self.shot_group {
            let scenes: Vec<u32> = {
                let mut v: Vec<u32> = filtered
                    .iter()
                    .filter_map(|id| proj.shot(id).map(|s| s.scene))
                    .collect();
                v.sort_unstable();
                v.dedup();
                v
            };
            for scene in scenes {
                let ids: Vec<&String> = filtered
                    .iter()
                    .filter(|id| proj.shot(id).is_some_and(|s| s.scene == scene))
                    .collect();
                let mins: f32 = ids
                    .iter()
                    .filter_map(|id| proj.shot(id))
                    .map(|s| s.minutes)
                    .sum();
                let pgs: f32 = ids
                    .iter()
                    .filter_map(|id| proj.shot(id))
                    .map(|s| s.pages)
                    .sum();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("cena {scene}"))
                            .font(kit::bold(13.5))
                            .color(p.text),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} plano(s) · {} · {}",
                            ids.len(),
                            film::minutes_label(mins),
                            film::pages_label(pgs)
                        ))
                        .font(FontId::proportional(11.0))
                        .color(p.faint),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if w::mini_action(ui, icons::PLUS, "plano nesta cena", "", p).clicked() {
                            let id = proj.add_shot(scene);
                            self.selected_shot = Some(id);
                        }
                    });
                });
                ui.add_space(4.0);
                for id in ids {
                    let label = proj.shot_label(id);
                    let resp = shot_row(
                        ui,
                        proj,
                        id,
                        &label,
                        self.selected_shot.as_deref() == Some(id.as_str()),
                        p,
                    );
                    if resp.clicked() {
                        self.selected_shot = Some(id.clone());
                    }
                }
                ui.add_space(12.0);
            }
        } else {
            for id in &filtered {
                let label = proj.shot_label(id);
                let resp = shot_row(
                    ui,
                    proj,
                    id,
                    &label,
                    self.selected_shot.as_deref() == Some(id.as_str()),
                    p,
                );
                if resp.clicked() {
                    self.selected_shot = Some(id.clone());
                }
                ui.add_space(5.0);
            }
        }
        ui.add_space(4.0);
        ui.label(RichText::new("clique num plano para editar à direita · arraste as setas no inspetor ou mova de cena").font(FontId::proportional(11.0)).color(p.faint));
    }

    pub(super) fn shots_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        _out: &mut Vec<FilmOut>,
    ) {
        let Some(id) = self.selected_shot.clone() else {
            let mut close = false;
            w::inspector_head(
                ui,
                "lista de planos · inspetor",
                "nenhum plano selecionado",
                p,
                &mut close,
            );
            if close {
                self.show_inspector = false;
            }
            w::body(ui, "clique num plano da lista para editar cena, enquadramento, tempo, locação e ligação com as diárias.", p);
            ui.add_space(12.0);
            if kit::primary_icon(ui, icons::PLUS, "novo plano", p).clicked() {
                let scene = proj.shots.iter().map(|s| s.scene).max().unwrap_or(1);
                let new_id = proj.add_shot(scene);
                self.selected_shot = Some(new_id);
            }
            return;
        };
        let Some(idx) = proj.shots.iter().position(|s| s.id == id) else {
            self.selected_shot = None;
            return;
        };
        let label = proj.shot_label(&id);
        let location_names: Vec<String> = proj.locations.iter().map(|l| l.name.clone()).collect();
        let day_list: Vec<(String, String)> = proj
            .days
            .iter()
            .map(|d| (d.id.clone(), d.label.clone()))
            .collect();
        let assigned = proj.assigned_day(&id).map(str::to_string);
        let max_scene = proj.shots.iter().map(|s| s.scene).max().unwrap_or(1).max(1);
        let scene_count = proj
            .shots
            .iter()
            .filter(|s| s.scene == proj.shots[idx].scene && s.id != id)
            .count();

        let mut close = false;
        ui.horizontal(|ui| {
            w::badge(ui, &label, w::AZUL_SOMBRA, p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button_sized(ui, icons::X, "Fechar painel", false, p, 28.0, 13.0)
                    .clicked()
                {
                    close = true;
                }
            });
        });
        if close {
            self.show_inspector = false;
        }
        ui.add_space(6.0);
        w::hairline(ui, p);
        ui.add_space(8.0);

        let mut move_to_scene: Option<(u32, Option<usize>)> = None;
        let mut reorder: i32 = 0;
        let mut duplicate = false;
        let mut ask_delete = false;

        let shot = &mut proj.shots[idx];
        w::field_label(ui, "descrição / ação", p);
        w::textarea(ui, &mut shot.description, "o que acontece no plano", 3);
        ui.add_space(6.0);
        ui.columns(2, |cols| {
            w::field_label(&mut cols[0], "cena", p);
            let mut sc = shot.scene;
            if cols[0]
                .add(
                    egui::DragValue::new(&mut sc)
                        .range(1..=max_scene.max(1).saturating_add(99))
                        .speed(0.2),
                )
                .changed()
            {
                shot.scene = sc.max(1);
            }
            w::field_label(&mut cols[1], "tipo de plano", p);
            let sizes: Vec<String> = film::SHOT_SIZES.iter().map(|s| s.to_string()).collect();
            w::input_presets(
                &mut cols[1],
                "size",
                &mut shot.size,
                "close, geral…",
                &sizes,
                p,
            );
            w::field_label(&mut cols[0], "lente", p);
            w::input(&mut cols[0], &mut shot.lens, "35mm");
            w::field_label(&mut cols[1], "movimento", p);
            let moves: Vec<String> = film::CAMERA_MOVES.iter().map(|s| s.to_string()).collect();
            w::input_presets(
                &mut cols[1],
                "move",
                &mut shot.movement,
                "fixa, travelling…",
                &moves,
                p,
            );
            w::field_label(&mut cols[0], "páginas", p);
            cols[0].horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut shot.pages)
                        .range(0.0..=50.0)
                        .speed(0.02)
                        .max_decimals(3),
                );
                ui.label(
                    RichText::new(film::pages_label(shot.pages))
                        .font(FontId::monospace(10.5))
                        .size(11.0)
                        .color(p.muted),
                );
            });
            w::field_label(&mut cols[1], "tempo (min)", p);
            cols[1].horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut shot.minutes)
                        .range(0.0..=1440.0)
                        .speed(1.0),
                );
                if shot.minutes > 0.0 {
                    ui.label(
                        RichText::new(film::minutes_label(shot.minutes))
                            .font(FontId::monospace(10.5))
                            .size(11.0)
                            .color(p.muted),
                    );
                }
            });
        });
        ui.add_space(6.0);
        w::field_label(ui, "INT/EXT", p);
        if let Some(i) = kit::segmented(
            ui,
            &[
                (icons::HOUSE, "INT"),
                (icons::SUN, "EXT"),
                (icons::LAYERS, "INT/EXT"),
            ],
            IntExt::ALL
                .iter()
                .position(|x| *x == shot.int_ext)
                .unwrap_or(0),
            p,
        ) {
            shot.int_ext = IntExt::ALL[i];
        }
        w::field_label(ui, "DIA/NOITE", p);
        if let Some(i) = kit::segmented(
            ui,
            &[(icons::SUN, "DIA"), (icons::MOON, "NOITE")],
            DayNight::ALL
                .iter()
                .position(|x| *x == shot.day_night)
                .unwrap_or(0),
            p,
        ) {
            shot.day_night = DayNight::ALL[i];
        }
        w::field_label(ui, "prioridade", p);
        if let Some(i) = kit::segmented(
            ui,
            &[("", "baixa"), ("", "normal"), ("", "alta")],
            Priority::ALL
                .iter()
                .position(|x| *x == shot.priority)
                .unwrap_or(1),
            p,
        ) {
            shot.priority = Priority::ALL[i];
        }
        w::field_label(ui, "status", p);
        egui::ComboBox::from_id_salt("film-shot-status")
            .selected_text(RichText::new(shot.status.label()).color(p.text))
            .width(ui.available_width() - 8.0)
            .show_ui(ui, |ui| {
                for st in ShotStatus::ALL {
                    ui.selectable_value(&mut shot.status, st, st.label());
                }
            });
        w::field_label(ui, "locação", p);
        w::input_presets(
            ui,
            "loc",
            &mut shot.location,
            "nome da locação",
            &location_names,
            p,
        );
        w::field_label(ui, "som / diálogo", p);
        w::textarea(ui, &mut shot.sound, "fala, ruído, música…", 2);
        w::field_label(ui, "referência visual", p);
        let r = w::input(ui, &mut shot.reference, "URL do ShotDeck, nota, imagem…");
        let _ = r;
        w::field_label(ui, "notas de produção", p);
        w::textarea(ui, &mut shot.notes, "lembretes para a equipe", 2);

        ui.add_space(10.0);
        w::hairline(ui, p);
        ui.add_space(8.0);
        w::micro(ui, "mover e organizar", p);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if kit::icon_button_sized(ui, icons::ARROW_UP, "subir na cena", false, p, 28.0, 13.0)
                .clicked()
            {
                reorder = -1;
            }
            if kit::icon_button_sized(
                ui,
                icons::ARROW_DOWN,
                "descer na cena",
                false,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                reorder = 1;
            }
            ui.label(
                RichText::new(format!(
                    "posição na cena · {} outro(s) plano(s)",
                    scene_count
                ))
                .font(FontId::proportional(11.0))
                .color(p.faint),
            );
        });
        ui.add_space(4.0);
        let mut target_scene = shot.scene;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("mover para cena")
                    .font(FontId::proportional(11.5))
                    .color(p.muted),
            );
            ui.add(
                egui::DragValue::new(&mut target_scene)
                    .range(1..=max_scene.max(1).saturating_add(99))
                    .speed(0.2),
            );
            if kit::button(ui, Some(icons::ARROW_RIGHT), "mover", p).clicked() {
                move_to_scene = Some((target_scene.max(1), None));
            }
        });
        ui.add_space(4.0);
        let day_text = assigned
            .as_ref()
            .and_then(|d| {
                day_list
                    .iter()
                    .find(|(id, _)| id == d)
                    .map(|(_, l)| l.clone())
            })
            .unwrap_or_else(|| "sem dia".into());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("dia de filmagem")
                    .font(FontId::proportional(11.5))
                    .color(p.muted),
            );
            egui::ComboBox::from_id_salt("film-shot-day")
                .selected_text(RichText::new(day_text).color(p.text))
                .width(130.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(assigned.is_none(), "sem dia").clicked()
                        && assigned.is_some()
                    {
                        proj.unassign_shot(&id);
                    }
                    for (did, dlabel) in &day_list {
                        let on = assigned.as_deref() == Some(did.as_str());
                        if ui.selectable_label(on, dlabel).clicked() && !on {
                            proj.assign_shot_to_day(&id, did);
                        }
                    }
                });
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if kit::quiet(ui, Some(icons::COPY), "duplicar", p).clicked() {
                duplicate = true;
            }
            if kit::quiet(ui, Some(icons::TRASH_2), "excluir plano", p).clicked() {
                ask_delete = true;
            }
        });

        if reorder != 0 {
            proj.reorder_shot(&id, reorder);
        }
        if let Some((scene, pos)) = move_to_scene {
            proj.move_shot_to_scene(&id, scene, pos);
        }
        if duplicate {
            if let Some(copy) = proj.shot(&id).cloned() {
                let new_id = proj.add_shot(copy.scene);
                if let Some(slot) = proj.shot_mut(&new_id) {
                    *slot = film::Shot {
                        id: new_id.clone(),
                        ..copy
                    };
                }
                self.selected_shot = Some(new_id);
            }
        }
        if ask_delete {
            if let Some(s) = proj.shot(&id) {
                let name = if s.description.trim().is_empty() {
                    format!("plano {label}")
                } else {
                    format!("plano {label} · {}", super::short(&s.description, 40))
                };
                self.ask_confirm(
                    ConfirmAction::Shot(id.clone()),
                    format!("excluir {name}?"),
                    "o plano sai da lista e do cronograma. dá para desfazer com ctrl+z.",
                );
            }
        }
    }
}

fn shot_row(
    ui: &mut egui::Ui,
    proj: &FilmProject,
    id: &str,
    label: &str,
    selected: bool,
    p: Palette,
) -> egui::Response {
    let Some(shot) = proj.shot(id) else {
        return ui.allocate_response(egui::vec2(1.0, 1.0), Sense::hover());
    };
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 60.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if selected {
        p.accent_soft
    } else if resp.is_pointer_button_down_on() {
        p.bg_active
    } else if resp.hovered() {
        p.bg_hover
    } else {
        p.bg_secondary
    };
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        8.0,
        fill,
        Stroke::new(1.0_f32, if selected { p.accent_strong } else { p.border }),
        egui::StrokeKind::Inside,
    );
    // barra de prioridade
    let pc = w::priority_color(shot.priority);
    let bar = egui::Rect::from_min_size(
        rect.left_top() + egui::vec2(0.0, 8.0),
        egui::vec2(3.0, rect.height() - 16.0),
    );
    painter.rect_filled(bar, 2.0, mix(p.bg, pc, 0.75));
    // número do plano
    let num = egui::Rect::from_min_size(
        rect.left_top() + egui::vec2(12.0, 14.0),
        egui::vec2(40.0, 32.0),
    );
    painter.rect_filled(num, 6.0, p.bg_active);
    painter.text(
        num.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(13.5, eframe::egui::FontFamily::Name("bold".into())),
        p.text,
    );
    let x = rect.left() + 64.0;
    let right_edge = rect.right() - 14.0;
    // descrição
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
    let desc_font = if shot.description.trim().is_empty() {
        FontId::new(12.5, eframe::egui::FontFamily::Name("italic".into()))
    } else {
        kit::medium(13.5)
    };
    paint_trunc(
        ui,
        &painter,
        egui::pos2(x, rect.top() + 10.0),
        &desc,
        desc_font,
        desc_color,
        (right_edge - x - 86.0).max(60.0),
    );
    // linha de metadados
    let mut meta: Vec<String> = Vec::new();
    if !shot.size.trim().is_empty() {
        meta.push(shot.size.trim().to_string());
    }
    if !shot.lens.trim().is_empty() {
        meta.push(shot.lens.trim().to_string());
    }
    if !shot.movement.trim().is_empty() {
        meta.push(shot.movement.trim().to_string());
    }
    meta.push(format!(
        "{} · {}",
        shot.int_ext.label(),
        shot.day_night.label()
    ));
    if !shot.location.trim().is_empty() {
        meta.push(shot.location.trim().to_string());
    } else {
        meta.push("sem locação".into());
    }
    if shot.pages > 0.0 {
        meta.push(format!("{} pág.", shot.pages_label()));
    }
    let meta_text = meta.join("  ·  ");
    paint_trunc(
        ui,
        &painter,
        egui::pos2(x, rect.top() + 32.0),
        &meta_text,
        FontId::proportional(11.0),
        p.muted,
        (right_edge - x).max(80.0),
    );
    // canto direito: tempo e status
    let mins = if shot.minutes > 0.0 {
        film::minutes_label(shot.minutes)
    } else {
        "—".into()
    };
    painter.text(
        egui::pos2(right_edge, rect.top() + 18.0),
        Align2::RIGHT_CENTER,
        mins,
        FontId::monospace(10.5),
        p.text,
    );
    let sc = w::status_color(shot.status);
    let st_text = shot.status.label();
    let g = ui.fonts_mut(|f| f.layout_no_wrap(st_text.to_string(), kit::medium(10.5), p.muted));
    painter.galley(
        egui::pos2(
            right_edge - g.size().x,
            rect.top() + 38.0 - g.size().y / 2.0,
        ),
        g,
        p.muted,
    );
    painter.circle_filled(
        egui::pos2(
            right_edge - g_width(ui, st_text, p) - 8.0,
            rect.top() + 38.0,
        ),
        3.0,
        sc,
    );
    resp
}

fn g_width(ui: &egui::Ui, text: &str, p: Palette) -> f32 {
    ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), kit::medium(10.5), p.muted))
        .size()
        .x
}

fn paint_trunc(
    ui: &egui::Ui,
    painter: &egui::Painter,
    pos: egui::Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(20.0));
    let g = ui.fonts_mut(|f| f.layout_job(job));
    painter.galley(pos, g, color);
}
