//! The tracker as the app's fourth mode: what the app lends it each frame and
//! what it asks back — a note to open, a task to toggle or append, a rescan.

use crate::app::App;
use crate::icons;
use crate::kit;
use crate::tracker_ui::Out;
use ateliet_core::datefmt;
use ateliet_core::tracker::tasks;
use eframe::egui;

impl App {
    /// Enter the tracker (leaving the other full-window modes).
    pub fn open_tracker(&mut self) {
        self.save_all();
        if self.tabs.iter().any(crate::app::Tab::dirty) {
            self.toast("Não foi possível salvar todas as notas; o Ateliê não foi aberto.");
            return;
        }
        self.close_film();
        if self.webcanvas_mode {
            self.close_webcanvas();
        }
        self.journal_mode = false;
        self.tracker_mode = true;
        self.tracker.editor = None;
        self.tracker.entry_editor = None;
        if let Some(ctx) = &self.ctx {
            ctx.memory_mut(|m| m.stop_text_input());
        }
        if let Some(v) = &self.vault {
            self.tracker.open(v);
        }
        if let Ok(tab) = std::env::var("ATELIET_TRACKER_TAB") {
            self.tracker.tab = match tab.to_lowercase().as_str() {
                "hoje" | "today" => crate::tracker_ui::Tab::Today,
                "semana" | "week" => crate::tracker_ui::Tab::Week,
                "tarefas" | "tasks" => crate::tracker_ui::Tab::Tasks,
                "ritmo" | "insights" => crate::tracker_ui::Tab::Insights,
                "habitos" | "hábitos" | "habits" => crate::tracker_ui::Tab::Habits,
                _ => crate::tracker_ui::Tab::Panorama,
            };
        }
        if std::env::var("ATELIET_TRACKER_TASK_VIEW").as_deref() == Ok("matriz") {
            self.tracker.task_view = crate::tracker_ui::TaskView::Matrix;
        }
        if std::env::var("ATELIET_TRACKER_EDIT").as_deref() == Ok("1") {
            self.tracker.new_habit(datefmt::today().date());
        }
        if std::env::var("ATELIET_TRACKER_NEW").as_deref() == Ok("1") {
            self.tracker.new_project(datefmt::today().date());
        }
        if std::env::var("ATELIET_TRACKER_SHEET").as_deref() == Ok("1") {
            self.tracker.project_sheet = true;
            self.tracker.show_inspector = false;
        }
        if std::env::var("ATELIET_TRACKER_VIEW").as_deref() == Ok("list") {
            self.tracker.project_view = crate::tracker_ui::ProjectView::List;
        }
        if let Ok(id) = std::env::var("ATELIET_TRACKER_PROJECT") {
            if let Some(v) = &self.vault {
                self.tracker.open_obra(v, &id);
                if let Ok(stage) = std::env::var("ATELIET_TRACKER_STAGE") {
                    self.tracker.obra_open_stage(v, &stage);
                }
                if let Ok(section) = std::env::var("ATELIET_TRACKER_SECTION") {
                    match section.to_lowercase().as_str() {
                        "brief" => self.tracker.obra_open_brief(v),
                        "tasks" | "tarefas" => self.tracker.obra_open_section(v, crate::tracker_ui::obra::Section::Tasks),
                        "materials" | "materiais" => self.tracker.obra_open_section(v, crate::tracker_ui::obra::Section::Materials),
                        "decisions" | "decisoes" | "decisões" => self.tracker.obra_open_section(v, crate::tracker_ui::obra::Section::Decisions),
                        "questions" | "questoes" | "questões" => self.tracker.obra_open_section(v, crate::tracker_ui::obra::Section::Questions),
                        "sessions" | "sessoes" | "sessões" => self.tracker.obra_open_section(v, crate::tracker_ui::obra::Section::Sessions),
                        _ => {}
                    }
                }
                if std::env::var("ATELIET_TRACKER_FOCUS").as_deref() == Ok("1") {
                    if let Some(pr) = self.tracker.obra_project() {
                        let stage = pr.next_step().map(|(_, m)| m.text.clone());
                        let intention = pr.next_action().and_then(|(_, _, task)| task.map(|t| t.text.clone())).or_else(|| stage.clone()).unwrap_or_default();
                        if let Some(o) = &mut self.tracker.obra {
                            o.focus_stage = stage;
                            o.focus_intention = intention;
                            o.focus_open = true;
                        }
                    }
                }
                if std::env::var("ATELIET_TRACKER_CHECKIN").as_deref() == Ok("1") {
                    if let Some(o) = &mut self.tracker.obra {
                        o.checkin_open = true;
                    }
                }
            }
        }
        if let Ok(lens) = std::env::var("ATELIET_TRACKER_LENS") {
            self.tracker.project_lens = match lens.to_lowercase().as_str() {
                "retomar" | "attention" => crate::tracker_ui::ProjectLens::Attention,
                "quase" | "nearly" => crate::tracker_ui::ProjectLens::Nearly,
                "pausados" | "paused" => crate::tracker_ui::ProjectLens::Paused,
                "concluidos" | "done" => crate::tracker_ui::ProjectLens::Done,
                "tudo" | "all" => crate::tracker_ui::ProjectLens::All,
                "arquivados" | "archived" => crate::tracker_ui::ProjectLens::Archived,
                _ => crate::tracker_ui::ProjectLens::Active,
            };
        }
    }

    /// Leave the tracker, recording a timer that is still running.
    pub fn close_tracker(&mut self) {
        if self.tracker_mode {
            if let Some(v) = &self.vault {
                self.tracker.flush_obra(v);
                self.tracker.stop_timer(v);
                self.tracker.stop_project_timer(v);
            }
            if let Some((text, _)) = self.tracker.notice.take() {
                self.toast(text);
            }
            self.tracker.editor = None;
            self.tracker.entry_editor = None;
            self.tracker.obra = None;
        }
        self.tracker_mode = false;
    }

    pub fn tracker_mode_ui(&mut self, ui: &mut egui::Ui) {
        let Some(v) = &self.vault else {
            self.tracker_mode = false;
            return;
        };
        let palette = self.palette;
        let locale = self.locale.clone();
        // The mode is a paper island like the rest of the app: a rounded card
        // inset from the window, with the wallpaper around it. Inside, the
        // panels are transparent so the card is the only surface.
        let full = ui.available_rect_before_wrap();
        let card = if palette.wallpaper { full.shrink2(egui::vec2(6.0, 6.0)) } else { full };
        if palette.wallpaper {
            let painter = ui.painter();
            let shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(if palette.dark { 100 } else { 28 }) };
            painter.add(shadow.as_shape(card, 16.0));
            let paper = palette.paper_tint;
            painter.rect_filled(card, 16.0, paper);
            painter.rect_stroke(card, 16.0, egui::Stroke::new(1.0_f32, palette.border), egui::StrokeKind::Inside);
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(if palette.wallpaper { card.shrink(1.0) } else { full }));
        let outs = self.tracker.ui(&mut child, v, palette, &locale);
        for o in outs {
            match o {
                Out::Toast(t) => self.toast(t),
                Out::Open(path) => {
                    self.close_tracker();
                    self.open(&path, false);
                }
                Out::OpenUrl(url) => {
                    let _ = open::that(url);
                }
                Out::OpenTask(path, line) => {
                    self.close_tracker();
                    self.open(&path, false);
                    if let Some(t) = self.tabs.get_mut(self.active).filter(|t| t.path == path) {
                        t.scroll_to = Some(line);
                    }
                }
                Out::AddTask { note, text, due, created } => self.add_tracker_task(&note, &text, due, created),
                Out::ToggleTask(path, line, status) => self.toggle_task(&path, line, status),
                Out::Rescan => {
                    if let Some(v) = self.vault.as_mut() {
                        v.rescan();
                    }
                }
                Out::Close => self.close_tracker(),
            }
        }
    }

    /// Append a task to the tracker's own task note, creating the note when
    /// it does not exist. The rest of the vault is never read or changed.
    fn add_tracker_task(&mut self, note: &str, text: &str, due: Option<chrono::NaiveDate>, created: chrono::NaiveDate) {
        self.save_all();
        let Some(v) = &self.vault else { return };
        let path = if note.trim().is_empty() { "Rotina/Tarefas.md" } else { note.trim() };
        let body = match std::fs::read_to_string(v.abs(path)) {
            Ok(b) => b,
            Err(_) => "---\ntracker: tarefas\n---\n\n## Tarefas\n\n".to_string(),
        };
        let new = tasks::append_task(&body, text, due, Some(created));
        if let Err(e) = v.write(path, &new) {
            self.toast(format!("Não foi possível guardar a tarefa: {e}"));
            return;
        }
        v.index.write().unwrap().update(&[path.to_string()]);
        self.vault.as_mut().unwrap().rescan();
        self.toast(format!("Tarefa em {path}."));
    }

    /// A compact button for the ribbon (the tracker's own icon).
    pub fn tracker_ribbon_button(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        if kit::icon_button(ui, icons::TARGET, "Ateliê: projetos, hábitos e tarefas (Ctrl+Shift+T)", self.tracker_mode, p).clicked() {
            if self.tracker_mode {
                self.close_tracker();
            } else {
                self.open_tracker();
            }
        }
    }

    /// Start or stop the mode from a command.
    pub fn toggle_tracker(&mut self) {
        if self.tracker_mode {
            self.close_tracker();
        } else {
            self.open_tracker();
        }
    }
}
