//! Visual studio: three modes, one workshop.
//!
//! **pintura** is the storyboard workspace: a full-bleed canvas surrounded by
//! floating, collapsible widgets (tools, pages, colour and layers, brush,
//! references, timeline). **references** is the vault's picture library and
//! the moodboards, the infinite reference canvases. **modelagem** is the
//! Blender-shaped one: object/edit modes, a BMesh cage, a modifier stack and a
//! software viewport. The tools that feed the modes — the procedural lace and
//! the print halftone — live above them, not beside them, so switching mode
//! never loses them.

use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::{header, Studio};
use eframe::egui;
use egui::RichText;
use std::path::{Path, PathBuf};
use techne_core::board::pages::{self, KindOptions};
use techne_core::board::tile::encode_png;
use techne_core::lace;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Paint,
    References,
    Model,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Lace,
    Print,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::Lace => "renda",
            Tool::Print => "retícula",
        }
    }
}

pub struct Visual {
    pub tab: Tab,
    /// A shared tool open over the mode (materials, lace, print).
    pub tool: Option<Tool>,
    pub board: Option<crate::board_ui::BoardEditor>,
    pub path: Option<String>,
    /// The vault's storyboards, in path order.
    pub boards: Vec<String>,
    pub print: crate::studios::print::PrintRoom,
}

impl Default for Visual {
    fn default() -> Self {
        Visual {
            tab: Tab::Paint,
            tool: None,
            board: None,
            path: None,
            boards: Vec::new(),
            print: crate::studios::print::PrintRoom::default(),
        }
    }
}

impl Visual {
    pub fn refresh(&mut self, root: &Path) {
        self.boards = techne_core::vault::list(root)
            .into_iter()
            .filter(|e| e.path.to_lowercase().ends_with(".storyboard"))
            .map(|e| e.path)
            .collect();
        self.boards.sort_by_key(|p| p.to_lowercase());
    }

    pub fn open(&mut self, root: &Path, rel: &str) -> Result<(), String> {
        let mut b = crate::board_ui::BoardEditor::open(rel, root.join(rel))?;
        b.paint_layout = true;
        self.board = Some(b);
        self.path = Some(rel.to_string());
        Ok(())
    }

    pub fn create(&mut self, root: &Path, rel: &str, kind: &str) -> Result<(), String> {
        let o = KindOptions::defaults(kind);
        let doc = pages::board_for_kind(&o);
        let mut b = crate::board_ui::BoardEditor::create_doc(rel, root.join(rel), doc)?;
        b.paint_layout = true;
        b.save();
        self.board = Some(b);
        self.path = Some(rel.to_string());
        self.tab = Tab::Paint;
        Ok(())
    }

    pub fn save(&mut self) {
        if let Some(b) = self.board.as_mut() {
            b.save();
        }
    }

    pub fn title(&self) -> String {
        self.path
            .as_deref()
            .and_then(|p| p.rsplit('/').next())
            .map(|s| s.trim_end_matches(".storyboard").to_string())
            .unwrap_or_else(|| "pintura".into())
    }
}

impl Studio {
    /// O Visual Studio está na pintura com o palco imersivo/tela cheia?
    pub(crate) fn paint_immersive(&self) -> bool {
        self.kind == crate::studios::Kind::Visual
            && self.visual.tab == Tab::Paint
            && self
                .visual
                .board
                .as_ref()
                .is_some_and(crate::board_ui::BoardEditor::immersive)
    }
}

impl App {
    /// The visual studio screen. Returns false when the studio should close.
    pub(crate) fn visual_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;
        if st.paint_immersive() {
            // Modo imersivo/tela cheia: o App já escondeu folha, header,
            // dock e margem nativa; aqui só o canvas (e a barra fina do foco).
            self.visual_paint(st, ui);
            return true;
        }
        let act = header(self, st, ui, "visual studio", "");
        let root = self.vault.as_ref().map(|v| v.root.clone());

        // ── a porta do modelo ────────────────────────────────────────────
        // A dirty model does not leave silently: techne, notas, another
        // studio, the vault picker and the window all wait for the dialog.
        // The header may have changed `kind` on its own (digits 1..5); take
        // the intent back before the frame draws another studio.
        if st.kind != crate::studios::Kind::Visual && st.model.dirty {
            let to = st.kind;
            st.kind = crate::studios::Kind::Visual;
            if st.model.pending_leave.is_none() {
                st.model.pending_leave = Some(crate::studios::model::Leave::Studio(to));
            }
        }
        if st.switch_vault && st.model.dirty && st.model.pending_leave.is_none() {
            st.switch_vault = false;
            st.model.pending_leave = Some(crate::studios::model::Leave::Vault);
        }
        let mut leave = None;
        if act.back && st.model.request_leave(crate::studios::model::Leave::Hub) {
            leave = Some(crate::studios::model::Leave::Hub);
        }
        if act.notes && st.model.request_leave(crate::studios::model::Leave::Notes) {
            leave = Some(crate::studios::model::Leave::Notes);
        }
        if let Some(choice) = self.model_exit_dialog(st, ui.ctx()) {
            use crate::studios::model::LeaveChoice;
            if choice == LeaveChoice::Save && st.model.rel.is_none() {
                // Never saved: "salvar" asks for the file instead of dropping
                // the work or inventing a path.
                if let Some(root) = &root {
                    if let Some(f) = rfd::FileDialog::new()
                        .add_filter("techne model", &["tmodel"])
                        .set_directory(root.join("Modelos"))
                        .set_file_name(format!("{}.tmodel", st.model.name))
                        .save_file()
                    {
                        match st.model.save(&f) {
                            Ok(()) => {
                                st.model.rel = f
                                    .strip_prefix(root)
                                    .ok()
                                    .map(|p| p.to_string_lossy().replace('\\', "/"));
                                leave = st.model.take_leave();
                                st.toast = Some(format!("modelo salvo: {}", f.display()));
                            }
                            Err(e) => st.toast = Some(e),
                        }
                    }
                }
            } else {
                match st.model.resolve_leave(choice, root.as_deref()) {
                    Ok(to) => leave = to,
                    Err(e) => st.toast = Some(e),
                }
            }
        }
        if let Some(to) = leave {
            return self.model_leave(st, to, ui);
        }

        ui.add_space(6.0);
        // mode row: the three modes, then the tools that feed them
        let mut open_tab = false;
        let root = self.vault.as_ref().map(|v| v.root.clone());
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            let selected = match st.visual.tab {
                Tab::Paint => 0,
                Tab::References => 1,
                Tab::Model => 2,
            };
            if let Some(i) = kit::segmented(
                ui,
                &[("", "pintura"), ("", "references"), ("", "modelagem")],
                selected,
                p,
            ) {
                st.visual.tab = match i {
                    0 => Tab::Paint,
                    1 => Tab::References,
                    _ => Tab::Model,
                };
                st.visual.tool = None;
            }
            if st.visual.tab == Tab::Paint {
                ui.add_space(4.0);
                let current = st.visual.title();
                let boards = st.visual.boards.clone();
                egui::ComboBox::from_id_salt("visual-paint-board")
                    .width(150.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for b in &boards {
                            let name = b
                                .trim_end_matches(".storyboard")
                                .rsplit('/')
                                .next()
                                .unwrap_or(b);
                            if ui
                                .selectable_label(
                                    st.visual.path.as_deref() == Some(b.as_str()),
                                    name,
                                )
                                .clicked()
                            {
                                if let Some(root) = &root {
                                    st.visual.save();
                                    match st.visual.open(root, b) {
                                        Ok(()) => {}
                                        Err(e) => st.toast = Some(e),
                                    }
                                }
                            }
                        }
                    });
                if kit::icon_button_sized(ui, icons::PLUS, "Novo storyboard", false, p, 24.0, 13.0)
                    .clicked()
                {
                    if let Some(root) = &root {
                        st.visual.save();
                        let rel = self
                            .vault
                            .as_ref()
                            .map(|v| v.available_path("Storyboard", "storyboard"))
                            .unwrap_or_else(|| "Storyboard.storyboard".into());
                        match st.visual.create(root, &rel, "animatic") {
                            Ok(()) => {
                                if let Some(v) = self.vault.as_mut() {
                                    v.rescan();
                                }
                                st.visual.refresh(root);
                                st.toast = Some(format!("criado {rel}"));
                            }
                            Err(e) => st.toast = Some(e),
                        }
                    }
                }
            }
            ui.add_space(10.0);
            if kit::quiet(ui, Some(icons::FEATHER), "renda", p)
                .on_hover_text("Gerar renda: vira referência na pintura ou malha no 3D")
                .clicked()
            {
                st.visual.tool = Some(Tool::Lace);
            }
            if kit::quiet(ui, Some(icons::FILTER), "retícula", p)
                .on_hover_text("Retícula e bordas rasgadas sobre uma imagem")
                .clicked()
            {
                st.visual.tool = Some(Tool::Print);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if st.visual.tab == Tab::Paint
                    && st.visual.board.is_some()
                    && kit::quiet(ui, Some(icons::MAXIMIZE_2), "abrir em aba", p).clicked()
                {
                    open_tab = true;
                }
                if st.visual.tab == Tab::Paint
                    && st.visual.board.is_some()
                    && kit::quiet(ui, Some(icons::FULLSCREEN), "tela cheia", p)
                        .on_hover_text("Modo imersivo em tela cheia (F11)")
                        .clicked()
                {
                    if let Some(b) = st.visual.board.as_mut() {
                        b.enter_immersive();
                    }
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                }
                if let Some(t) = st.visual.tool {
                    if kit::quiet(ui, Some(icons::ARROW_LEFT), "voltar", p)
                        .on_hover_text(format!("Fechar {}", t.label()))
                        .clicked()
                    {
                        st.visual.tool = None;
                    }
                }
            });
        });
        if open_tab {
            if let Some(rel) = st.visual.path.clone() {
                st.visual.save();
                st.visual.board = None;
                self.open(&rel, true);
                return false;
            }
        }
        if let Some(tool) = st.visual.tool {
            crate::kit::rule(ui, p);
            ui.add_space(4.0);
            match tool {
                Tool::Lace => self.visual_lace_tool(st, ui),
                Tool::Print => self.visual_print_tool(st, ui),
            }
            return true;
        }
        crate::kit::rule(ui, p);
        ui.add_space(4.0);
        if st.visual.tab != Tab::References {
            let was_references = self.images.references;
            self.images.flush_moodboards();
            self.images.references = false;
            if was_references {
                self.images.rescan();
            }
        }
        match st.visual.tab {
            Tab::Paint => self.visual_paint(st, ui),
            Tab::References => self.visual_references(st, ui),
            Tab::Model => self.model_ui(st, ui),
        }
        true
    }

    // ── a porta do modelo ────────────────────────────────────────────────

    /// Salvar / descartar / cancelar, drawn over the studio while a leave
    /// waits. Esc cancels; the window has no close button.
    fn model_exit_dialog(
        &mut self,
        st: &mut Studio,
        ctx: &egui::Context,
    ) -> Option<crate::studios::model::LeaveChoice> {
        use crate::studios::model::{Leave, LeaveChoice};
        let pending = st.model.pending_leave?;
        let p = self.palette;
        let mut choice = None;
        egui::Window::new(RichText::new("trabalho não salvo").font(kit::bold(15.0)))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(400.0);
                let where_to = match pending {
                    Leave::Hub => "ir para o techne",
                    Leave::Notes => "voltar às notas",
                    Leave::Vault => "trocar de cofre",
                    Leave::Studio(_) => "trocar de estúdio",
                    Leave::Close => "fechar o techne",
                };
                ui.label(
                    RichText::new(format!(
                        "o modelo «{}» tem mudanças não salvas. {where_to} fecha sem salvar.",
                        st.model.name
                    ))
                    .size(12.0)
                    .color(p.text),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if kit::primary(ui, "salvar e sair", p).clicked() {
                        choice = Some(LeaveChoice::Save);
                    }
                    if kit::button(ui, Some(icons::TRASH_2), "descartar", p).clicked() {
                        choice = Some(LeaveChoice::Discard);
                    }
                    if kit::quiet(ui, None, "cancelar", p).clicked() {
                        choice = Some(LeaveChoice::Cancel);
                    }
                });
            });
        if choice.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(LeaveChoice::Cancel);
        }
        choice
    }

    /// Carries out a confirmed leave. `false` closes the studio (the notes
    /// door), exactly as the header's actions did before the guard.
    fn model_leave(
        &mut self,
        st: &mut Studio,
        to: crate::studios::model::Leave,
        ui: &egui::Ui,
    ) -> bool {
        use crate::studios::model::Leave;
        match to {
            Leave::Hub => {
                st.kind = crate::studios::Kind::Home;
                true
            }
            Leave::Notes => false,
            Leave::Studio(kind) => {
                if let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) {
                    st.kind = kind;
                    st.work = None;
                    st.recent.touch_studio(kind);
                    st.refresh(&root);
                }
                true
            }
            Leave::Vault => {
                st.switch_vault = true;
                true
            }
            Leave::Close => {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                true
            }
        }
    }

    // ── painting ─────────────────────────────────────────────────────────

    fn visual_paint(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        if st.visual.board.is_none() {
            self.visual_paint_start(st, ui);
            return;
        }
        let mut toast = None;
        let mut link = None;
        if let Some(b) = st.visual.board.as_mut() {
            b.paint_layout = true;
            toast = b.ui(ui, p);
            link = b.open.take();
        }
        if let Some(t) = toast {
            st.toast = Some(t);
        }
        if let Some(rel) = link {
            let root = self.vault.as_ref().map(|v| v.root.clone());
            if let Some(root) = root {
                if let Err(e) = st.visual.open(&root, &rel) {
                    st.toast = Some(e);
                }
            }
        }
    }

    fn visual_paint_start(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        let full = ui.available_rect_before_wrap();
        let mid = full.center();
        let card =
            egui::Rect::from_center_size(mid, egui::vec2(full.width().min(560.0) - 40.0, 360.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(card), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new("pintura").font(kit::serif(30.0)).color(p.text));
                ui.add_space(4.0);
                ui.label(RichText::new("um storyboard, uma página de mangá, uma tela infinita — os mesmos pincéis.").size(12.5).color(p.muted));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 450.0).max(0.0) * 0.5);
                    for (kind, label) in [("animatic", "storyboard"), ("name", "mangá"), ("comic", "HQ"), ("canvas", "tela")] {
                        if kit::button(ui, None, label, p).clicked() {
                            let name = match kind {
                                "canvas" => "Canvas",
                                "name" => "Name",
                                "comic" => "HQ",
                                _ => "Storyboard",
                            };
                            let rel = self.vault.as_ref().map(|v| v.available_path(name, "storyboard")).unwrap_or_else(|| format!("{name}.storyboard"));
                            match st.visual.create(&root, &rel, kind) {
                                Ok(()) => {
                                    if let Some(v) = self.vault.as_mut() {
                                        v.rescan();
                                    }
                                    st.visual.refresh(&root);
                                    st.toast = Some(format!("criado {rel}"));
                                }
                                Err(e) => st.toast = Some(e),
                            }
                        }
                    }
                });
                ui.add_space(16.0);
                kit::hairline(ui, p);
                ui.add_space(10.0);
                ui.label(RichText::new("abrir um storyboard do cofre").size(10.5).color(p.faint));
                ui.add_space(4.0);
                let boards = st.visual.boards.clone();
                if boards.is_empty() {
                    ui.label(RichText::new("nenhum .storyboard no cofre").size(12.0).color(p.faint));
                } else {
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        for b in boards {
                            let name = b.trim_end_matches(".storyboard").rsplit('/').next().unwrap_or(&b).to_string();
                            if ui.add(egui::Button::new(RichText::new(name).size(12.5).color(p.text)).frame(false)).clicked() {
                                if let Err(e) = st.visual.open(&root, &b) {
                                    st.toast = Some(e);
                                }
                            }
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if kit::quiet(ui, Some(icons::UPLOAD), ".clip", p).on_hover_text("Importar Clip Studio Paint como storyboard").clicked() {
                        if let Some(f) = rfd::FileDialog::new().add_filter("Clip Studio", &["clip"]).pick_file() {
                            self.new_board_from_clip(&f);
                        }
                    }
                    if kit::quiet(ui, Some(icons::UPLOAD), "PSD", p).on_hover_text("Importar Photoshop como storyboard em camadas").clicked() {
                        if let Some(f) = rfd::FileDialog::new().add_filter("Photoshop", &["psd", "psb"]).pick_file() {
                            self.new_board_from_psd(&f);
                        }
                    }
                });
            });
        });
    }

    // ── references: the picture library and moodboards ────────────────────

    fn visual_references(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        self.images.references = true;
        self.images.show_vault = false;
        self.images.open(&root, &ctx);
        self.images.poll(&ctx);

        let mut go_paint = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let selected = if self.images.mb.open { 1 } else { 0 };
            if let Some(i) =
                kit::segmented(ui, &[("", "biblioteca"), ("", "moodboards")], selected, p)
            {
                if i == 0 {
                    self.images.close_moodboards();
                } else {
                    self.images.show_moodboards(None);
                }
            }
            if kit::button(ui, Some(icons::PLUS), "novo moodboard", p)
                .on_hover_text("Criar um moodboard e abrir o quadro")
                .clicked()
            {
                self.images.new_moodboard();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(rel) = st.visual.path.as_deref() {
                    let title = st.visual.title();
                    let short = if title.chars().count() > 22 {
                        format!("{}…", title.chars().take(21).collect::<String>())
                    } else {
                        title
                    };
                    let chip = kit::button(ui, Some(icons::CLAPPERBOARD), &short, p).on_hover_text(
                        format!("Storyboard aberto: {rel}\nClique para ir à pintura"),
                    );
                    if chip.clicked() {
                        go_paint = true;
                    }
                } else if kit::quiet(
                    ui,
                    Some(icons::CLAPPERBOARD),
                    "abrir storyboard na pintura",
                    p,
                )
                .on_hover_text("A biblioteca envia imagens para o storyboard aberto na pintura")
                .clicked()
                {
                    go_paint = true;
                }
            });
        });
        if go_paint {
            st.visual.tab = Tab::Paint;
            return;
        }
        ui.add_space(10.0);

        let mut action: Option<crate::images_ui::ImageAction> = None;
        let rest = ui.available_rect_before_wrap();
        if rest.width() > 10.0 && rest.height() > 10.0 {
            if self.images.mb.open && self.images.mb.board_open() {
                // The board is an infinite canvas: it takes the whole area,
                // its own islands float over it.
                ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| {
                    self.images.moodboard_ui(ui, p);
                });
            } else if self.images.mb.open {
                let inner = rest.shrink2(egui::vec2(16.0, 12.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                    self.images.moodboard_ui(ui, p);
                });
            } else {
                let show_side = self.images.panels[0] && rest.width() >= 700.0;
                let side_w = (rest.width() * 0.24).clamp(220.0, 236.0);
                let side_rect =
                    egui::Rect::from_min_max(rest.min, egui::pos2(rest.min.x + side_w, rest.max.y));
                let center_rect = if show_side {
                    egui::Rect::from_min_max(
                        egui::pos2(side_rect.max.x + 16.0, rest.min.y + 8.0),
                        egui::pos2(rest.max.x - 16.0, rest.max.y - 16.0),
                    )
                } else {
                    rest.shrink2(egui::vec2(16.0, 12.0))
                };
                if show_side {
                    ui.painter().rect_filled(side_rect, 0.0, p.bg_secondary);
                    ui.painter().vline(
                        side_rect.max.x + 0.5,
                        side_rect.y_range(),
                        egui::Stroke::new(1.0_f32, p.border),
                    );
                    let inner = side_rect.shrink2(egui::vec2(12.0, 10.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("references-side")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if let Some(a) = self.images.collections_ui(ui, p) {
                                    action = Some(a);
                                }
                                ui.add_space(12.0);
                            });
                    });
                }
                if let Some(v) = self.vault.as_ref() {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(center_rect), |ui| {
                        if let Some(a) = self.images.center_ui(ui, p, v) {
                            action = Some(a);
                        }
                    });
                }
            }
        }
        self.images.pinterest_ui(&ctx, p);
        if let Some((keys, use_)) = self.images.send_to_storyboard.take() {
            action = Some(crate::images_ui::ImageAction::ToStoryboard(keys, use_));
        }
        if let Some(n) = self.images.notice.take() {
            st.toast = Some(n);
        }
        if let Some(a) = action {
            self.references_action(st, a);
        }
    }

    fn references_action(&mut self, st: &mut Studio, action: crate::images_ui::ImageAction) {
        use crate::images_ui::ImageAction;
        match action {
            ImageAction::ToStoryboard(keys, use_) => self.keys_to_storyboard(st, &keys, use_),
            ImageAction::Insert(keys) => {
                self.insert_pictures(&keys);
                if let Some(p) = self.active_path() {
                    st.dock.open_note = Some(p);
                }
            }
            ImageAction::NewNote(keys) => {
                let folder = self
                    .images
                    .folder
                    .clone()
                    .filter(|f| !Path::new(f).is_absolute())
                    .unwrap_or_default();
                self.new_note(&folder);
                self.ask = None;
                self.insert_pictures(&keys);
                if let Some(p) = self.active_path() {
                    st.dock.open_note = Some(p);
                }
            }
            ImageAction::OpenNote(n) => st.dock.open_note = Some(n),
            ImageAction::MoveTo(keys, folder) => self.move_pictures(keys, &folder),
            ImageAction::CollectionNote(folder) => {
                let name = folder.rsplit('/').next().unwrap_or(&folder);
                let path = format!("{folder}/{name}.md");
                if let Some(v) = &self.vault {
                    if !v.abs(&path).exists() {
                        if let Err(e) = v.write(&path, &format!("# {name}\n\n")) {
                            self.toast(format!("Não foi possível criar a nota: {e}"));
                            return;
                        }
                        self.vault.as_mut().unwrap().rescan();
                    }
                }
                st.dock.open_note = Some(path);
            }
            ImageAction::TogglePanel(left) => {
                let i = if left { 0 } else { 1 };
                self.images.panels[i] = !self.images.panels[i];
            }
            ImageAction::SendToJournal(keys) => {
                if self.journal.book.is_some() {
                    self.journal.pending_pictures.extend(keys);
                    self.images_mode = false;
                    self.journal_mode = true;
                    self.tracker_mode = false;
                } else {
                    st.toast = Some("Abra um caderno no Journal para mandar imagens a ele.".into());
                }
            }
            ImageAction::Print(key) => {
                st.visual.tool = Some(Tool::Print);
                st.visual.print.open(&key);
            }
        }
    }

    /// Opens the Visual Studio in references mode, even when another studio
    /// or no studio is open.
    pub(crate) fn enter_visual_references(&mut self) {
        self.enter_studio_kind(crate::studios::Kind::Visual);
        if let Some(st) = self.studio.as_mut() {
            st.visual.tab = Tab::References;
            st.visual.tool = None;
        }
    }

    /// Sends pictures to the storyboard open in the Visual Studio, entering
    /// references if it is not open yet.
    pub(crate) fn send_keys_to_storyboard(
        &mut self,
        keys: Vec<String>,
        use_: crate::images_ui::BoardUse,
    ) {
        if !self
            .studio
            .as_ref()
            .is_some_and(|s| s.kind == crate::studios::Kind::Visual)
        {
            self.enter_studio_kind(crate::studios::Kind::Visual);
        }
        if let Some(mut st) = self.studio.take() {
            self.keys_to_storyboard(&mut st, &keys, use_);
            self.studio = Some(st);
        }
    }

    fn keys_to_storyboard(
        &mut self,
        st: &mut Studio,
        keys: &[String],
        use_: crate::images_ui::BoardUse,
    ) {
        use crate::images_ui::BoardUse;
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        let paths: Vec<PathBuf> = keys
            .iter()
            .map(|k| {
                let p = Path::new(k);
                if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    root.join(k)
                }
            })
            .collect();
        let Some(b) = st.visual.board.as_mut() else {
            st.toast = Some("abra um storyboard na pintura para receber a imagem".into());
            return;
        };
        let before = b.refs_count();
        b.add_reference_paths(&paths);
        let added = b.refs_count().saturating_sub(before);
        if added == 0 {
            let msg = b
                .error
                .take()
                .unwrap_or_else(|| "Nenhuma imagem válida para enviar ao storyboard.".into());
            st.toast = Some(msg);
            return;
        }
        let _ = b.error.take();
        match use_ {
            BoardUse::Reference => {}
            BoardUse::Place => b.place_current_reference(),
            BoardUse::Trace => b.place_current_reference_trace(),
        }
        let msg = match use_ {
            BoardUse::Reference => format!(
                "{added} {} nas referências do storyboard",
                if added == 1 { "imagem" } else { "imagens" }
            ),
            BoardUse::Place => "imagem colocada no quadro".into(),
            BoardUse::Trace => "imagem decalcada no quadro".into(),
        };
        st.toast = Some(msg);
        st.visual.tab = Tab::Paint;
    }

    // ── lace as a tool ───────────────────────────────────────────────────

    fn visual_lace_tool(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let top =
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 34.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
            ui.horizontal(|ui| {
                ui.label(kit::icon(icons::FEATHER, 15.0).color(p.muted));
                ui.label(RichText::new("renda").font(kit::medium(14.0)).color(p.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::primary(ui, "inserir no 3D", p).clicked() {
                        st.lace.ensure();
                        if let Some(doc) = st.lace.doc.as_ref() {
                            let name =
                                format!("renda {}", st.lace.spec.style.label().to_lowercase());
                            let doc = doc.clone();
                            st.model.insert_lace(&doc, &name);
                            st.visual.tab = Tab::Model;
                            st.visual.tool = None;
                            st.toast = Some("renda inserida como malha 3D".into());
                        }
                    }
                    if kit::button(ui, None, "usar na pintura", p).clicked() {
                        st.lace.ensure();
                        if let Some(doc) = st.lace.doc.as_ref() {
                            let (rgba, w, h) = lace::render_pattern_rgba(doc, 1800, 2400);
                            let png = encode_png(&rgba, w, h);
                            if let Some(b) = st.visual.board.as_mut() {
                                b.add_material_png("renda", png, "renda");
                                b.place_current_reference();
                                st.visual.tab = Tab::Paint;
                                st.visual.tool = None;
                                st.toast = Some("renda colocada no quadro".into());
                            } else {
                                st.toast = Some(
                                    "abra um storyboard na pintura para receber a renda".into(),
                                );
                            }
                        }
                    }
                });
            });
        });
        crate::kit::hairline(ui, p);
        let rest = ui.available_rect_before_wrap();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| {
            self.visual_lace(st, ui);
        });
    }

    // ── print as a tool ──────────────────────────────────────────────────

    fn visual_print_tool(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        self.images.open(&root, &ctx);
        self.images.poll(&ctx);
        let top =
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 30.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
            ui.horizontal(|ui| {
                ui.label(kit::icon(icons::FILTER, 15.0).color(p.muted));
                ui.label(
                    RichText::new("retícula")
                        .font(kit::medium(14.0))
                        .color(p.text),
                );
            });
        });
        let saved = st.visual.print.ui(ui, p, &self.images.entries);
        if let Some(path) = saved {
            self.images.rescan();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("imagem")
                .to_string();
            st.toast = Some(format!("Retícula salva: {name}"));
        }
        self.images.poll(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::images_ui::{BoardUse, ImagesState};

    fn pass(app: &mut App, ctx: &egui::Context, size: egui::Vec2, t: &mut f64) {
        *t += 0.05;
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let _ = crate::testutil::run_pass(
            ctx,
            egui::RawInput {
                screen_rect: Some(bounds),
                time: Some(*t),
                ..Default::default()
            },
            |ctx| app.update(ctx, &mut eframe::Frame::_new_kittest()),
        );
    }

    #[test]
    fn visual_references_renders_library_and_moodboard_and_sends_to_storyboard() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        // vault, Pinterest and external pictures must never enter references
        std::fs::create_dir_all(root.join("img")).unwrap();
        image::RgbaImage::from_pixel(64, 48, image::Rgba([30, 120, 200, 255]))
            .save(root.join("img/a.png"))
            .unwrap();
        std::fs::create_dir_all(root.join("Pinterest")).unwrap();
        image::RgbaImage::from_pixel(64, 48, image::Rgba([200, 120, 30, 255]))
            .save(root.join("Pinterest/pin.png"))
            .unwrap();
        let external = dir.path().join("fora");
        std::fs::create_dir_all(&external).unwrap();
        image::RgbaImage::from_pixel(64, 48, image::Rgba([120, 30, 200, 255]))
            .save(external.join("x.png"))
            .unwrap();
        // the chosen library folder
        let lib = dir.path().join("lib");
        std::fs::create_dir_all(&lib).unwrap();
        image::RgbaImage::from_pixel(64, 48, image::Rgba([30, 200, 120, 255]))
            .save(lib.join("b.png"))
            .unwrap();
        ImagesState::save_settings(
            &root,
            serde_json::json!({
                "shared": lib.to_string_lossy(),
                "show_vault": true,
                "external": [external.to_string_lossy()]
            }),
        );
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        app.vault = Some(crate::vault::Vault::open(&root, ctx.clone()));
        app.sc = Some(crate::sc::Sc::load(&techne_core::vault::config_dir(&root)));
        app.enter_studio_kind(crate::studios::Kind::Visual);
        {
            let st = app.studio.as_mut().unwrap();
            st.visual
                .create(&root, "Storyboard.storyboard", "animatic")
                .unwrap();
            st.visual.tab = Tab::References;
        }
        let mut t = 1.0;
        let mut seen = false;
        for _ in 0..150 {
            pass(&mut app, &ctx, egui::vec2(1280.0, 800.0), &mut t);
            if app.images.entries.len() == 1 {
                seen = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(seen, "the chosen library picture is indexed in references");
        assert_eq!(app.images.entries.len(), 1);
        let lib_entry = app.images.entries[0].clone();
        assert_eq!(lib_entry.origin, techne_core::images::Origin::Shared);
        assert!(std::path::Path::new(&lib_entry.abs).starts_with(&lib));
        assert!(lib_entry.abs.ends_with("b.png"));
        assert!(
            app.images.entries.iter().all(|e| e.origin == techne_core::images::Origin::Shared),
            "references only shows the chosen library, never the vault/external"
        );
        assert!(app.images.entries.iter().all(|e| !e.abs.contains("a.png") && !e.abs.contains("pin.png") && !e.abs.contains("x.png")));
        assert!(app
            .images
            .folders()
            .iter()
            .all(|(f, _, _)| !f.contains("img") && !f.contains("Pinterest")));
        assert!(
            !app.images_mode,
            "references lives inside the Visual Studio"
        );
        assert!(app
            .studio
            .as_ref()
            .is_some_and(|s| s.visual.tab == Tab::References));
        // the library renders at the two supported test sizes.
        pass(&mut app, &ctx, egui::vec2(900.0, 600.0), &mut t);
        pass(&mut app, &ctx, egui::vec2(1280.0, 800.0), &mut t);
        // one click opens a moodboard and the board canvas draws over the studio.
        app.images.new_moodboard();
        assert!(app.images.mb.board_open());
        pass(&mut app, &ctx, egui::vec2(1280.0, 800.0), &mut t);
        pass(&mut app, &ctx, egui::vec2(900.0, 600.0), &mut t);
        // sending from the library/moodboard to the storyboard keeps the
        // board open, adds the reference and switches to paint.
        app.send_keys_to_storyboard(vec![lib_entry.key.clone()], BoardUse::Reference);
        let st = app.studio.as_ref().expect("studio still open");
        assert_eq!(st.visual.tab, Tab::Paint);
        assert_eq!(st.visual.board.as_ref().unwrap().refs_count(), 1);
        // and the paint studio renders full-bleed with floating widgets.
        pass(&mut app, &ctx, egui::vec2(1280.0, 800.0), &mut t);
        pass(&mut app, &ctx, egui::vec2(900.0, 600.0), &mut t);
    }

    #[test]
    fn references_library_with_no_storyboard_still_renders_empty_state() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        // even with vault pictures and show_vault on, no library means an
        // empty references state (never a fallback to the vault).
        std::fs::create_dir_all(root.join("img")).unwrap();
        image::RgbaImage::from_pixel(64, 48, image::Rgba([30, 120, 200, 255]))
            .save(root.join("img/a.png"))
            .unwrap();
        ImagesState::save_settings(
            &root,
            serde_json::json!({ "shared": "", "show_vault": true }),
        );
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        app.vault = Some(crate::vault::Vault::open(&root, ctx.clone()));
        app.sc = Some(crate::sc::Sc::load(&techne_core::vault::config_dir(&root)));
        app.enter_visual_references();
        let mut t = 1.0;
        for _ in 0..4 {
            pass(&mut app, &ctx, egui::vec2(1280.0, 800.0), &mut t);
        }
        for _ in 0..20 {
            pass(&mut app, &ctx, egui::vec2(1280.0, 800.0), &mut t);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(app.images.entries.is_empty(), "references never falls back to the vault");
        assert!(app
            .studio
            .as_ref()
            .is_some_and(|s| s.visual.tab == Tab::References));
        assert!(!app.images_mode);
        app.images.new_moodboard();
        pass(&mut app, &ctx, egui::vec2(1280.0, 800.0), &mut t);
        assert!(app.images.mb.board_open());
    }
}
