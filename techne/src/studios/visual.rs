//! Visual studio: two modes, one workshop.
//!
//! **pintura** is the Clip Studio-shaped workspace around the storyboard
//! engine: canvas, brushes, layers, pages and references. **modelagem** is the
//! Blender-shaped one: object/edit modes, a BMesh cage, a modifier stack and a
//! software viewport. The two tools that feed both — the picture library
//! (Pinterest imports included) and the procedural lace — live above the
//! modes, not beside them, so switching mode never loses them.

use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::{header, Studio};
use eframe::egui;
use egui::{Color32, RichText, Sense};
use std::path::{Path, PathBuf};
use techne_core::board::pages::{self, KindOptions};
use techne_core::board::tile::encode_png;
use techne_core::lace;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Paint,
    Model,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Materials,
    Lace,
    Print,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::Materials => "materiais",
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
    pub material_query: String,
    #[allow(dead_code)]
    pub material_note: String,
    /// The last picture sent to the library, for the "send" shortcuts.
    pub last_material: Option<String>,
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
            material_query: String::new(),
            material_note: String::new(),
            last_material: None,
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

impl App {
    /// The visual studio screen. Returns false when the studio should close.
    pub(crate) fn visual_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;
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
        // mode row: two modes, then the tools that feed both
        let mut open_tab = false;
        let root = self.vault.as_ref().map(|v| v.root.clone());
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            if let Some(i) = kit::segmented(
                ui,
                &[("", "pintura"), ("", "modelagem")],
                if st.visual.tab == Tab::Paint { 0 } else { 1 },
                p,
            ) {
                st.visual.tab = if i == 0 { Tab::Paint } else { Tab::Model };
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
            if kit::quiet(ui, Some(icons::IMAGES), "materiais", p)
                .on_hover_text("A biblioteca de imagens do cofre (Pinterest incluído)")
                .clicked()
            {
                st.visual.tool = Some(Tool::Materials);
            }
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
                Tool::Materials => self.visual_materials(st, ui),
                Tool::Lace => self.visual_lace_tool(st, ui),
                Tool::Print => self.visual_print_tool(st, ui),
            }
            return true;
        }
        crate::kit::rule(ui, p);
        ui.add_space(4.0);
        match st.visual.tab {
            Tab::Paint => self.visual_paint(st, ui),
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

    // ── the shared library ───────────────────────────────────────────────

    fn visual_materials(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        self.images.open(&root, &ctx);
        self.images.show_vault = true;
        // The scan is asynchronous; consume its result before deciding the
        // grid is empty (otherwise the first frame's "empty" return would
        // leave the receiver unread forever).
        self.images.poll(&ctx);
        let top =
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 34.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| {
            ui.horizontal(|ui| {
                ui.allocate_ui(egui::vec2(250.0, 28.0), |ui| {
                    let mut q = st.visual.material_query.clone();
                    if kit::search_field(ui, &mut q, "Buscar por nome ou pasta", p).changed() {
                        st.visual.material_query = q;
                    }
                });
            });
        });
        ui.add_space(6.0);
        let q = st.visual.material_query.to_lowercase();
        let shown: Vec<usize> = self
            .images
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                q.is_empty()
                    || e.name.to_lowercase().contains(&q)
                    || e.folder.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .take(400)
            .collect();
        if shown.is_empty() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(
                    RichText::new("nenhuma imagem na biblioteca")
                        .size(14.0)
                        .color(p.text),
                );
                ui.add_space(6.0);
                if kit::primary(ui, "abrir a biblioteca", p).clicked() {
                    self.images_mode = true;
                    self.journal_mode = false;
                    self.tracker_mode = false;
                }
            });
            return;
        }
        let mut action: Option<(usize, &'static str)> = None;
        egui::ScrollArea::vertical()
            .id_salt("materials-grid")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let card_w = 176.0;
                let cols = ((ui.available_width() + 8.0) / (card_w + 8.0))
                    .floor()
                    .max(1.0) as usize;
                for chunk in shown.chunks(cols) {
                    ui.horizontal(|ui| {
                        for &i in chunk {
                            let (name, w, h) = {
                                let e = &self.images.entries[i];
                                (e.name.clone(), e.width, e.height)
                            };
                            let card = egui::vec2(card_w, card_w * 0.82 + 42.0);
                            let (rect, resp) = ui.allocate_exact_size(card, Sense::click());
                            ui.painter().rect_filled(rect, 8.0, p.bg_secondary);
                            ui.painter().rect_stroke(
                                rect,
                                8.0,
                                egui::Stroke::new(
                                    1.0_f32,
                                    if resp.hovered() {
                                        p.border_strong
                                    } else {
                                        p.border
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            let img = egui::Rect::from_min_size(
                                rect.min + egui::vec2(4.0, 4.0),
                                egui::vec2(card.x - 8.0, card.y - 46.0),
                            );
                            if let Some(t) = self.images.thumb_for(i, img.width() * 2.0) {
                                painter_image_cover(ui, t, img, &name, &w, &h);
                            } else {
                                ui.painter().rect_filled(img, 5.0, p.bg_hover);
                            }
                            let label = egui::Rect::from_min_max(
                                egui::pos2(rect.left() + 7.0, img.bottom() + 3.0),
                                egui::pos2(rect.right() - 7.0, rect.bottom() - 3.0),
                            );
                            ui.painter().text(
                                label.left_top(),
                                egui::Align2::LEFT_TOP,
                                truncate(&name, 24),
                                egui::FontId::proportional(11.0),
                                p.text,
                            );
                            let resp = resp.on_hover_text(if st.visual.tab == Tab::Model {
                                "Clique: usar como referência no 3D · botão direito: mais ações"
                            } else {
                                "Clique: pôr nas referências · botão direito: mais ações"
                            });
                            if resp.clicked() && action.is_none() {
                                action = Some((
                                    i,
                                    if st.visual.tab == Tab::Model {
                                        "3D"
                                    } else {
                                        "ref"
                                    },
                                ));
                            }
                            resp.context_menu(|ui| {
                                if kit::menu_item(ui, icons::IMAGE, "pôr nas referências", p) {
                                    action = Some((i, "ref"));
                                    ui.close();
                                }
                                if kit::menu_item(ui, icons::LAYERS, "colocar no quadro", p) {
                                    action = Some((i, "quadro"));
                                    ui.close();
                                }
                                if kit::menu_item(ui, icons::SHAPES, "referência no 3D", p) {
                                    action = Some((i, "3D"));
                                    ui.close();
                                }
                                if kit::menu_item(ui, icons::PALETTE, "textura do material 3D", p) {
                                    action = Some((i, "textura"));
                                    ui.close();
                                }
                                if kit::menu_item(ui, icons::FILTER, "abrir na retícula", p) {
                                    action = Some((i, "retícula"));
                                    ui.close();
                                }
                            });
                        }
                    });
                    ui.add_space(8.0);
                }
            });
        if let Some((i, what)) = action {
            let e = self.images.entries[i].clone();
            st.visual.last_material = Some(e.key.clone());
            let path = PathBuf::from(&e.abs);
            match what {
                "ref" => self.material_to_paint(st, &path, false),
                "quadro" => self.material_to_paint(st, &path, true),
                "3D" => match st.model.set_reference(&ctx, &path) {
                    Ok(()) => {
                        st.visual.tab = Tab::Model;
                        st.toast = Some(format!("referência no 3D: {}", e.name));
                    }
                    Err(err) => st.toast = Some(err),
                },
                "textura" => {
                    st.model.use_texture(&path);
                    st.visual.tab = Tab::Model;
                }
                _ => {
                    st.visual.tool = Some(Tool::Print);
                    st.visual.print.open(&e.key);
                }
            }
        }
        self.images.poll(&ctx);
    }

    fn material_to_paint(&mut self, st: &mut Studio, path: &Path, place: bool) {
        if let Some(b) = st.visual.board.as_mut() {
            b.add_reference_paths(&[path.to_path_buf()]);
            if place {
                b.place_current_reference();
            }
            st.toast = Some(
                if place {
                    "imagem colocada no quadro"
                } else {
                    "imagem nas referências"
                }
                .into(),
            );
            st.visual.tab = Tab::Paint;
        } else {
            st.toast = Some("abra um storyboard na pintura para receber a imagem".into());
        }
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

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let t: String = s.chars().take(n.saturating_sub(1)).collect();
        format!("{t}…")
    }
}

/// Draw a picture filling `rect`, cropped to its aspect (the library's mosaic
/// uses the same trick). `w` and `h` come from the index so even a picture
/// without a loaded preview keeps its proportions.
fn painter_image_cover(
    ui: &egui::Ui,
    tex: egui::TextureId,
    rect: egui::Rect,
    _name: &str,
    w: &u32,
    h: &u32,
) {
    let aspect = if *h > 0 { *w as f32 / *h as f32 } else { 1.0 };
    let target = rect.width() / rect.height().max(1.0);
    let uv = if aspect > target {
        let k = target / aspect;
        egui::Rect::from_min_max(
            egui::pos2((1.0 - k) * 0.5, 0.0),
            egui::pos2(1.0 - (1.0 - k) * 0.5, 1.0),
        )
    } else {
        let k = aspect / target;
        egui::Rect::from_min_max(
            egui::pos2(0.0, (1.0 - k) * 0.5),
            egui::pos2(1.0, 1.0 - (1.0 - k) * 0.5),
        )
    };
    ui.painter().image(tex, rect, uv, Color32::WHITE);
}
