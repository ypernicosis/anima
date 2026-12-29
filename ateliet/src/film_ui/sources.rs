//! Fontes e pesquisa: catálogo dos sete sites, links extras do projeto e o
//! checklist de pré-produção com progresso real.

use super::widgets as w;
use crate::film_mode::{ConfirmAction, FilmMode, FilmOut, Section};
use crate::icons;
use crate::kit;
use crate::theme::Palette;
use crate::vault::Vault;
use ateliet_core::film::{self, FilmProject};
use eframe::egui::{self, FontId, RichText, Sense, Stroke};

impl FilmMode {
    pub(super) fn sources_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let _ = vault;
        let subtitle = "os sete sites que todo cineasta deveria ter à mão e os links que informam este projeto — mais o checklist de pré-produção.".to_string();
        w::section_header(
            ui,
            Section::Sources.kicker(),
            "fontes",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "novo link", p).clicked() {
                    let id = proj.add_link();
                    self.selected_link = Some(id);
                }
            },
        );

        // catálogo embutido dos sete sites
        w::micro(ui, "sete sites para ter à mão", p);
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                for (i, src) in film::SOURCES.iter().enumerate() {
                    if i > 0 {
                        super::widgets::hairline(ui, p);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 15.0, p.accent_soft);
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            src.name.chars().next().unwrap_or('?').to_string(),
                            kit::bold(13.0),
                            p.accent_strong,
                        );
                        ui.add_space(2.0);
                        ui.vertical(|ui| {
                            ui.set_max_width((ui.available_width() - 96.0).max(120.0));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(
                                    RichText::new(src.name).font(kit::bold(13.5)).color(p.text),
                                );
                                w::badge(ui, src.category, w::AZUL_SOMBRA, p);
                            });
                            ui.add(
                                egui::Label::new(
                                    RichText::new(src.what_for)
                                        .font(FontId::proportional(12.0))
                                        .color(p.muted),
                                )
                                .wrap(),
                            );
                            ui.label(
                                RichText::new(src.url)
                                    .font(FontId::monospace(10.5))
                                    .size(10.0)
                                    .color(p.faint),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::quiet(ui, Some(icons::EXTERNAL_LINK), "abrir", p).clicked() {
                                out.push(FilmOut::OpenUrl(src.url.to_string()));
                            }
                            if kit::icon_button_sized(
                                ui,
                                icons::COPY,
                                "copiar link",
                                false,
                                p,
                                28.0,
                                13.0,
                            )
                            .clicked()
                            {
                                ui.ctx().copy_text(src.url.to_string());
                                self.notify(format!("link de {} copiado.", src.name));
                            }
                        });
                    });
                    ui.add_space(8.0);
                }
            });

        // links do projeto
        ui.add_space(16.0);
        w::micro(
            ui,
            &format!("links do projeto · {}", proj.research.links.len()),
            p,
        );
        ui.add_space(6.0);
        if proj.research.links.is_empty() {
            egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).inner_margin(egui::Margin::symmetric(16, 16)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("nenhum link do projeto ainda.").font(kit::medium(12.5)).color(p.text));
                        ui.label(RichText::new("guarde roteiros, festivais com prazo, referências e matérias que informam este filme.").font(FontId::proportional(12.0)).color(p.muted));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::button(ui, Some(icons::PLUS), "adicionar", p).clicked() {
                            let id = proj.add_link();
                            self.selected_link = Some(id);
                        }
                    });
                });
            });
        } else {
            let ids: Vec<String> = proj.research.links.iter().map(|l| l.id.clone()).collect();
            for id in ids {
                let Some(link) = proj.research.links.iter().find(|l| &l.id == &id) else {
                    continue;
                };
                let selected = self.selected_link.as_deref() == Some(id.as_str());
                let title = if link.title.trim().is_empty() {
                    "(sem título)"
                } else {
                    link.title.trim()
                };
                let url = link.url.clone();
                let note = link.note.clone();
                let cat = link.category.clone();
                let fill = if selected {
                    p.accent_soft
                } else {
                    p.bg_secondary
                };
                let _ = egui::Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(
                        1.0_f32,
                        if selected { p.accent_strong } else { p.border },
                    ))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 110.0).max(120.0));
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(title)
                                                    .font(kit::medium(13.0))
                                                    .color(p.text),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .clicked()
                                    {
                                        self.selected_link = Some(id.clone());
                                    }
                                    if !cat.trim().is_empty() {
                                        w::badge(ui, cat.trim(), w::VERDE, p);
                                    }
                                });
                                if !url.trim().is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&url)
                                                .font(FontId::monospace(10.5))
                                                .size(10.5)
                                                .color(p.accent_strong),
                                        )
                                        .truncate(),
                                    );
                                }
                                if !note.trim().is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(super::short(note.trim(), 110))
                                                .font(FontId::proportional(11.5))
                                                .color(p.muted),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    w::open_link_button(ui, &url, p, out);
                                    if kit::icon_button_sized(
                                        ui,
                                        icons::PEN_LINE,
                                        "editar link",
                                        selected,
                                        p,
                                        28.0,
                                        13.0,
                                    )
                                    .clicked()
                                    {
                                        self.selected_link = Some(id.clone());
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(5.0);
            }
        }

        // checklist com progresso real
        ui.add_space(16.0);
        w::micro(ui, "checklist de pré-produção · progresso real", p);
        ui.add_space(6.0);
        egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
            let checks = proj.checklist();
            let overall = proj.checklist_progress();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}%", (overall * 100.0).round() as u32)).font(kit::bold(22.0)).color(p.text));
                ui.vertical(|ui| {
                    ui.label(RichText::new("pronto para gravar").font(kit::medium(12.0)).color(p.text));
                    ui.label(RichText::new("lista de planos, locações, visão e cronograma saem dos dados reais do projeto.").font(FontId::proportional(11.0)).color(p.faint));
                });
            });
            ui.add_space(8.0);
            w::bar(ui, overall, p.accent_strong, p, 5.0);
            ui.add_space(10.0);
            for step in &checks {
                ui.horizontal(|ui| {
                    ui.label(kit::icon(if step.done { icons::CHECK } else { icons::CIRCLE }, 13.0).color(if step.done { p.accent_strong } else { p.faint }));
                    ui.add(
                        egui::Label::new(
                            RichText::new(step.title)
                                .font(kit::medium(12.5))
                                .color(p.text),
                        )
                        .wrap(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("{}%", (step.progress * 100.0).round() as u32)).font(FontId::monospace(10.5)).size(10.5).color(p.muted));
                    });
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add_space(21.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&step.detail)
                                .font(FontId::proportional(11.5))
                                .color(p.muted),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(6.0);
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("hábitos do vídeo 1: usar ferramenta dedicada para a shot list, organizar o scouting, comunicar a visão com referências e montar um cronograma realista.").font(FontId::proportional(11.0)).color(p.faint));
    }

    pub(super) fn sources_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let Some(id) = self
            .selected_link
            .clone()
            .filter(|id| proj.research.links.iter().any(|l| &l.id == id))
        else {
            let mut close = false;
            w::inspector_head(
                ui,
                "fontes · inspetor",
                "pesquisa do projeto",
                p,
                &mut close,
            );
            if close {
                self.show_inspector = false;
            }
            w::body(ui, "o catálogo dos sete sites fica à esquerda. use os links do projeto para guardar roteiros, festivais, matérias e referências com URL e nota.", p);
            ui.add_space(12.0);
            if kit::primary_icon(ui, icons::PLUS, "novo link", p).clicked() {
                let new_id = proj.add_link();
                self.selected_link = Some(new_id);
            }
            ui.add_space(16.0);
            w::micro(ui, "boas práticas", p);
            ui.add_space(4.0);
            for tip in [
                "anote prazos de festivais no link do FilmFreeway",
                "guarde cenas soltas do ShotDeck junto aos cartões de referência",
                "use o IMDb para checar equipe e filmografias",
                "salve roteiros e listas da Black List como estudo",
            ] {
                ui.horizontal(|ui| {
                    ui.label(kit::icon(icons::CIRCLE_DOT, 10.0).color(p.accent_strong));
                    ui.add(
                        egui::Label::new(
                            RichText::new(tip)
                                .font(FontId::proportional(11.5))
                                .color(p.muted),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(3.0);
            }
            return;
        };
        let Some(idx) = proj.research.links.iter().position(|l| l.id == id) else {
            return;
        };
        let mut close = false;
        let heading = {
            let l = &proj.research.links[idx];
            if l.title.trim().is_empty() {
                "link".to_string()
            } else {
                super::short(&l.title, 30)
            }
        };
        w::inspector_head(ui, "pesquisa · link", &heading, p, &mut close);
        if close {
            self.show_inspector = false;
        }
        let mut ask_delete = false;
        let link = &mut proj.research.links[idx];
        w::field_label(ui, "título", p);
        w::input(ui, &mut link.title, "nome do link");
        w::field_label(ui, "URL", p);
        w::input(ui, &mut link.url, "https://…");
        w::open_link_button(ui, &link.url, p, out);
        w::field_label(ui, "categoria", p);
        w::input(
            &mut *ui,
            &mut link.category,
            "festival, roteiro, referência…",
        );
        w::field_label(ui, "nota", p);
        w::textarea(
            ui,
            &mut link.note,
            "prazo, por que importa, o que fazer com isso",
            3,
        );
        ui.add_space(12.0);
        if kit::quiet(ui, Some(icons::TRASH_2), "excluir link", p).clicked() {
            ask_delete = true;
        }
        if ask_delete {
            let title = if link.title.trim().is_empty() {
                "este link".to_string()
            } else {
                format!("\"{}\"", super::short(&link.title, 40))
            };
            self.ask_confirm(
                ConfirmAction::Link(id.clone()),
                format!("excluir {title}?"),
                "o link sai da pesquisa do projeto.",
            );
        }
    }
}
