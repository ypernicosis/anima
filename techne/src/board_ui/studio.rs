//! The Clip Studio-shaped paint workspace.
//!
//! Same document, brushes, layers and frames as the classic storyboard tab,
//! rearranged around the hand: pages on the far left, a vertical tool rail
//! beside the canvas, the colour and layer palette on the right, and the
//! brush's properties on a contextual strip above the paper.

use super::*;

impl BoardEditor {
    pub(super) fn paint_studio(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) -> Option<String> {
        let mut toast = None;
        let outer = ui.available_rect_before_wrap();
        let full = if p.wallpaper { outer.shrink2(egui::vec2(4.0, 4.0)) } else { outer };
        if p.wallpaper {
            let painter = ui.painter();
            painter.rect_filled(full, 12.0, p.paper_tint);
            painter.rect_stroke(full, 12.0, egui::Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
        }
        let top_h = 34.0;
        let top = egui::Rect::from_min_max(full.min, egui::pos2(full.max.x, full.min.y + top_h));
        let body = egui::Rect::from_min_max(egui::pos2(full.min.x, top.max.y + 1.0), full.max);
        let page_w = if self.doc.kind() == "canvas" { 0.0 } else { 164.0 };
        let rail_w = 44.0;
        let right_w = 238.0;
        let pages = egui::Rect::from_min_max(body.min, egui::pos2(body.min.x + page_w, body.max.y));
        let rail = egui::Rect::from_min_max(egui::pos2(pages.max.x, body.min.y), egui::pos2(pages.max.x + rail_w, body.max.y));
        let right = egui::Rect::from_min_max(egui::pos2(body.max.x - right_w, body.min.y), body.max);
        let center_all = egui::Rect::from_min_max(egui::pos2(rail.max.x, body.min.y), egui::pos2(right.min.x, body.max.y));
        let settings_h = 32.0;
        let settings = egui::Rect::from_min_max(center_all.min, egui::pos2(center_all.max.x, center_all.min.y + settings_h));
        let strip_h = if self.has_timeline() { 96.0 } else { 0.0 };
        let canvas = egui::Rect::from_min_max(
            egui::pos2(center_all.min.x, settings.max.y),
            egui::pos2(center_all.max.x, center_all.max.y - strip_h),
        );
        let strip = if strip_h > 0.0 {
            Some(egui::Rect::from_min_max(egui::pos2(center_all.min.x, canvas.max.y), center_all.max))
        } else {
            None
        };
        let chrome = if p.wallpaper { egui::Color32::TRANSPARENT } else { p.bg_secondary };
        // top bar
        ui.painter().rect_filled(top, 0.0, if p.wallpaper { egui::Color32::TRANSPARENT } else { p.bg_secondary });
        ui.painter().hline(top.x_range(), top.bottom() - 0.5, egui::Stroke::new(1.0_f32, p.border));
        ui.scope_builder(egui::UiBuilder::new().max_rect(top.shrink2(egui::vec2(10.0, 3.0))), |ui| {
            self.paint_top(ui, p, &mut toast);
        });
        // left pages
        if page_w > 0.0 {
            ui.painter().rect_filled(pages, 0.0, chrome);
            ui.painter().vline(pages.right() - 0.5, pages.y_range(), egui::Stroke::new(1.0_f32, p.border));
            ui.scope_builder(egui::UiBuilder::new().max_rect(pages.shrink2(egui::vec2(10.0, 8.0))), |ui| {
                self.frames_ui(ui, p);
            });
        }
        // tool rail
        ui.painter().rect_filled(rail, 0.0, if p.wallpaper { egui::Color32::TRANSPARENT } else { p.bg_secondary });
        ui.painter().vline(rail.right() - 0.5, rail.y_range(), egui::Stroke::new(1.0_f32, p.border));
        ui.scope_builder(egui::UiBuilder::new().max_rect(rail.shrink2(egui::vec2(2.0, 6.0))), |ui| {
            self.paint_rail(ui, p);
        });
        // right palette
        ui.painter().rect_filled(right, 0.0, chrome);
        ui.painter().vline(right.left() + 0.5, right.y_range(), egui::Stroke::new(1.0_f32, p.border));
        ui.scope_builder(egui::UiBuilder::new().max_rect(right.shrink2(egui::vec2(10.0, 8.0))), |ui| {
            egui::ScrollArea::vertical().id_salt("paint-right").auto_shrink([false, false]).show(ui, |ui| {
                self.paint_colors(ui, p);
                ui.add_space(4.0);
                crate::kit::hairline(ui, p);
                ui.add_space(4.0);
                self.layers_ui(ui, p);
                if self.doc.kind() != "canvas" {
                    ui.add_space(6.0);
                    crate::kit::hairline(ui, p);
                    egui::CollapsingHeader::new(egui::RichText::new("referências").size(11.0).color(p.muted))
                        .id_salt("paint-refs")
                        .default_open(false)
                        .show(ui, |ui| self.refs_ui(ui, p));
                }
            });
        });
        // settings strip
        ui.painter().rect_filled(settings, 0.0, if p.wallpaper { egui::Color32::TRANSPARENT } else { p.bg });
        ui.painter().hline(settings.x_range(), settings.bottom() - 0.5, egui::Stroke::new(1.0_f32, p.border));
        ui.scope_builder(egui::UiBuilder::new().max_rect(settings.shrink2(egui::vec2(10.0, 2.0))), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                if let Some(k) = self.brush() {
                    let s = self.settings.get_mut(&k).expect("brush settings");
                    ui.label(crate::kit::icon(icons::CIRCLE, 12.0).color(p.faint)).on_hover_text("tamanho");
                    ui.spacing_mut().slider_width = 82.0;
                    ui.add(egui::Slider::new(&mut s.size, 1.0..=300.0).logarithmic(true).show_value(false));
                    ui.label(RichText::new(format!("{:.0}", s.size)).size(11.0).color(p.muted));
                    ui.separator();
                    ui.label(RichText::new("opacidade").size(10.0).color(p.faint));
                    ui.add(egui::Slider::new(&mut s.opacity, 0.05..=1.0).show_value(false));
                    ui.label(RichText::new("estabilização").size(10.0).color(p.faint));
                    ui.add(egui::Slider::new(&mut s.smoothing, 0.0..=0.95).show_value(false));
                    ui.label(RichText::new("dureza").size(10.0).color(p.faint));
                    ui.add(egui::Slider::new(&mut s.hardness, 0.0..=1.0).show_value(false));
                } else {
                    self.tool_options(ui, p);
                }
            });
        });
        // canvas
        ui.scope_builder(egui::UiBuilder::new().max_rect(canvas), |ui| {
            if let Some(t) = self.canvas_ui(ui, p) {
                toast = Some(t);
            }
        });
        // timeline (animatic / presentation)
        if let Some(s) = strip {
            ui.painter().rect_filled(s, 0.0, if p.wallpaper { egui::Color32::TRANSPARENT } else { p.bg });
            ui.painter().hline(s.x_range(), s.top() + 0.5, egui::Stroke::new(1.0_f32, p.border));
            ui.scope_builder(egui::UiBuilder::new().max_rect(s.shrink2(egui::vec2(10.0, 6.0))), |ui| {
                self.timeline_ui(ui, p);
            });
        }
        if let Some(e) = self.error.take() {
            toast = Some(e);
        }
        toast
    }

    fn paint_top(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette, toast: &mut Option<String>) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label(crate::kit::icon(icons::PEN_TOOL, 15.0).color(p.muted));
            let name = self.path.rsplit('/').next().unwrap_or(&self.path).trim_end_matches(".storyboard").to_string();
            ui.label(RichText::new(name).font(crate::kit::medium(13.0)).color(p.text));
            let kind = match self.doc.kind() {
                "canvas" => "tela",
                "animatic" => "animática",
                "presentation" => "prancha",
                "webtoon" => "webtoon",
                "manga" => "mangá",
                _ => "storyboard",
            };
            ui.label(RichText::new(format!("· {kind}")).size(10.5).color(p.faint));
            ui.separator();
            ui.label(RichText::new(format!("{:.0}%", self.zoom * 100.0)).size(10.5).color(p.faint));
            if crate::kit::icon_button_sized(ui, icons::MAXIMIZE, "Ajustar à tela (0)", false, p, 24.0, 13.0).clicked() {
                self.fit = true;
            }
            let onion = self.doc.board["onion"]["enabled"].as_bool().unwrap_or(false);
            if crate::kit::icon_button_sized(ui, icons::LAYERS_2, "Papel de cebola (O)", onion, p, 24.0, 13.0).clicked() {
                self.doc.board["onion"]["enabled"] = json!(!onion);
                self.invalidate();
                self.schedule_save();
            }
            if crate::kit::icon_button_sized(ui, icons::FOCUS, "Modo foco (Tab): só o desenho e a referência", false, p, 24.0, 13.0).clicked() {
                self.fx.on = true;
                self.fit = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::kit::icon_button_sized(ui, icons::UNDO_2, "Desfazer (Cmd+Z)", false, p, 24.0, 13.0).clicked() {
                    self.undo();
                }
                if crate::kit::icon_button_sized(ui, icons::REDO_2, "Refazer (Cmd+Shift+Z)", false, p, 24.0, 13.0).clicked() {
                    self.redo();
                }
                self.export_menu(ui, p);
                if self.doc.kind() != "canvas" && crate::kit::icon_button_sized(ui, icons::FILE_DOWN, "Prancha em PDF", false, p, 24.0, 13.0).clicked() {
                    if self.is_pages() {
                        self.export_pages_pdf();
                    } else {
                        self.export_presentation_pdf();
                    }
                }
                if self.is_pages() && crate::kit::icon_button_sized(ui, icons::PLUS, "Novo quadro depois deste", false, p, 24.0, 13.0).clicked() {
                    let f = self.frame;
                    let mut new = 0;
                    self.structure(|d| new = techne_core::board::pages::add_page(d, f + 1, "one"));
                    self.frame = new;
                    self.invalidate();
                }
            });
        });
        let _ = toast;
    }

    fn paint_rail(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let pages_kind = self.is_pages();
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(2.0);
            for (t, glyph, tip) in [
                (Tool::Brush(BrushKind::Pencil), icons::PENCIL, "Lápis (B)"),
                (Tool::Brush(BrushKind::Pen), icons::PEN_TOOL, "Caneta (P)"),
                (Tool::Brush(BrushKind::Brush), icons::PAINTBRUSH, "Pincel"),
                (Tool::Brush(BrushKind::Marker), icons::HIGHLIGHTER, "Marcador"),
                (Tool::Brush(BrushKind::Eraser), icons::ERASER, "Borracha (E)"),
                (Tool::Fill, icons::PAINT_BUCKET, "Balde (G)"),
                (Tool::Lasso, icons::LASSO, "Laço (L)"),
                (Tool::Lace, icons::SPARKLES, "Renda (R): laço na roupa e aplica"),
                (Tool::Shape, icons::SHAPES, "Formas (U)"),
                (Tool::Select, icons::SQUARE_DASHED, "Seleção (M)"),
                (Tool::Move, icons::MOVE, "Mover (V)"),
                (Tool::Hand, icons::HAND, "Mão (H)"),
                (Tool::Picker, icons::PIPETTE, "Conta-gotas (I)"),
                (Tool::Panel, icons::SQUARE_SPLIT_HORIZONTAL, "Quadros (J)"),
                (Tool::Balloon, icons::MESSAGE_CIRCLE, "Balões (W)"),
            ] {
                if matches!(t, Tool::Panel | Tool::Balloon) && !pages_kind {
                    continue;
                }
                let sel = self.tool == t;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(36.0, 32.0), Sense::click());
                if sel {
                    ui.painter().rect_filled(rect, 8.0, p.bg);
                    ui.painter().rect_stroke(rect, 8.0, egui::Stroke::new(1.0_f32, p.border_strong), egui::StrokeKind::Inside);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, 8.0, p.bg_hover);
                }
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, glyph, crate::kit::icon_font(16.0), if sel { p.text } else { p.muted });
                if resp.on_hover_text(tip).clicked() {
                    self.tool = t;
                }
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                let joined = self.spread().is_some() && self.is_joined();
                if self.spread().is_some() && crate::kit::icon_button_sized(ui, icons::BOOK_OPEN, if joined { "Separar as páginas" } else { "Unir as páginas" }, joined, p, 30.0, 13.0).clicked() {
                    self.toggle_joined();
                }
            });
        });
    }

    fn paint_colors(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let palette = self.doc.palette();
        let recent = self.recent_colors();
        let current = Color32::from_rgb(self.color[0], self.color[1], self.color[2]);
        let mut picked: Option<String> = None;
        let mut add = false;
        let mut removed: Option<String> = None;
        let mut reset = false;
        let mut hsv = self.hsv;
        let mut hsv_changed = false;
        ui.horizontal(|ui| {
            let (rect, trigger) = ui.allocate_exact_size(egui::vec2(38.0, 30.0), Sense::click());
            ui.painter().circle_filled(rect.center(), 12.0, current);
            ui.painter().circle_stroke(rect.center(), 14.0, egui::Stroke::new(1.0_f32, p.border_strong));
            let r = trigger.on_hover_text("Cor · abre o seletor");
            egui::Popup::from_toggle_button_response(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(crate::color_ui::WIDTH);
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 7.0);
                hsv_changed |= crate::color_ui::picker(ui, &mut hsv, p);
                if !recent.is_empty() {
                    ui.label(RichText::new("Recentes").font(crate::kit::medium(10.0)).color(p.faint));
                    if let Some(h) = crate::color_ui::recent(ui, &recent, current, p) {
                        picked = Some(h);
                    }
                }
                let (a, r) = crate::color_ui::palette_header(ui, palette.len(), p);
                add |= a;
                reset |= r;
                let g = crate::color_ui::palette_grid(ui, &palette, current, p);
                if g.picked.is_some() {
                    picked = g.picked;
                }
                if g.removed.is_some() {
                    removed = g.removed;
                }
            });
            ui.vertical(|ui| {
                ui.label(RichText::new("cor").size(10.0).color(p.faint));
                ui.label(RichText::new(self.color_hex()).size(10.5).color(p.muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::kit::icon_button_sized(ui, icons::PALETTE, "Todas as cores", false, p, 24.0, 13.0).clicked() {
                    egui::Popup::open_id(ui.ctx(), r.id.with("popup"));
                }
            });
        });
        ui.add_space(3.0);
        // the first twelve at one glance, in two rows of six
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for sw in palette.iter().take(12) {
                let col = crate::color_ui::color(sw);
                let (rect, r) = ui.allocate_exact_size(egui::vec2(31.0, 22.0), Sense::click());
                ui.painter().rect_filled(rect, 5.0, col);
                ui.painter().rect_stroke(rect, 5.0, egui::Stroke::new(1.0_f32, Color32::from_black_alpha(28)), egui::StrokeKind::Inside);
                if col == current {
                    ui.painter().rect_stroke(rect.expand(1.0), 6.0, egui::Stroke::new(1.5_f32, p.text), egui::StrokeKind::Inside);
                }
                if r.on_hover_text(sw).clicked() {
                    picked = Some(sw.clone());
                }
            }
        });
        if !recent.is_empty() {
            ui.add_space(2.0);
            if let Some(h) = crate::color_ui::recent(ui, &recent, current, p) {
                picked = Some(h);
            }
        }
        if hsv_changed {
            self.set_hsv(hsv);
        }
        if let Some(h) = picked {
            let c = crate::color_ui::color(&h);
            self.set_color([c.r(), c.g(), c.b()]);
            self.remember_color(&h);
            if matches!(self.tool, Tool::Brush(BrushKind::Eraser) | Tool::Hand | Tool::Picker) {
                self.tool = Tool::Brush(BrushKind::Pen);
            }
        }
        if add {
            let hex = self.color_hex();
            self.add_to_palette(&hex);
        }
        if let Some(h) = removed {
            self.remove_from_palette(&h);
        }
        if reset {
            self.reset_palette();
        }
    }
}
