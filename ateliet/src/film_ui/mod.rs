//! Orquestração visual do modo Filme: barra do modo, abas numeradas, painel
//! inspetor contextual, área central e modais. As telas ficam nos submódulos.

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
use crate::theme::Palette;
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
                    ui.add_space(14.0);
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
                                        ("lista de planos · markdown", "shots-md"),
                                        ("lista de planos · csv", "shots-csv"),
                                        ("locações · markdown", "locations-md"),
                                        ("visão e referências · markdown", "look-md"),
                                        ("cronograma completo · markdown", "schedule-md"),
                                        ("call sheet do dia em foco · markdown", "call-md"),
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
        if close {
            self.confirm = None;
            self.new_project = None;
            out.push(FilmOut::Close);
            return;
        }

        // abas numeradas (44 px)
        egui::Panel::top("film-tabs")
            .exact_size(44.0)
            .frame(
                egui::Frame::new()
                    .fill(chrome_fill)
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 12,
                        top: 4,
                        bottom: 4,
                    }),
            )
            .show(ui, |ui| {
                let clip = ui.clip_rect();
                ui.painter().hline(
                    clip.x_range(),
                    clip.bottom() - 0.5,
                    Stroke::new(1.0_f32, p.border),
                );
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (i, sec) in Section::ALL.iter().enumerate() {
                        if nav_tab(
                            ui,
                            i + 1,
                            sec.icon(),
                            sec.label(),
                            self.section == *sec,
                            p,
                            width < 1050.0,
                        )
                        .clicked()
                        {
                            if self.section != *sec {
                                self.section = *sec;
                                self.select_defaults();
                            }
                        }
                    }
                    if let Some(proj) = project.as_ref() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if width >= 1160.0 {
                                w::badge(
                                    ui,
                                    proj.status.label(),
                                    proj_status_color(proj.status),
                                    p,
                                );
                            }
                        });
                    }
                });
            });

        // projeto inexistente: estado vazio global
        if project.is_none() {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(page_fill)).show(ui, |ui| {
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
                            w::body(ui, "crie o primeiro filme para organizar a lista de planos, as locações, a visão e as diárias num só projeto do cofre. tudo fica em Filme/<slug>/filme.json.", p);
                            ui.add_space(18.0);
                            if kit::primary_icon(ui, icons::PLUS, "criar primeiro filme", p).clicked() {
                                self.open_new_project_dialog();
                            }
                            ui.add_space(18.0);
                            ui.label(RichText::new("atalhos: 1–6 seções · n novo · delete remover · ctrl+z desfazer").font(FontId::monospace(10.5)).size(10.5).color(p.faint));
                            ui.add_space(40.0);
                        });
                    });
                });
            });
            self.overlays(ui.ctx(), vault, p, project, out);
            return;
        }

        // inspetor contextual
        let show_inspector = self.show_inspector && width >= 880.0;
        if show_inspector {
            egui::Panel::right("film-inspector")
                .exact_size(326.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin {
                    left: 16,
                    right: 14,
                    top: 14,
                    bottom: 12,
                }))
                .show(ui, |ui| {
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
                                match self.section {
                                    Section::Overview => {
                                        self.overview_inspector(ui, proj, p, vault, out)
                                    }
                                    Section::Shots => self.shots_inspector(ui, proj, p, vault, out),
                                    Section::Locations => {
                                        self.locations_inspector(ui, proj, p, vault, out)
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
                                }
                            }
                        });
                });
        }

        // área central
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(page_fill))
            .show(ui, |ui| {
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
                            Section::Schedule => 1220.0,
                            Section::Sources => 1000.0,
                        };
                        let margin = if avail < 900.0 { 20.0 } else { 34.0 };
                        let w_avail = (avail - margin * 2.0).max(280.0);
                        let cw = w_avail.min(max_w);
                        let side = ((avail - cw) / 2.0).max(margin);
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
                                    Section::Shots => self.shots_ui(ui, proj, p, vault, loc, out),
                                    Section::Locations => {
                                        self.locations_ui(ui, proj, p, vault, out)
                                    }
                                    Section::Lookbook => self.lookbook_ui(ui, proj, p, vault, out),
                                    Section::Schedule => self.schedule_ui(ui, proj, p, vault, out),
                                    Section::Sources => self.sources_ui(ui, proj, p, vault, out),
                                }
                                ui.add_space(10.0);
                                w::hairline(ui, p);
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(
                                        "1–6 seções · n novo · delete remover · ctrl+z desfazer",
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
        if self.confirm.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.confirm = None;
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
                self.undo(out);
            }
            return;
        }
        if self.new_project.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.new_project = None;
            }
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.flush(vault);
            out.push(FilmOut::Close);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
            self.undo(out);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.flush(vault);
            self.notify("salvo.");
            return;
        }
        for (i, key) in [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
        ]
        .into_iter()
        .enumerate()
        {
            if ctx.input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, key)) {
                self.section = Section::ALL[i];
                self.select_defaults();
                return;
            }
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
            Section::Locations => {
                if let Some(p) = self.project.as_mut() {
                    let id = p.add_location("Nova locação");
                    self.selected_location = Some(id);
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
            Section::Schedule => {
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
            let mut confirm_now = false;
            let mut cancel = false;
            if let Some(c) = &self.confirm {
                egui::Window::new(RichText::new("confirmar").font(kit::bold(15.0)))
                    .id(egui::Id::unique("film-confirm"))
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .collapsible(false)
                    .resizable(false)
                    .title_bar(false)
                    .fixed_size([400.0, 0.0])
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
        if self.new_project.is_some() {
            kit::scrim(ctx, p);
            let mut create = false;
            let mut cancel = false;
            if let Some(mut form) = self.new_project.take() {
                egui::Window::new(RichText::new("novo filme").font(kit::bold(15.0)))
                    .id(egui::Id::unique("film-new"))
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .collapsible(false)
                    .resizable(false)
                    .title_bar(false)
                    .fixed_size([460.0, 0.0])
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
                        if !r.has_focus() && form.title.is_empty() {
                            r.request_focus();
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
