//! Visão geral: ficha editorial, checklist com progresso real, números do
//! projeto e alertas. O inspetor edita a ficha e a equipe.

use super::widgets as w;
use crate::film_mode::{ConfirmAction, FilmMode, FilmOut, Section};
use crate::icons;
use crate::kit;
use crate::theme::Palette;
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::film::{self, AlertLevel, FilmProject, FilmStatus};
use eframe::egui::{self, FontId, RichText, Sense, Stroke};

impl FilmMode {
    pub(super) fn overview_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        _loc: &Locale,
        out: &mut Vec<FilmOut>,
    ) {
        let checks = proj.checklist();
        let overall = proj.checklist_progress();

        w::section_header(
            ui,
            Section::Overview.kicker(),
            "o filme, por inteiro.",
            "a ficha, os quatro hábitos de pré-produção e o que pede atenção antes de gravar.",
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PEN_LINE, "editar ficha", p).clicked() {
                    self.show_inspector = true;
                }
            },
        );

        // herói editorial
        let frame = egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(26, 22));
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                w::badge(ui, proj.status.label(), super::proj_status_color(proj.status), p);
                if !proj.genre.trim().is_empty() {
                    w::badge(ui, proj.genre.trim(), w::ARDOSIA, p);
                }
                if !proj.aspect.trim().is_empty() {
                    w::badge(ui, proj.aspect.trim(), w::AZUL_SOMBRA, p);
                }
                if proj.target_runtime_min > 0 {
                    w::badge(ui, &format!("{} min alvo", proj.target_runtime_min), w::VERDE, p);
                }
            });
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(proj.title.clone()).font(w::serif(42.0)).color(p.text)).wrap());
            ui.add_space(4.0);
            let logline = if proj.logline.trim().is_empty() { "sem logline ainda — escreva uma ou duas frases que digam do que o filme trata." } else { proj.logline.trim() };
            ui.add(egui::Label::new(RichText::new(logline).font(FontId::proportional(15.0)).color(if proj.logline.trim().is_empty() { p.faint } else { p.muted })).wrap());
            ui.add_space(14.0);
            let mut action: Option<&str> = None;
            ui.horizontal_wrapped(|ui| {
                if kit::button(ui, Some(icons::PEN_LINE), "editar ficha", p).clicked() {
                    action = Some("edit");
                }
                if kit::quiet(ui, Some(icons::COPY), "duplicar filme", p).clicked() {
                    action = Some("dup");
                }
                if kit::quiet(ui, Some(icons::TRASH_2), "excluir filme", p).clicked() {
                    action = Some("del");
                }
                if let Some(fmt) = format_meta(proj) {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(fmt).font(FontId::monospace(10.5)).size(10.5).color(p.faint));
                    });
                }
            });
            match action {
                Some("edit") => self.show_inspector = true,
                Some("dup") => self.duplicate_active(vault, out),
                Some("del") => {
                    self.ask_confirm(ConfirmAction::Project(proj.id.clone()), format!("excluir o filme \"{}\"?", proj.title), "a pasta Filme/<slug> inteira é apagada do cofre, com planos, locações, referências e diárias.");
                }
                _ => {}
            }
        });

        ui.add_space(16.0);
        // checklist de pré-produção (progresso real)
        ui.horizontal(|ui| {
            w::micro(ui, "checklist de pré-produção", p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{}%", (overall * 100.0).round() as u32))
                        .font(kit::bold(13.0))
                        .color(p.accent_strong),
                );
            });
        });
        ui.add_space(6.0);
        w::bar(ui, overall, p.accent_strong, p, 5.0);
        ui.add_space(10.0);
        let gap = 12.0;
        let avail = ui.available_width();
        let cols = w::checklist_cols(avail);
        let card_w = w::grid_cell_width(avail, cols, gap);
        let inner_w = w::card_inner_width(card_w, 12.0);
        let mut jump: Option<Section> = None;
        for (row_idx, row) in checks.chunks(cols).enumerate() {
            if row_idx > 0 {
                ui.add_space(gap);
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (j, step) in row.iter().enumerate() {
                    let i = row_idx * cols + j;
                    let card = ui.allocate_ui_with_layout(
                        egui::vec2(card_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(card_w);
                            egui::Frame::new()
                                .fill(p.bg_secondary)
                                .stroke(Stroke::new(1.0_f32, p.border))
                                .corner_radius(10)
                                .inner_margin(egui::Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.set_width(inner_w);
                                    ui.set_min_height(84.0);
                                    ui.horizontal(|ui| {
                                        let glyph = if step.done {
                                            icons::CHECK
                                        } else {
                                            icons::CIRCLE
                                        };
                                        ui.label(kit::icon(glyph, 14.0).color(if step.done {
                                            p.accent_strong
                                        } else {
                                            p.faint
                                        }));
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(step.title)
                                                    .font(kit::medium(12.5))
                                                    .color(p.text),
                                            )
                                            .wrap(),
                                        );
                                    });
                                    ui.add_space(5.0);
                                    w::bar(
                                        ui,
                                        step.progress,
                                        if step.done {
                                            p.accent_strong
                                        } else {
                                            w::FERRUGEM
                                        },
                                        p,
                                        3.0,
                                    );
                                    ui.add_space(6.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&step.detail)
                                                .font(FontId::proportional(11.5))
                                                .color(p.muted),
                                        )
                                        .wrap(),
                                    );
                                });
                        },
                    );
                    let hit = ui.interact(
                        card.response.rect,
                        ui.make_persistent_id(("proj-step", i)),
                        Sense::click(),
                    );
                    if hit.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if hit.clicked() {
                        jump = Some(match step.id {
                            "shots" => Section::Shots,
                            "locations" => Section::Locations,
                            "look" => Section::Lookbook,
                            _ => Section::Schedule,
                        });
                    }
                }
            });
        }
        if let Some(sec) = jump {
            self.section = sec;
            self.select_defaults();
        }

        // os doze documentos de produção, com progresso derivado
        self.binder_overview_ui(ui, proj, p);

        ui.add_space(16.0);
        // painel de números (uma faixa, sem cartões iguais)
        let totals = proj.shot_totals();
        let approved = proj
            .locations
            .iter()
            .filter(|l| l.status == film::LocationStatus::Approved)
            .count();
        let scheduled = proj.shots.len() - proj.unscheduled_shots().len();
        let stats: Vec<(String, String, &str)> = vec![
            (
                format!("{}", totals.count),
                format!("planos · {} cenas", totals.scenes),
                icons::CLAPPERBOARD,
            ),
            (
                film::minutes_label(totals.minutes),
                "tempo estimado".into(),
                icons::CLOCK,
            ),
            (
                film::pages_label(totals.pages),
                "páginas".into(),
                icons::FILE_TEXT,
            ),
            (
                format!("{scheduled}/{}", totals.count),
                "planos com dia".into(),
                icons::CALENDAR_RANGE,
            ),
            (
                format!("{approved}/{}", proj.locations.len()),
                "locações aprovadas".into(),
                icons::MAP_PIN,
            ),
            (format!("{}", proj.days.len()), "diárias".into(), icons::SUN),
        ];
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(18, 14))
            .show(ui, |ui| {
                let widths = ui.available_width();
                let per_row = if widths >= 760.0 { stats.len() } else { 3 };
                for chunk in stats.chunks(per_row) {
                    ui.horizontal(|ui| {
                        let wcol = (widths - 8.0 * (per_row as f32 - 1.0)) / per_row as f32;
                        for (i, (value, label, glyph)) in chunk.iter().enumerate() {
                            if i > 0 {
                                let (r, _) =
                                    ui.allocate_exact_size(egui::vec2(1.0, 38.0), Sense::hover());
                                ui.painter().vline(
                                    r.center().x,
                                    r.y_range(),
                                    Stroke::new(1.0_f32, p.border),
                                );
                            }
                            ui.vertical(|ui| {
                                ui.set_width((wcol - 12.0).max(60.0));
                                ui.horizontal(|ui| {
                                    ui.label(kit::icon(glyph, 13.0).color(p.accent_strong));
                                    ui.label(
                                        RichText::new(value).font(kit::bold(17.0)).color(p.text),
                                    );
                                });
                                ui.label(
                                    RichText::new(label).font(kit::medium(10.5)).color(p.muted),
                                );
                            });
                        }
                    });
                    ui.add_space(8.0);
                }
            });

        // alertas de validação
        let alerts = proj.validate();
        if !alerts.is_empty() {
            ui.add_space(16.0);
            w::micro(ui, &format!("pontos de atenção · {}", alerts.len()), p);
            ui.add_space(6.0);
            let shown = alerts.len().min(6);
            for alert in alerts.iter().take(shown) {
                let (glyph, color) = match alert.level {
                    AlertLevel::Error => (icons::TRIANGLE_ALERT, p.error),
                    AlertLevel::Warn => (icons::TRIANGLE_ALERT, w::FERRUGEM),
                    AlertLevel::Info => (icons::INFO, p.muted),
                };
                ui.horizontal(|ui| {
                    ui.label(kit::icon(glyph, 13.0).color(color));
                    ui.add(
                        egui::Label::new(
                            RichText::new(&alert.text)
                                .font(FontId::proportional(12.5))
                                .color(p.text),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(3.0);
            }
            if alerts.len() > shown {
                ui.label(
                    RichText::new(format!(
                        "e mais {} aviso(s) nas ferramentas.",
                        alerts.len() - shown
                    ))
                    .font(FontId::proportional(11.5))
                    .color(p.faint),
                );
            }
        }

        // atalho para a próxima pendência real
        let next = checks.iter().find(|c| !c.done);
        if let Some(step) = next {
            ui.add_space(16.0);
            egui::Frame::new()
                .fill(p.accent_soft)
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(kit::icon(icons::TARGET, 15.0).color(p.accent_strong));
                        ui.vertical(|ui| {
                            w::micro(ui, "próximo passo", p);
                            ui.label(
                                RichText::new(format!("{} — {}", step.title, step.detail))
                                    .font(kit::medium(12.5))
                                    .color(p.text),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let sec = match step.id {
                                "shots" => Section::Shots,
                                "locations" => Section::Locations,
                                "look" => Section::Lookbook,
                                _ => Section::Schedule,
                            };
                            if kit::button(ui, Some(icons::ARROW_RIGHT), "ir", p).clicked() {
                                self.section = sec;
                                self.select_defaults();
                            }
                        });
                    });
                });
        }
    }

    pub(super) fn overview_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        _out: &mut Vec<FilmOut>,
    ) {
        let mut close = false;
        w::inspector_head(ui, "visão geral · ficha", "ficha do projeto", p, &mut close);
        if close {
            self.show_inspector = false;
        }
        w::field_label(ui, "título", p);
        w::input(ui, &mut proj.title, "título do filme");
        w::field_label(ui, "status", p);
        egui::ComboBox::from_id_salt("film-proj-status")
            .selected_text(RichText::new(proj.status.label()).color(p.text))
            .width(ui.available_width() - 8.0)
            .show_ui(ui, |ui| {
                for s in FilmStatus::ALL {
                    ui.selectable_value(&mut proj.status, s, s.label());
                }
            });
        w::field_label(ui, "logline", p);
        w::textarea(
            ui,
            &mut proj.logline,
            "do que o filme trata, em duas frases",
            3,
        );
        ui.columns(2, |cols| {
            w::field_label(&mut cols[0], "gênero", p);
            w::input(&mut cols[0], &mut proj.genre, "drama, doc…");
            w::field_label(&mut cols[1], "aspecto", p);
            w::input(&mut cols[1], &mut proj.aspect, "2.39:1");
            w::field_label(&mut cols[0], "formato", p);
            w::input(&mut cols[0], &mut proj.format, "digital 4K · 24 fps");
            w::field_label(&mut cols[1], "duração alvo (min)", p);
            let mut rt = proj.target_runtime_min;
            if cols[1]
                .add(
                    egui::DragValue::new(&mut rt)
                        .range(0..=600)
                        .speed(1.0)
                        .suffix(" min"),
                )
                .changed()
            {
                proj.target_runtime_min = rt;
            }
        });
        ui.columns(2, |cols| {
            w::field_label(&mut cols[0], "orçamento (R$)", p);
            cols[0].add(
                egui::DragValue::new(&mut proj.budget)
                    .range(0.0..=100_000_000.0)
                    .speed(100.0)
                    .custom_formatter(|n, _| format!("R$ {}", fmt_money(n))),
            );
            w::field_label(&mut cols[1], "início", p);
            w::input(&mut cols[1], &mut proj.start_date, "AAAA-MM-DD");
            w::field_label(&mut cols[0], "gravação de", p);
            w::input(&mut cols[0], &mut proj.shoot_start, "AAAA-MM-DD");
            w::field_label(&mut cols[1], "até", p);
            w::input(&mut cols[1], &mut proj.shoot_end, "AAAA-MM-DD");
        });
        w::field_label(ui, "notas de orçamento", p);
        w::textarea(
            ui,
            &mut proj.budget_notes,
            "linhas, reservas, fontes de recurso",
            2,
        );
        w::field_label(ui, "notas gerais", p);
        w::textarea(ui, &mut proj.notes, "o que não pode esquecer", 3);

        ui.add_space(12.0);
        w::hairline(ui, p);
        ui.add_space(8.0);
        w::micro(ui, &format!("equipe · {}", proj.crew.len()), p);
        ui.add_space(4.0);
        let mut remove_crew: Option<usize> = None;
        for (i, member) in proj.crew.iter_mut().enumerate() {
            egui::Frame::new()
                .fill(p.bg_secondary)
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let field_w = (ui.available_width() - 34.0).max(80.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut member.name)
                                .hint_text("nome")
                                .desired_width(field_w)
                                .margin(egui::Margin::symmetric(7, 4)),
                        );
                        if kit::icon_button_sized(
                            ui,
                            icons::X,
                            "remover da equipe",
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
                    ui.columns(2, |cols| {
                        w::input(&mut cols[0], &mut member.role, "papel");
                        w::input(&mut cols[1], &mut member.contact, "contato");
                    });
                });
            ui.add_space(5.0);
        }
        if let Some(i) = remove_crew {
            proj.crew.remove(i);
        }
        let mut add_crew = false;
        ui.horizontal(|ui| {
            let total = ui.available_width();
            let btn_w = 34.0;
            let w1 = ((total - btn_w) * 0.4).max(54.0);
            let w2 = (total - btn_w - w1 - 8.0).max(54.0);
            let r1 = ui.add(
                egui::TextEdit::singleline(&mut self.new_crew_name)
                    .hint_text("nome")
                    .desired_width(w1)
                    .margin(egui::Margin::symmetric(7, 5)),
            );
            let r2 = ui.add(
                egui::TextEdit::singleline(&mut self.new_crew_role)
                    .hint_text("papel")
                    .desired_width(w2)
                    .margin(egui::Margin::symmetric(7, 5)),
            );
            let enter = (r1.lost_focus() || r2.lost_focus())
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if kit::icon_button_sized(ui, icons::PLUS, "adicionar à equipe", false, p, 28.0, 14.0)
                .clicked()
                || enter
            {
                add_crew = true;
            }
        });
        w::field_label(ui, "contato do novo membro (opcional)", p);
        let contact_r = w::input(ui, &mut self.new_crew_contact, "e-mail, telefone…");
        if contact_r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            add_crew = true;
        }
        if add_crew {
            let name = self.new_crew_name.trim().to_string();
            if !name.is_empty() {
                let id = proj.add_crew();
                if let Some(m) = proj.crew_mut(&id) {
                    m.name = name;
                    m.role = self.new_crew_role.trim().to_string();
                    m.contact = self.new_crew_contact.trim().to_string();
                }
            }
            self.new_crew_name.clear();
            self.new_crew_role.clear();
            self.new_crew_contact.clear();
        }
        ui.add_space(10.0);
        w::micro(
            ui,
            &format!("arquivo · {}", proj.rel_path().unwrap_or_default()),
            p,
        );
    }
}

fn fmt_money(v: f64) -> String {
    let n = v.round() as i64;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

fn format_meta(p: &FilmProject) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if !p.format.trim().is_empty() {
        parts.push(p.format.trim().to_string());
    }
    if !p.aspect.trim().is_empty() && !parts.iter().any(|x| x.contains(p.aspect.trim())) {
        parts.push(p.aspect.trim().to_string());
    }
    if !p.start_date.trim().is_empty() {
        parts.push(format!("início {}", p.start_date.trim()));
    }
    if !p.shoot_start.trim().is_empty() {
        let end = if p.shoot_end.trim().is_empty() {
            String::new()
        } else {
            format!(" → {}", p.shoot_end.trim())
        };
        parts.push(format!("gravação {}{end}", p.shoot_start.trim()));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" · "))
    }
}
