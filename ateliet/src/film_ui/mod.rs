//! Orquestração visual do modo Filme: barra do modo, abas numeradas, painel
//! inspetor contextual, área central e modais. As telas ficam nos submódulos.

pub(super) mod documents;
pub(super) mod locations;
pub(super) mod lookbook;
pub(super) mod overview;
pub(super) mod schedule;
pub(super) mod shots;
pub(super) mod sources;
pub(super) mod widgets;

use crate::film_mode::{ConfirmAction, FilmMode, FilmOut, Section};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette};
use crate::vault::Vault;
use ateliet_core::datefmt::{self, Locale};
use ateliet_core::film::FilmProject;
use eframe::egui::{self, Align2, FontId, RichText, Sense, Stroke};
use std::time::{Duration, Instant};
use widgets as w;

/// Quanto tempo depois da última edição o filme é gravado no cofre.
const AUTOSAVE_DEBOUNCE: Duration = Duration::from_millis(650);

impl FilmMode {
    /// Desenha o modo Filme inteiro. Veja a documentação do módulo para a
    /// assinatura e o wiring no App.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        vault: &Vault,
        p: Palette,
        locale: &str,
    ) -> Vec<FilmOut> {
        let mut out: Vec<FilmOut> = Vec::new();
        // Sobre wallpaper, o texto secundário ganha um passo de tinta para
        // continuar legível sobre os véus dos painéis.
        let mut p = p;
        if p.wallpaper {
            let ink = if p.dark {
                egui::Color32::from_rgb(0xf2, 0xf2, 0xef)
            } else {
                egui::Color32::from_rgb(0x10, 0x10, 0x18)
            };
            p.muted = mix(p.muted, ink, 0.24);
            p.faint = p.muted;
        }
        if !self.loaded || self.root.as_deref() != Some(vault.root.as_path()) {
            let keep_section = self.section;
            self.reload(vault);
            self.section = keep_section;
            self.select_defaults();
        }
        let loc = datefmt::locale(if locale.to_ascii_lowercase().starts_with("pt") {
            locale
        } else {
            "pt"
        });

        // trabalha numa cópia local para permitir &mut self e &mut projeto
        // juntos; ações que trocam/excluem o projeto incrementam `rev` e o
        // self.project passa a ser a versão autoritativa.
        let rev = self.rev;
        let mut project = self.project.clone();
        self.frame_ui(ui, vault, p, loc, &mut project, &mut out);
        if self.rev == rev {
            self.project = project;
        }

        // detecta qualquer mudança comparando o JSON saneado
        if let Some(proj) = &self.project {
            let json = proj.to_json();
            if json != self.seen_json {
                self.seen_json = json;
                self.dirty = true;
                self.last_edit = Some(Instant::now());
                self.save_error = None;
            }
            if self.dirty {
                let due = self
                    .last_edit
                    .is_some_and(|t| t.elapsed() >= AUTOSAVE_DEBOUNCE);
                if due {
                    self.flush(vault);
                } else {
                    let wait = self
                        .last_edit
                        .map(|t| AUTOSAVE_DEBOUNCE.saturating_sub(t.elapsed()))
                        .unwrap_or(Duration::from_millis(120));
                    ui.ctx()
                        .request_repaint_after(wait.max(Duration::from_millis(40)));
                }
            }
            if self.saved_at.is_some_and(|t| t.elapsed().as_secs() > 4) && !self.dirty {
                // mantém o rótulo "salvo" discreto; não precisa repintar
            }
        }

        self.keys(ui.ctx(), vault, &mut out);
        if out.iter().any(|o| matches!(o, FilmOut::Close)) {
            self.flush(vault);
        }

        if let Some((text, when)) = self.notice.take() {
            if when.elapsed() < Duration::from_secs(5) {
                out.push(FilmOut::Toast(text));
            }
        }
        out
    }

    fn frame_ui(
        &mut self,
        ui: &mut egui::Ui,
        vault: &Vault,
        p: Palette,
        loc: &Locale,
        project: &mut Option<FilmProject>,
        out: &mut Vec<FilmOut>,
    ) {
        let ctx = ui.ctx().clone();
        let width = ctx.input(|i| i.viewport_rect()).width();
        let rail_visible = self.rail_open && width >= 980.0;
        let chrome_fill = if p.wallpaper {
            egui::Color32::TRANSPARENT
        } else {
            p.bg_secondary
        };
        let page_fill = if p.wallpaper {
            egui::Color32::TRANSPARENT
        } else {
            p.bg
        };

        // barra do modo (54 px)
        let mut close = false;
        let mut toggle_inspector = false;
        let mut toggle_rail = false;
        let mut pick_section: Option<Section> = None;
        egui::Panel::top("film-head")
            .exact_size(54.0)
            .frame(
                egui::Frame::new()
                    .fill(chrome_fill)
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 12,
                        top: 8,
                        bottom: 8,
                    }),
            )
            .show(ui, |ui| {
                w::header_backdrop(ui, p);
                let clip = ui.clip_rect();
                ui.painter().hline(
                    clip.x_range(),
                    clip.bottom() - 0.5,
                    Stroke::new(1.0_f32, p.border),
                );
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 14.0, p.accent_soft);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        icons::CLAPPERBOARD,
                        kit::icon_font(15.0),
                        p.accent_strong,
                    );
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Filme").font(kit::bold(16.0)).color(p.text));
                        if width >= 1120.0 {
                            ui.label(
                                RichText::new("pré-produção · do roteiro à diária")
                                    .font(kit::medium(9.5))
                                    .color(p.faint),
                            );
                        }
                    });
                    ui.add_space(10.0);
                    let cur_section = self.section;
                    if width >= 980.0
                        && kit::icon_button(
                            ui,
                            icons::PANEL_LEFT,
                            "Mostrar ou esconder o índice de documentos",
                            rail_visible,
                            p,
                        )
                        .clicked()
                    {
                        toggle_rail = true;
                    }
                    if !rail_visible {
                        let nav_btn = ui.add(
                            egui::Button::new(documents::nav_button_job(
                                cur_section.icon(),
                                cur_section.label(),
                                icons::CHEVRON_DOWN,
                                p,
                            ))
                            .fill(p.bg)
                            .stroke(Stroke::new(1.0_f32, p.border))
                            .corner_radius(7.0)
                            .min_size(egui::vec2(0.0, 30.0)),
                        );
                        if nav_btn.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        egui::Popup::from_toggle_button_response(&nav_btn)
                            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                            .show(|ui| {
                                ui.set_min_width(264.0);
                                ui.set_max_width(300.0);
                                if let Some(sec) =
                                    documents::section_menu(ui, cur_section, self.project.as_ref(), p)
                                {
                                    pick_section = Some(sec);
                                }
                            });
                    }
                    ui.add_space(10.0);
                    let mut switch_to: Option<String> = None;
                    let mut open_new = false;
                    let title = self
                        .project
                        .as_ref()
                        .map(|x| x.title.clone())
                        .unwrap_or_else(|| "nenhum filme".into());
                    let status = self
                        .project
                        .as_ref()
                        .map(|x| x.status.label())
                        .unwrap_or("");
                    let picker_label = format!(
                        "{}  {}  {}",
                        icons::CLAPPERBOARD,
                        short(&title, 28),
                        icons::CHEVRON_DOWN
                    );
                    let pick = ui.add(
                        egui::Button::new(
                            RichText::new(picker_label)
                                .font(kit::medium(12.5))
                                .color(p.text),
                        )
                        .fill(p.bg)
                        .stroke(Stroke::new(1.0_f32, p.border_strong))
                        .corner_radius(7.0)
                        .min_size(egui::vec2(0.0, 32.0)),
                    );
                    if pick.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    egui::Popup::from_toggle_button_response(&pick)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                        .show(|ui| {
                            ui.set_min_width(288.0);
                            w::micro(ui, "filmes no cofre", p);
                            ui.add_space(4.0);
                            if self.summaries.is_empty() {
                                ui.label(
                                    RichText::new("nenhum filme ainda.")
                                        .font(FontId::proportional(12.0))
                                        .color(p.muted),
                                );
                            }
                            for s in &self.summaries {
                                let active = self.project.as_ref().is_some_and(|p| p.id == s.id);
                                let fill = if active {
                                    p.accent_soft
                                } else {
                                    egui::Color32::TRANSPARENT
                                };
                                let resp = ui.add(
                                    egui::Button::new(
                                        RichText::new(format!(
                                            "{}   {}  ·  {} planos  ·  {}%",
                                            s.title,
                                            s.status.label(),
                                            s.shots,
                                            s.progress
                                        ))
                                        .font(kit::medium(12.0))
                                        .color(p.text),
                                    )
                                    .fill(fill)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(6.0)
                                    .min_size(egui::vec2(280.0, 30.0)),
                                );
                                if resp.clicked() && !active {
                                    switch_to = Some(s.id.clone());
                                }
                            }
                            ui.add_space(4.0);
                            kit::hairline(ui, p);
                            ui.add_space(4.0);
                            if kit::quiet(ui, Some(icons::PLUS), "novo filme…", p).clicked() {
                                open_new = true;
                            }
                            let _ = status;
                        });
                    if let Some(id) = switch_to {
                        self.switch_project(vault, &id);
                        if let Some(p2) = &self.project {
                            *project = Some(p2.clone());
                        }
                    }
                    if open_new {
                        self.open_new_project_dialog();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if kit::icon_button(ui, icons::X, "Voltar (Esc)", false, p).clicked() {
                            close = true;
                        }
                        let has_project = project.is_some();
                        if kit::icon_button(
                            ui,
                            icons::PANEL_RIGHT,
                            "Mostrar ou esconder o painel",
                            self.show_inspector,
                            p,
                        )
                        .clicked()
                        {
                            toggle_inspector = true;
                        }
                        if has_project {
                            let mut do_undo = false;
                            let mut export_action: Option<&'static str> = None;
                            let export_btn = ui.add(
                                egui::Button::new(
                                    RichText::new(format!("{}  exportar", icons::DOWNLOAD))
                                        .font(kit::medium(11.5))
                                        .color(p.muted),
                                )
                                .frame(false)
                                .min_size(egui::vec2(0.0, 28.0)),
                            );
                            egui::Popup::from_toggle_button_response(&export_btn)
                                .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                                .show(|ui| {
                                    ui.set_min_width(236.0);
                                    w::micro(ui, "exportar para Filme/<slug>/exports", p);
                                    ui.add_space(4.0);
                                    for (label, key) in [
                                        ("roteiro · markdown", "script-md"),
                                        ("decupagem · markdown", "breakdown-md"),
                                        ("orçamento · markdown", "budget-md"),
                                        ("lista de planos · markdown", "shots-md"),
                                        ("lista de planos · csv", "shots-csv"),
                                        ("storyboard · markdown", "storyboard-md"),
                                        ("cronograma completo · markdown", "schedule-md"),
                                        ("call sheet do dia em foco · markdown", "call-md"),
                                        ("equipamentos · markdown", "equipment-md"),
                                        ("acordos de locação · markdown", "location-agreements-md"),
                                        ("autorizações de imagem · markdown", "talent-md"),
                                        ("memorandos de equipe · markdown", "crew-md"),
                                        ("locações · markdown", "locations-md"),
                                        ("visão e referências · markdown", "look-md"),
                                        ("fontes e checklist · markdown", "sources-md"),
                                    ] {
                                        if kit::menu_item(ui, icons::FILE_TEXT, label, p) {
                                            export_action = Some(key);
                                        }
                                    }
                                });
                            if let Some(key) = export_action {
                                self.run_export(vault, key, out);
                            }
                            if !self.undo.is_empty()
                                && kit::icon_button(
                                    ui,
                                    icons::UNDO_2,
                                    "Desfazer (Ctrl+Z)",
                                    false,
                                    p,
                                )
                                .clicked()
                            {
                                do_undo = true;
                            }
                            if do_undo {
                                self.undo(out);
                                if let Some(p2) = &self.project {
                                    *project = Some(p2.clone());
                                }
                            }
                            // indicador de gravação
                            if let Some(err) = &self.save_error {
                                ui.label(
                                    RichText::new(format!(
                                        "{}  erro ao salvar",
                                        icons::TRIANGLE_ALERT
                                    ))
                                    .font(kit::medium(10.5))
                                    .color(p.error),
                                )
                                .on_hover_text(err.clone());
                            } else if self.dirty {
                                ui.label(
                                    RichText::new("salvando…")
                                        .font(kit::medium(10.5))
                                        .color(p.faint),
                                );
                            } else if self.saved_at.is_some() {
                                ui.label(
                                    RichText::new(format!("{}  salvo", icons::CHECK))
                                        .font(kit::medium(10.5))
                                        .color(p.faint),
                                );
                            }
                        }
                    });
                });
            });
        if toggle_inspector {
            self.show_inspector = !self.show_inspector;
        }
        if toggle_rail {
            self.rail_open = !self.rail_open;
        }
        if let Some(sec) = pick_section {
            if self.section != sec {
                self.section = sec;
                self.select_defaults();
            }
        }
        if close {
            self.confirm = None;
            self.new_project = None;
            out.push(FilmOut::Close);
            return;
        }

        // projeto inexistente: estado vazio global
        if project.is_none() {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(page_fill)).show(ui, |ui| {
                w::page_backdrop(ui, p);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let max_w = 760.0;
                    let avail = ui.available_width();
                    let side = ((avail - max_w) / 2.0).max(16.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width((avail - side * 2.0).clamp(280.0, max_w));
                            ui.add_space(70.0);
                            w::micro(ui, "filme · pré-produção", p);
                            ui.add_space(6.0);
                            ui.label(RichText::new("nenhum filme ainda.").font(w::serif(42.0)).color(p.text));
                            ui.add_space(8.0);
                            w::body(ui, "crie o primeiro filme para organizar os doze documentos de produção — do roteiro ao call sheet — num só projeto do cofre. tudo fica em Filme/<slug>/filme.json.", p);
                            ui.add_space(18.0);
                            if kit::primary_icon(ui, icons::PLUS, "criar primeiro filme", p).clicked() {
                                self.open_new_project_dialog();
                            }
                            ui.add_space(18.0);
                            ui.label(RichText::new("atalhos: 1–9 documentos · [ ] anterior/próximo · n novo · delete remover · ctrl+z desfazer").font(FontId::monospace(10.5)).size(10.5).color(p.faint));
                            ui.add_space(40.0);
                        });
                    });
                });
            });
            self.overlays(ui.ctx(), vault, p, project, out);
            return;
        }

        // índice lateral de documentos (some em janelas estreitas; o
        // seletor da barra superior assume)
        let show_inspector = self.show_inspector;
        // com os dois painéis abertos em janelas médias, estreita um pouco
        // cada um para a área central respirar
        let both_sides = rail_visible && show_inspector;
        let rail_w = if both_sides && width < 1200.0 { 188.0 } else { 208.0 };
        let inspector_w = if both_sides && width < 1200.0 { 300.0 } else { 326.0 };
        if rail_visible {
            egui::Panel::left("film-rail")
                .exact_size(rail_w)
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    egui::Frame::new().fill(chrome_fill).inner_margin(egui::Margin {
                        left: 10,
                        right: 8,
                        top: 10,
                        bottom: 10,
                    }),
                )
                .show(ui, |ui| {
                    w::rail_backdrop(ui, p);
                    let clip = ui.clip_rect();
                    ui.painter().vline(
                        clip.right() - 0.5,
                        clip.y_range(),
                        Stroke::new(1.0_f32, p.border),
                    );
                    self.rail_ui(ui, p);
                });
        }

        // inspetor contextual (em janelas estreitas vira o único editor; não
        // o escondemos abaixo de um breakpoint)
        if show_inspector {
            egui::Panel::right("film-inspector")
                .exact_size(inspector_w)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(chrome_fill).inner_margin(egui::Margin {
                    left: 16,
                    right: 14,
                    top: 14,
                    bottom: 12,
                }))
                .show(ui, |ui| {
                    w::inspector_backdrop(ui, p);
                    let clip = ui.clip_rect();
                    ui.painter().vline(
                        clip.left() + 0.5,
                        clip.y_range(),
                        Stroke::new(1.0_f32, p.border),
                    );
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if let Some(proj) = project.as_mut() {
                                // IDs de widgets/undo de texto por projeto,
                                // seção e item selecionado: impede que o
                                // Undoer de um plano vaze para outro.
                                let scope = format!(
                                    "film-inspector|{}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                                    proj.id,
                                    self.section,
                                    self.selected_shot.as_deref().unwrap_or(""),
                                    self.selected_location.as_deref().unwrap_or(""),
                                    self.selected_card.as_deref().unwrap_or(""),
                                    self.selected_day.as_deref().unwrap_or(""),
                                    self.selected_link.as_deref().unwrap_or(""),
                                    self.selected_scene.as_deref().unwrap_or(""),
                                    self.selected_budget_item.as_deref().unwrap_or(""),
                                    self.selected_equipment.as_deref().unwrap_or(""),
                                    self.selected_cast.as_deref().unwrap_or(""),
                                    self.selected_crew.as_deref().unwrap_or(""),
                                    self.selected_frame.as_deref().unwrap_or(""),
                                    proj.title,
                                );
                                ui.push_id(scope, |ui| match self.section {
                                    Section::Overview => {
                                        self.overview_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Script => {
                                        self.script_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Breakdown => {
                                        self.breakdown_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Budget => {
                                        self.budget_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Shots => self.shots_inspector(ui, proj, p, vault, out),
                                    Section::Storyboard => {
                                        self.storyboard_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Equipment => {
                                        self.equipment_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Locations => {
                                        self.locations_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::CallSheet => {
                                        self.call_sheet_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Talent => {
                                        self.talent_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Crew => {
                                        self.crew_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Lookbook => {
                                        self.lookbook_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Schedule => {
                                        self.schedule_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Sources => {
                                        self.sources_inspector(ui, proj, p, vault, out)
                                    }
                                });
                            }
                        });
                });
        }

        // área central
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(page_fill))
            .show(ui, |ui| {
                w::page_backdrop(ui, p);
                let salt = format!(
                    "film:{}:{:?}",
                    project.as_ref().map(|p| p.id.as_str()).unwrap_or(""),
                    self.section
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(salt)
                    .show(ui, |ui| {
                        let Some(proj) = project.as_mut() else { return };
                        let avail = ui.available_width();
                        let max_w = match self.section {
                            Section::Overview => 1040.0,
                            Section::Shots | Section::Locations | Section::Lookbook => 1100.0,
                            Section::Schedule | Section::Storyboard | Section::CallSheet => 1220.0,
                            Section::Budget | Section::Equipment => 1160.0,
                            _ => 1080.0,
                        };
                        let margin = if avail < 720.0 {
                            14.0
                        } else if avail < 1100.0 {
                            22.0
                        } else {
                            34.0
                        };
                        let cw = (avail - margin * 2.0).max(120.0).min(max_w);
                        let side = ((avail - cw) * 0.5).max(0.0);
                        ui.horizontal_top(|ui| {
                            ui.add_space(side);
                            ui.vertical(|ui| {
                                ui.set_width(cw);
                                ui.set_max_width(cw);
                                ui.add_space(18.0);
                                match self.section {
                                    Section::Overview => {
                                        self.overview_ui(ui, proj, p, vault, loc, out)
                                    }
                                    Section::Script => self.script_ui(ui, proj, p, vault, out),
                                    Section::Breakdown => self.breakdown_ui(ui, proj, p, vault, out),
                                    Section::Budget => self.budget_ui(ui, proj, p, vault, out),
                                    Section::Shots => self.shots_ui(ui, proj, p, vault, loc, out),
                                    Section::Storyboard => {
                                        self.storyboard_ui(ui, proj, p, vault, out)
                                    }
                                    Section::Equipment => {
                                        self.equipment_ui(ui, proj, p, vault, out)
                                    }
                                    Section::Locations => {
                                        self.locations_ui(ui, proj, p, vault, out)
                                    }
                                    Section::CallSheet => {
                                        self.call_sheet_ui(ui, proj, p, vault, out)
                                    }
                                    Section::Talent => self.talent_ui(ui, proj, p, vault, out),
                                    Section::Crew => self.crew_ui(ui, proj, p, vault, out),
                                    Section::Lookbook => self.lookbook_ui(ui, proj, p, vault, out),
                                    Section::Schedule => self.schedule_ui(ui, proj, p, vault, out),
                                    Section::Sources => self.sources_ui(ui, proj, p, vault, out),
                                }
                                ui.add_space(10.0);
                                w::hairline(ui, p);
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(
                                        "1–9 documentos · [ ] anterior/próximo · n novo · delete remover · ctrl+z desfazer",
                                    )
                                    .font(FontId::monospace(10.5))
                                    .size(10.0)
                                    .color(p.faint),
                                );
                                ui.add_space(26.0);
                            });
                        });
                    });
            });

        self.overlays(&ctx, vault, p, project, out);
    }

    pub(crate) fn run_export(&mut self, vault: &Vault, key: &str, out: &mut Vec<FilmOut>) {
        let Some(p) = &self.project else { return };
        let (name, content) = match key {
            "script-md" => ("roteiro.md", p.export_script_md()),
            "breakdown-md" => ("decupagem.md", p.export_breakdown_md()),
            "budget-md" => ("orcamento.md", p.export_budget_md()),
            "storyboard-md" => ("storyboard.md", p.export_storyboard_md()),
            "equipment-md" => ("equipamentos.md", p.export_equipment_md()),
            "location-agreements-md" => {
                ("acordos-de-locacao.md", p.export_location_agreements_md())
            }
            "talent-md" => ("autorizacoes-de-imagem.md", p.export_talent_md()),
            "crew-md" => ("memorandos-de-equipe.md", p.export_crew_md()),
            "shots-md" => ("lista-de-planos.md", p.export_shot_list_md()),
            "shots-csv" => ("lista-de-planos.csv", p.export_shot_list_csv()),
            "locations-md" => ("locacoes.md", p.export_locations_md()),
            "look-md" => ("referencias.md", p.export_lookbook_md()),
            "schedule-md" => ("cronograma.md", p.export_schedule_md()),
            "call-md" => {
                let Some(day) = self
                    .selected_day
                    .clone()
                    .or_else(|| p.days.first().map(|d| d.id.clone()))
                else {
                    self.notify("crie uma diária antes de exportar o call sheet.");
                    return;
                };
                match p.export_call_sheet_md(&day) {
                    Some(md) => ("call-sheet.md", md),
                    None => {
                        self.notify("diária não encontrada.");
                        return;
                    }
                }
            }
            "sources-md" => ("fontes.md", p.export_sources_md()),
            _ => return,
        };
        self.export(vault, name, &content, out);
    }

    fn keys(&mut self, ctx: &egui::Context, vault: &Vault, out: &mut Vec<FilmOut>) {
        if !self.keys_enabled {
            return;
        }
        if self.confirm.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.confirm = None;
            }
            // Com a confirmação aberta, o desfazer não pode mudar o modelo
            // por trás do modal e deixar a ação pendente sobre outro estado.
            let _ = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
            return;
        }
        if self.new_project.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.new_project = None;
            }
            let _ = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
            return;
        }
        if ctx.any_popup_open() {
            return;
        }
        // Cmd/Ctrl+S salva mesmo com um campo de texto focado.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            if self.flush(vault) {
                self.notify("salvo.");
            } else {
                self.notify("não foi possível salvar; tente de novo.");
            }
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if self.storyboard_picker {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.storyboard_picker = false;
            }
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            if self.flush(vault) {
                out.push(FilmOut::Close);
            } else {
                self.notify("não foi possível salvar; saída cancelada.");
            }
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
            self.undo(out);
            return;
        }
        // Com qualquer widget focado (chip, DragValue, botão…), teclas simples
        // como números, N e Delete/Backspace pertencem ao widget — não podem
        // apagar o item selecionado atrás.
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        for (i, key) in [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ]
        .into_iter()
        .enumerate()
        {
            if ctx.input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, key)) {
                if let Some(sec) = Section::ALL.get(i) {
                    self.section = *sec;
                    self.select_defaults();
                }
                return;
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::OpenBracket)) {
            let idx = self.section.index();
            let next = (idx + Section::ALL.len() - 1) % Section::ALL.len();
            self.section = Section::ALL[next];
            self.select_defaults();
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::CloseBracket)) {
            let idx = self.section.index();
            let next = (idx + 1) % Section::ALL.len();
            self.section = Section::ALL[next];
            self.select_defaults();
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::N)) {
            self.shortcut_new(ctx);
            return;
        }
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
        }) {
            self.shortcut_delete();
        }
    }

    fn shortcut_new(&mut self, ctx: &egui::Context) {
        if self.project.is_none() {
            self.open_new_project_dialog();
            ctx.request_repaint();
            return;
        }
        match self.section {
            Section::Overview => {
                self.open_new_project_dialog();
            }
            Section::Script => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_scene();
                    self.selected_scene = Some(id);
                }
            }
            Section::Breakdown => {
                if let Some(p) = self.project.as_mut() {
                    if p.script.scenes.is_empty() {
                        let id = p.add_scene();
                        self.selected_scene = Some(id);
                    } else if self.selected_scene.is_none() {
                        self.selected_scene = p.script.scenes.first().map(|s| s.id.clone());
                    }
                }
            }
            Section::Budget => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_budget_item();
                    self.selected_budget_item = Some(id);
                }
            }
            Section::Shots => {
                if let Some(p) = self.project.as_mut() {
                    let scene = self
                        .selected_shot
                        .as_ref()
                        .and_then(|id| p.shot(id))
                        .map(|s| s.scene)
                        .unwrap_or_else(|| p.shots.iter().map(|s| s.scene).max().unwrap_or(1));
                    let id = p.add_shot(scene);
                    self.selected_shot = Some(id);
                }
            }
            Section::Storyboard => {
                self.storyboard_picker = true;
            }
            Section::Equipment => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_equipment();
                    self.selected_equipment = Some(id);
                }
            }
            Section::Locations => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_location("Nova locação");
                    self.selected_location = Some(id);
                }
            }
            Section::CallSheet => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_day();
                    self.selected_day = Some(id);
                }
            }
            Section::Talent => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_cast();
                    self.selected_cast = Some(id);
                }
            }
            Section::Crew => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_crew();
                    self.selected_crew = Some(id);
                }
            }
            Section::Lookbook => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_card();
                    self.selected_card = Some(id);
                }
            }
            Section::Schedule => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_day();
                    self.selected_day = Some(id);
                }
            }
            Section::Sources => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_link();
                    self.selected_link = Some(id);
                }
            }
        }
        ctx.request_repaint();
    }

    pub(crate) fn shortcut_delete(&mut self) {
        let Some(p) = self.project.as_ref() else {
            return;
        };
        match self.section {
            Section::Shots => {
                if let Some(id) = self.selected_shot.clone() {
                    if let Some(s) = p.shot(&id) {
                        let name = if s.description.trim().is_empty() {
                            format!("plano {}", p.shot_label(&id))
                        } else {
                            format!(
                                "plano {} · {}",
                                p.shot_label(&id),
                                short(&s.description, 40)
                            )
                        };
                        self.ask_confirm(
                            ConfirmAction::Shot(id),
                            format!("excluir {name}?"),
                            "o plano sai da lista e do cronograma. dá para desfazer com ctrl+z.",
                        );
                    }
                }
            }
            Section::Locations => {
                if let Some(id) = self.selected_location.clone() {
                    if let Some(l) = p.location(&id) {
                        self.ask_confirm(ConfirmAction::Location(id), format!("excluir a locação {}?", short(&l.name, 40)), "a locação sai do scouting; os planos que citam o nome continuam iguais.");
                    }
                }
            }
            Section::Lookbook => {
                if let Some(id) = self.selected_card.clone() {
                    if let Some(c) = p.look.cards.iter().find(|c| c.id == id) {
                        let name = if c.caption.trim().is_empty() {
                            "esta referência".to_string()
                        } else {
                            format!("\"{}\"", short(&c.caption, 40))
                        };
                        self.ask_confirm(
                            ConfirmAction::Card(id),
                            format!("excluir {name}?"),
                            "o cartão sai do lookbook. dá para desfazer com ctrl+z.",
                        );
                    }
                }
            }
            Section::Schedule | Section::CallSheet => {
                if let Some(id) = self.selected_day.clone() {
                    if let Some(d) = p.day(&id) {
                        self.ask_confirm(
                            ConfirmAction::Day(id),
                            format!("excluir {}?", d.label),
                            "os planos do dia voltam para \"sem dia\"; nenhum plano é apagado.",
                        );
                    }
                }
            }
            Section::Script | Section::Breakdown => {
                if let Some(id) = self.selected_scene.clone() {
                    if let Some(sc) = p.scene(&id) {
                        let title = if sc.heading.trim().is_empty() {
                            format!("cena {}", sc.number)
                        } else {
                            format!("cena {} · {}", sc.number, short(&sc.heading, 36))
                        };
                        self.ask_confirm(
                            ConfirmAction::Scene(id),
                            format!("excluir {title}?"),
                            "a cena sai do roteiro e da decupagem. dá para desfazer com ctrl+z.",
                        );
                    }
                }
            }
            Section::Budget => {
                if let Some(id) = self.selected_budget_item.clone() {
                    if let Some(item) = p.budget_doc.items.iter().find(|i| i.id == id) {
                        let label = if item.description.trim().is_empty() {
                            "esta linha".to_string()
                        } else {
                            format!("a linha \"{}\"", short(&item.description, 40))
                        };
                        self.ask_confirm(
                            ConfirmAction::BudgetItem(id),
                            format!("excluir {label}?"),
                            "a linha sai do orçamento. dá para desfazer com ctrl+z.",
                        );
                    }
                }
            }
            Section::Equipment => {
                if let Some(id) = self.selected_equipment.clone() {
                    if let Some(item) = p.equipment.items.iter().find(|i| i.id == id) {
                        let label = if item.name.trim().is_empty() {
                            "este equipamento".to_string()
                        } else {
                            format!("\"{}\"", short(&item.name, 40))
                        };
                        self.ask_confirm(
                            ConfirmAction::Equipment(id),
                            format!("excluir {label}?"),
                            "o item sai da lista de equipamentos.",
                        );
                    }
                }
            }
            Section::Talent => {
                if let Some(id) = self.selected_cast.clone() {
                    if let Some(c) = p.cast.iter().find(|c| c.id == id) {
                        let label = if c.name.trim().is_empty() {
                            "este integrante".to_string()
                        } else {
                            format!("\"{}\"", short(&c.name, 40))
                        };
                        self.ask_confirm(
                            ConfirmAction::Cast(id),
                            format!("excluir {label}?"),
                            "o integrante sai do elenco e das autorizações.",
                        );
                    }
                }
            }
            Section::Crew => {
                if let Some(id) = self.selected_crew.clone() {
                    if let Some(m) = p.crew.iter().find(|m| m.id == id) {
                        let label = if m.name.trim().is_empty() {
                            "este membro".to_string()
                        } else {
                            format!("\"{}\"", short(&m.name, 40))
                        };
                        self.ask_confirm(
                            ConfirmAction::Crew(id),
                            format!("excluir {label}?"),
                            "o membro sai da equipe e dos memorandos.",
                        );
                    }
                }
            }
            Section::Storyboard => {
                if let Some(id) = self.selected_frame.clone() {
                    if let Some(f) = p.storyboard.frames.iter().find(|f| f.id == id) {
                        self.ask_confirm(
                            ConfirmAction::Frame(id),
                            format!("excluir o quadro {} do storyboard?", f.number),
                            "o quadro sai da prancha do filme; o arquivo original do Techne não muda.",
                        );
                    }
                }
            }
            Section::Sources => {
                if let Some(id) = self.selected_link.clone() {
                    if let Some(l) = p.research.links.iter().find(|l| l.id == id) {
                        let name = if l.title.trim().is_empty() {
                            "este link".to_string()
                        } else {
                            format!("\"{}\"", short(&l.title, 40))
                        };
                        self.ask_confirm(
                            ConfirmAction::Link(id),
                            format!("excluir {name}?"),
                            "o link sai da pesquisa do projeto.",
                        );
                    }
                }
            }
            Section::Overview => {}
        }
    }

    fn overlays(
        &mut self,
        ctx: &egui::Context,
        vault: &Vault,
        p: Palette,
        project: &mut Option<FilmProject>,
        out: &mut Vec<FilmOut>,
    ) {
        // confirmação de exclusão
        if self.confirm.is_some() {
            kit::scrim(ctx, p);
            modal_blocker(ctx);
            let mut confirm_now = false;
            let mut cancel = false;
            if let Some(c) = &self.confirm {
                egui::Window::new(RichText::new("confirmar").font(kit::bold(15.0)))
                    .id(egui::Id::unique("film-confirm"))
                    .order(egui::Order::Foreground)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .collapsible(false)
                    .resizable(false)
                    .title_bar(false)
                    .default_width(420.0)
                    .frame(
                        egui::Frame::window(&ctx.global_style())
                            .fill(p.bg)
                            .stroke(Stroke::new(1.0_f32, p.border_strong))
                            .corner_radius(12)
                            .inner_margin(egui::Margin::symmetric(20, 18)),
                    )
                    .show(ctx, |ui| {
                        ui.set_width(360.0);
                        ui.label(RichText::new(&c.title).font(kit::bold(15.5)).color(p.text));
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&c.detail)
                                    .font(FontId::proportional(12.5))
                                    .color(p.muted),
                            )
                            .wrap(),
                        );
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            if kit::danger(ui, "excluir", p).clicked() {
                                confirm_now = true;
                            }
                            if kit::button(ui, None, "cancelar", p).clicked() {
                                cancel = true;
                            }
                        });
                    });
            }
            if cancel {
                self.confirm = None;
            }
            if confirm_now {
                self.apply_confirm(vault, out);
                *project = self.project.clone();
            }
        }

        // novo filme
        if self.new_project.is_some() && self.confirm.is_none() {
            kit::scrim(ctx, p);
            modal_blocker(ctx);
            let mut create = false;
            let mut cancel = false;
            if let Some(mut form) = self.new_project.take() {
                egui::Window::new(RichText::new("novo filme").font(kit::bold(15.0)))
                    .id(egui::Id::unique("film-new"))
                    .order(egui::Order::Foreground)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .collapsible(false)
                    .resizable(false)
                    .title_bar(false)
                    .default_width(460.0)
                    .frame(
                        egui::Frame::window(&ctx.global_style())
                            .fill(p.bg)
                            .stroke(Stroke::new(1.0_f32, p.border_strong))
                            .corner_radius(12)
                            .inner_margin(egui::Margin::symmetric(20, 18)),
                    )
                    .show(ctx, |ui| {
                        ui.set_width(420.0);
                        w::micro(ui, "filme · novo projeto", p);
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("comece pelo título.")
                                .font(w::serif(26.0))
                                .color(p.text),
                        );
                        ui.add_space(10.0);
                        w::field_label(ui, "título", p);
                        let r = w::input(ui, &mut form.title, "ex.: cidade submersa");
                        if !r.has_focus()
                            && form.title.is_empty()
                            && ctx.memory(|m| m.focused().is_none())
                        {
                            r.request_focus();
                        }
                        if ui.input(|i| {
                            i.key_pressed(egui::Key::Enter) && i.modifiers.command
                        }) {
                            create = true;
                        }
                        ui.add_space(6.0);
                        w::field_label(ui, "logline", p);
                        w::textarea(ui, &mut form.logline, "uma ou duas frases sobre o filme", 2);
                        ui.add_space(6.0);
                        ui.columns(2, |cols| {
                            w::field_label(&mut cols[0], "gênero", p);
                            w::input(&mut cols[0], &mut form.genre, "drama, documentário…");
                            w::field_label(&mut cols[1], "aspecto", p);
                            w::input(&mut cols[1], &mut form.aspect, "2.39:1, 16:9…");
                        });
                        if let Some(err) = &form.error {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(err)
                                    .font(FontId::proportional(12.0))
                                    .color(p.error),
                            );
                        }
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if kit::primary(ui, "criar filme", p).clicked() {
                                create = true;
                            }
                            if kit::button(ui, None, "cancelar", p).clicked() {
                                cancel = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new("Filme/<slug>/filme.json")
                                            .font(FontId::monospace(10.5))
                                            .size(10.0)
                                            .color(p.faint),
                                    );
                                },
                            );
                        });
                    });
                if create {
                    self.create_project(vault, form, out);
                    if let Some(pr) = &self.project {
                        *project = Some(pr.clone());
                    }
                } else if !cancel {
                    self.new_project = Some(form);
                }
            }
        }
    }
}

fn short(text: &str, max: usize) -> String {
    let t = text.trim().replace('\n', " ");
    if t.chars().count() <= max {
        t
    } else {
        let mut out: String = t.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn proj_status_color(s: ateliet_core::film::FilmStatus) -> eframe::egui::Color32 {
    use ateliet_core::film::FilmStatus::*;
    match s {
        Development => w::ARDOSIA,
        PreProduction => w::AZUL_SOMBRA,
        Production => w::FERRUGEM,
        PostProduction => w::VERDE,
    }
}

/// Aba numerada: tecla 1–6, ícone e rótulo; ativa tem fio de 2 px no topo.
fn nav_tab(
    ui: &mut egui::Ui,
    number: usize,
    glyph: &str,
    label: &str,
    selected: bool,
    p: Palette,
    compact: bool,
) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &format!("{number}"),
        0.0,
        egui::TextFormat {
            font_id: FontId::monospace(10.5),
            color: if selected { p.muted } else { p.faint },
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    if !compact {
        job.append(
            glyph,
            8.0,
            egui::TextFormat {
                font_id: kit::icon_font(13.0),
                color: if selected { p.text } else { p.muted },
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
    }
    job.append(
        label,
        if compact { 6.0 } else { 6.0 },
        egui::TextFormat {
            font_id: if selected {
                kit::medium(12.5)
            } else {
                FontId::proportional(12.5)
            },
            color: if selected { p.text } else { p.muted },
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let w = g.size().x + if compact { 16.0 } else { 22.0 };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 34.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 7.0, p.bg_active);
        let top = egui::Rect::from_min_max(
            rect.left_top() + egui::vec2(6.0, 0.0),
            egui::pos2(rect.right() - 6.0, rect.top() + 2.0),
        );
        ui.painter().rect_filled(top, 1.0, p.accent_strong);
    } else if r.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 7.0, p.bg_active);
    } else if r.hovered() {
        ui.painter().rect_filled(rect, 7.0, p.bg_hover);
    }
    ui.painter().galley(
        egui::pos2(
            rect.center().x - g.size().x / 2.0,
            rect.center().y - g.size().y / 2.0 + 1.0,
        ),
        g,
        p.text,
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r.on_hover_text(format!("{label} ({number})"))
}

/// Barreira de ponteiro para os modais do Filme: cobre a tela inteira numa
/// camada acima do modo e abaixo das janelas (ambas em Foreground, a janela
/// é criada depois) para nenhum clique atravessar o scrim.
fn modal_blocker(ctx: &egui::Context) {
    let screen = ctx.input(|i| i.viewport_rect());
    egui::Area::new(egui::Id::unique("film-modal-blocker"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            let _ = rect;
        });
}
