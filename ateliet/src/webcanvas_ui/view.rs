//! O desenho do estúdio: barra de comando/omnibox, painel de páginas e
//! pesquisa, mapa espacial, grade, comparação, foco e overlays. Tudo é
//! composto à mão com `Painter`/`interact` e tokens do `Palette`; o único
//! widget egui usado é o `TextEdit` (sem moldura, dentro de campos pintados).

use super::*;
use crate::icons;
use crate::kit;
use crate::theme::{contrast, mix, veil, Palette};
use chrome::{
    card, ellipsis, frame_shadow, icon_button, keycap, keycap_width, label_button, studio_bg,
    text_area, text_left, CARD_RADIUS, CTL_RADIUS, FRAME_HEADER, MARGIN, PANEL_W, STATUS_H,
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui};
use std::time::{Duration, Instant};

fn world_rect(r: Rect) -> WorldRect {
    WorldRect {
        x: r.left() as f64,
        y: r.top() as f64,
        w: r.width() as f64,
        h: r.height() as f64,
    }
}
fn screen_rect(r: WorldRect) -> Rect {
    Rect::from_min_size(pos2(r.x as f32, r.y as f32), vec2(r.w as f32, r.h as f32))
}
fn zone_color(hex: &str, p: Palette) -> Color32 {
    let h = hex.trim_start_matches('#');
    if h.len() == 6 {
        if let Ok(v) = u32::from_str_radix(h, 16) {
            return Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        }
    }
    p.accent
}
fn frame_title(f: &ateliet_core::webcanvas::Frame) -> String {
    if f.title.trim().is_empty() {
        host_of(&f.url)
    } else {
        f.title.trim().to_string()
    }
}
fn short_url(url: &str) -> String {
    let s = url
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    s.trim_end_matches('/').to_string()
}
fn state_color(state: FrameState, p: Palette) -> Color32 {
    match state {
        FrameState::Ready => p.accent_strong,
        FrameState::Loading => p.muted,
        FrameState::Error => p.error,
        FrameState::Dormant => p.faint,
    }
}
fn danger_button(ui: &mut Ui, rect: Rect, label: &str, p: Palette) -> egui::Response {
    let id = ui.make_persistent_id((
        "wc-danger",
        label,
        rect.min.x.to_bits(),
        rect.min.y.to_bits(),
    ));
    let r = ui.interact(rect, id, Sense::click());
    let fill = if r.is_pointer_button_down_on() {
        mix(p.error, p.text, 0.2)
    } else {
        p.error
    };
    ui.painter().rect_filled(rect, CTL_RADIUS, fill);
    let fg = if contrast(Color32::WHITE, p.error)
        >= contrast(Color32::from_rgb(0x12, 0x12, 0x12), p.error)
    {
        Color32::WHITE
    } else {
        Color32::from_rgb(0x12, 0x12, 0x12)
    };
    let g = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), kit::medium(12.5), fg));
    ui.painter().galley(rect.center() - g.size() / 2.0, g, fg);
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// Quebra uma sequência de larguras em linhas que cabem em `max_w`,
/// preservando a ordem e um `gap` horizontal entre itens da mesma linha.
/// Um item maior que `max_w` fica sozinho na sua linha (nunca some).
fn flow_rows(widths: &[f32], gap: f32, max_w: f32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut used = 0.0_f32;
    for (i, &w) in widths.iter().enumerate() {
        let needed = if cur.is_empty() { w } else { used + gap + w };
        if !cur.is_empty() && needed > max_w {
            rows.push(std::mem::take(&mut cur));
            used = w;
        } else {
            used = needed;
        }
        cur.push(i);
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

/// Largura do seletor de canvas na barra: some para um botão-só-globo quando
/// a janela fica bem estreita, nunca espreme a omnibox contra os botões.
fn bar_selector_width(bar_w: f32) -> f32 {
    if bar_w >= 900.0 {
        176.0
    } else if bar_w >= 560.0 {
        128.0
    } else if bar_w >= 480.0 {
        104.0
    } else {
        0.0
    }
}

fn tile_body(outer: Rect) -> Rect {
    Rect::from_min_max(
        pos2(outer.left() + 1.0, outer.top() + FRAME_HEADER),
        pos2(outer.right() - 1.0, outer.bottom() - 1.0),
    )
}

fn tile_cells(rect: Rect, frames: &[ateliet_core::webcanvas::Frame]) -> Vec<(Id, Rect)> {
    let cells = grid_cells(frames.len(), world_rect(rect), 14.0, 0);
    frames
        .iter()
        .zip(cells)
        .map(|(f, c)| (f.id, screen_rect(c)))
        .collect()
}

impl WebCanvasEditor {
    fn compare_ids(&self) -> Vec<Id> {
        let pinned = self.canvas.pinned();
        if !pinned.is_empty() {
            pinned.into_iter().take(4).collect()
        } else {
            self.canvas.frames.iter().take(4).map(|f| f.id).collect()
        }
    }

    fn compare_cells(&self, rect: Rect) -> Vec<(Id, Rect)> {
        let ids = self.compare_ids();
        let cells = grid_cells(ids.len(), world_rect(rect), 14.0, 0);
        ids.iter()
            .zip(cells)
            .map(|(id, c)| (*id, screen_rect(c)))
            .collect()
    }

    fn layout_cells(&self, layout: LayoutMode, rect: Rect) -> Vec<(Id, Rect)> {
        match layout {
            LayoutMode::Tiles => tile_cells(rect, &self.canvas.frames),
            LayoutMode::Compare => self.compare_cells(rect),
            LayoutMode::Canvas => self
                .canvas
                .frames
                .iter()
                .filter_map(|f| self.frame_rect(f.id).map(|r| (f.id, r)))
                .collect(),
        }
    }

    fn frame_under_pointer(&self, q: Pos2) -> Option<Id> {
        if self.focus.is_some() {
            return None;
        }
        match self.canvas.layout {
            LayoutMode::Canvas => self.frame_at(q),
            LayoutMode::Tiles | LayoutMode::Compare => self
                .layout_cells(self.canvas.layout, self.canvas_rect)
                .into_iter()
                .rev()
                .find(|(_, r)| r.contains(q))
                .map(|(id, _)| id),
        }
    }

    // ── entrada principal ────────────────────────────────────────────────

    pub fn show(&mut self, ui: &mut Ui, cx: &Cx, names: &[String]) -> Vec<Out> {
        let ctx = ui.ctx().clone();
        let p = cx.palette;
        self.poll_native(&ctx);
        let full = ui.available_rect_before_wrap();
        if !full.is_positive() {
            return std::mem::take(&mut self.out);
        }
        ui.painter_at(full).rect_filled(full, 0.0, studio_bg(p));
        if !self.layout_ready {
            self.layout_ready = true;
            if full.width() < 1040.0 {
                self.left_open = false;
            }
        }
        let bar = Rect::from_min_size(
            pos2(full.left() + MARGIN, full.top() + MARGIN),
            vec2((full.width() - 2.0 * MARGIN).max(240.0), chrome::BAR_H),
        );
        let status = Rect::from_min_size(
            pos2(full.left() + MARGIN, full.bottom() - MARGIN - STATUS_H),
            vec2((full.width() - 2.0 * MARGIN).max(240.0), STATUS_H),
        );
        let content_top = bar.bottom() + 10.0;
        let content_bottom = (status.top() - 8.0).max(content_top + 80.0);
        let show_panel = self.left_open && self.focus.is_none();
        let panel_rect = if show_panel {
            Rect::from_min_size(
                pos2(full.left() + MARGIN, content_top),
                vec2(
                    PANEL_W.min(full.width() * 0.34),
                    (content_bottom - content_top).max(120.0),
                ),
            )
        } else {
            Rect::NOTHING
        };
        let canvas_rect = if show_panel {
            Rect::from_min_max(
                pos2(panel_rect.right() + 10.0, content_top),
                pos2(full.right() - MARGIN, content_bottom),
            )
        } else {
            Rect::from_min_max(
                pos2(full.left() + MARGIN, content_top),
                pos2(full.right() - MARGIN, content_bottom),
            )
        };
        self.canvas_rect = canvas_rect;

        self.handle_shortcuts(&ctx);

        if let Some(id) = self.focus {
            if self.canvas.frame(id).is_some() {
                self.focus_view(ui, &ctx, p, canvas_rect, id);
            } else {
                self.focus = None;
            }
        } else {
            match self.canvas.layout {
                LayoutMode::Canvas => self.canvas_view(ui, &ctx, p, canvas_rect),
                LayoutMode::Tiles => self.tiles_view(ui, &ctx, p, canvas_rect),
                LayoutMode::Compare => self.compare_view(ui, &ctx, p, canvas_rect),
            }
        }
        if show_panel {
            self.panel_ui(ui, &ctx, p, panel_rect);
        }
        self.bar_ui(ui, &ctx, p, bar, names);
        self.status_ui(ui, &ctx, p, status);
        self.overlays_ui(ui, &ctx, p, full);

        self.maybe_save(&ctx);
        if !self.live.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if let Some((_, at)) = self.pulse {
            if at.elapsed() < Duration::from_millis(750) {
                ctx.request_repaint();
            }
        }
        std::mem::take(&mut self.out)
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.overlay_open() {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let (cmd_l, cmd_f, cmd1, cmd2, cmd3, shift1, plus, minus, zero, esc, del, space, reopen) =
            ctx.input(|i| {
                let cmd = i.modifiers.command;
                (
                    cmd && i.key_pressed(egui::Key::L),
                    cmd && i.key_pressed(egui::Key::F),
                    cmd && i.key_pressed(egui::Key::Num1),
                    cmd && i.key_pressed(egui::Key::Num2),
                    cmd && i.key_pressed(egui::Key::Num3),
                    i.modifiers.shift && i.key_pressed(egui::Key::Num1),
                    i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                    i.key_pressed(egui::Key::Minus),
                    i.key_pressed(egui::Key::Num0),
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                    i.key_pressed(egui::Key::Space),
                    cmd && i.modifiers.shift && i.key_pressed(egui::Key::T),
                )
            });
        if cmd_l || (cmd_f && !typing) {
            self.focus_omnibox = true;
            return;
        }
        if typing {
            return;
        }
        if cmd1 {
            self.focus = None;
            self.set_layout(LayoutMode::Canvas);
        } else if cmd2 {
            self.focus = None;
            self.set_layout(LayoutMode::Tiles);
        } else if cmd3 {
            self.focus = None;
            self.set_layout(LayoutMode::Compare);
        } else if reopen {
            self.reopen_closed();
        } else if esc {
            if self.focus.is_some() {
                self.exit_focus();
            } else {
                self.selected = None;
            }
        } else if space {
            if let Some(q) = ctx.input(|i| i.pointer.hover_pos()) {
                if self.canvas_rect.contains(q) {
                    if let Some(id) = self.frame_under_pointer(q) {
                        self.enter_focus(id);
                    }
                }
            }
        } else if del {
            if let Some(id) = self.selected.take() {
                self.close_frame(id);
            }
        } else if shift1 && self.canvas.layout == LayoutMode::Canvas && self.focus.is_none() {
            self.fit();
        } else if self.focus.is_none() && self.canvas.layout == LayoutMode::Canvas {
            if plus {
                self.zoom_by(1.2);
            } else if minus {
                self.zoom_by(1.0 / 1.2);
            } else if zero {
                self.zoom_to_one();
            }
        }
    }

    fn zoom_by(&mut self, factor: f32) {
        if !self.canvas_rect.is_positive() {
            return;
        }
        let c = self.canvas_rect.center();
        let before = self.to_world(c);
        self.zoom = (self.zoom * factor).clamp(0.05, 3.0);
        self.pan = c - self.canvas_rect.min - vec2(before.0 as f32, before.1 as f32) * self.zoom;
        self.last_zoom_change = Some(Instant::now());
        self.changed();
    }

    fn zoom_to_one(&mut self) {
        if !self.canvas_rect.is_positive() {
            return;
        }
        let c = self.canvas_rect.center();
        let before = self.to_world(c);
        self.zoom = 1.0;
        self.pan = c - self.canvas_rect.min - vec2(before.0 as f32, before.1 as f32);
        self.last_zoom_change = Some(Instant::now());
        self.changed();
    }

    // ── barra de comando ─────────────────────────────────────────────────

    fn submit_omnibox(&mut self, ctx: &egui::Context) {
        let text = self.omnibox.trim().to_string();
        if text.is_empty() {
            return;
        }
        let batch = parse_url_batch(&text);
        if !batch.urls.is_empty() {
            let ids = self.add_urls(&batch.urls);
            let n = ids.len();
            if !batch.invalid.is_empty() {
                self.out.push(Out::Toast(format!(
                    "{} endereço(s) ignorado(s): {}",
                    batch.invalid.len(),
                    batch
                        .invalid
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }
            if n > 0 {
                self.out.push(Out::Toast(format!(
                    "{n} página{} aberta{}",
                    if n == 1 { "" } else { "s" },
                    if n == 1 { "" } else { "s" }
                )));
            }
            self.omnibox.clear();
            self.search_hits.clear();
            self.search_for.clear();
            let _ = ctx;
            return;
        }
        if self.search_hits.is_empty() || self.search_for != text {
            self.search_for = text.clone();
            self.search_hits = self.canvas.search(&text);
            self.search_at = 0;
        }
        if !self.search_hits.is_empty() {
            let id = self.search_hits[self.search_at % self.search_hits.len()];
            self.search_at += 1;
            self.go_to(id);
        } else {
            let looks_url =
                text.contains("://") || (!text.contains(char::is_whitespace) && text.contains('.'));
            self.out.push(Out::Toast(if looks_url {
                "endereço inválido — só http, https ou um domínio".into()
            } else {
                "nada encontrado no canvas".into()
            }));
        }
    }

    fn bar_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        p: Palette,
        rect: Rect,
        _names: &[String],
    ) {
        let painter = ui.painter_at(rect);
        card(&painter, rect, p);
        let cy = rect.center().y;
        let labels = rect.width() >= 1120.0;
        let sel_w = bar_selector_width(rect.width());

        // esquerda: painel + seletor de canvas
        let mut x = rect.left() + 10.0;
        let toggle_rect = Rect::from_center_size(pos2(x + 16.0, cy), vec2(32.0, 32.0));
        let toggle_glyph = if self.left_open {
            icons::PANEL_LEFT_CLOSE
        } else {
            icons::PANEL_LEFT
        };
        if icon_button(
            ui,
            toggle_rect,
            toggle_glyph,
            if self.left_open {
                "esconder painel"
            } else {
                "mostrar painel"
            },
            self.left_open && self.focus.is_none(),
            p,
        )
        .clicked()
        {
            if self.focus.is_some() {
                self.exit_focus();
            }
            self.left_open = !self.left_open;
        }
        x += 38.0;
        if sel_w <= 0.0 {
            // janela muito estreita: o seletor vira só o globo (abre o mesmo
            // gerenciador), preservando espaço legível para a omnibox.
            let compact = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
            if icon_button(ui, compact, icons::GLOBE, "trocar canvas", self.manager_open, p)
                .clicked()
            {
                self.manager_open = !self.manager_open;
                self.help_open = false;
                if self.manager_open {
                    self.rename_open = false;
                    self.rename_name = self.name.clone();
                    self.delete_confirm = None;
                }
            }
            x += 40.0;
        } else {
        let sel_rect = Rect::from_min_size(pos2(x, cy - 16.0), vec2(sel_w, 32.0));
        let sel_id = ui.scope_id().with("wc-canvas-selector");
        let sel_resp = ui.interact(sel_rect, sel_id, Sense::click());
        let sel_hover = ctx.animate_bool_with_time(
            sel_id.with("h"),
            sel_resp.hovered() && !self.manager_open,
            0.12,
        );
        let sel_fill = if self.manager_open {
            p.accent_soft
        } else if sel_resp.is_pointer_button_down_on() {
            p.bg_active
        } else if sel_hover > 0.0 {
            veil(p.text, 0.07 * sel_hover)
        } else {
            Color32::TRANSPARENT
        };
        if sel_fill != Color32::TRANSPARENT {
            painter.rect_filled(sel_rect, CTL_RADIUS, sel_fill);
        }
        let fg = if self.manager_open {
            p.accent_strong
        } else {
            p.text
        };
        painter.text(
            pos2(sel_rect.left() + 15.0, cy),
            Align2::CENTER_CENTER,
            icons::GLOBE,
            kit::icon_font(15.0),
            if self.manager_open {
                p.accent_strong
            } else {
                p.muted
            },
        );
        let chevron_w = 16.0;
        text_left(
            ui,
            &painter,
            sel_rect.left() + 28.0,
            cy,
            sel_w - 28.0 - chevron_w - 6.0,
            &self.name,
            kit::medium(13.0),
            fg,
        );
        painter.text(
            pos2(sel_rect.right() - 13.0, cy),
            Align2::CENTER_CENTER,
            icons::CHEVRON_DOWN,
            kit::icon_font(13.0),
            p.muted,
        );
        if sel_resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if sel_resp.clicked() {
            self.manager_open = !self.manager_open;
            self.help_open = false;
            if self.manager_open {
                self.rename_open = false;
                self.rename_name = self.name.clone();
                self.delete_confirm = None;
            }
        }
        x += sel_w + 8.0;
        painter.vline(x, (cy - 13.0)..=(cy + 13.0), Stroke::new(1.0_f32, p.border));
        x += 10.0;
        }
        let ob_left = x;

        // direita: fechar, ajuda, salvar, modos
        let mut rx = rect.right() - 8.0;
        let close_rect = Rect::from_min_size(pos2(rx - 32.0, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, close_rect, icons::X, "fechar webcanvas", false, p).clicked() {
            self.out.push(Out::Close);
        }
        rx -= 34.0;
        let help_rect = Rect::from_min_size(pos2(rx - 32.0, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(
            ui,
            help_rect,
            icons::CIRCLE_HELP,
            "gestos e atalhos",
            self.help_open,
            p,
        )
        .clicked()
        {
            self.help_open = !self.help_open;
            self.manager_open = false;
        }
        rx -= 34.0;
        let save_w = if labels { 112.0 } else { 32.0 };
        let save_rect = Rect::from_min_size(pos2(rx - save_w, cy - 16.0), vec2(save_w, 32.0));
        let saved = if labels {
            label_button(
                ui,
                save_rect,
                Some(icons::SAVE),
                "salvar nota",
                false,
                false,
                p,
            )
        } else {
            icon_button(
                ui,
                save_rect,
                icons::SAVE,
                "salvar como nota no cofre",
                false,
                p,
            )
        };
        if saved.clicked() {
            self.save_note();
        }
        rx -= save_w + 2.0;
        rx -= 6.0;
        painter.vline(
            rx,
            (cy - 13.0)..=(cy + 13.0),
            Stroke::new(1.0_f32, p.border),
        );
        rx -= 8.0;

        // seletor de modo (mapa / grade / comparar)
        let modes = [
            (LayoutMode::Canvas, icons::MAP, "mapa"),
            (LayoutMode::Tiles, icons::LAYOUT_GRID, "grade"),
            (LayoutMode::Compare, icons::ARROW_RIGHT_LEFT, "comparar"),
        ];
        let mut widths = Vec::new();
        for (_, _, label) in modes {
            let w = if labels {
                ui.fonts_mut(|f| {
                    f.layout_no_wrap(label.to_string(), kit::medium(12.0), p.text)
                        .size()
                        .x
                }) + 35.0
            } else {
                32.0
            };
            widths.push(w.max(32.0));
        }
        let seg_w: f32 = widths.iter().sum::<f32>() + 6.0;
        let track = Rect::from_min_size(pos2(rx - seg_w, cy - 16.0), vec2(seg_w, 32.0));
        painter.rect_filled(track, 9.0, p.bg);
        painter.rect_stroke(
            track,
            9.0,
            Stroke::new(1.0_f32, p.border),
            egui::StrokeKind::Inside,
        );
        let mut bx = track.left() + 3.0;
        for ((mode, glyph, label), w) in modes.iter().zip(widths.iter()) {
            let r = Rect::from_min_size(pos2(bx, cy - 13.0), vec2(*w, 26.0));
            let id = ui.scope_id().with(("wc-mode", *glyph));
            let resp = ui.interact(r, id, Sense::click());
            let active = self.canvas.layout == *mode && self.focus.is_none();
            let hov = ctx.animate_bool_with_time(id.with("h"), resp.hovered() && !active, 0.12);
            let fill = if active {
                p.accent_soft
            } else if resp.is_pointer_button_down_on() {
                p.bg_active
            } else if hov > 0.0 {
                p.bg_hover
            } else {
                Color32::TRANSPARENT
            };
            if fill != Color32::TRANSPARENT {
                painter.rect_filled(r, 6.0, fill);
            }
            let fg = if active {
                p.accent_strong
            } else if resp.hovered() {
                p.text
            } else {
                p.muted
            };
            if labels {
                // ícone e rótulo com fontes diferentes: desenha separado
                let lw = ui.fonts_mut(|f| {
                    f.layout_no_wrap(label.to_string(), kit::medium(12.0), fg)
                        .size()
                        .x
                });
                let total = 14.0 + 6.0 + lw;
                let left = r.center().x - total / 2.0;
                painter.text(
                    pos2(left + 7.0, cy),
                    Align2::CENTER_CENTER,
                    *glyph,
                    kit::icon_font(13.0),
                    fg,
                );
                let lg =
                    ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), kit::medium(12.0), fg));
                painter.galley(pos2(left + 20.0, cy - lg.size().y / 2.0), lg, fg);
            } else {
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    *glyph,
                    kit::icon_font(13.5),
                    fg,
                );
            }
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.focus = None;
                self.set_layout(*mode);
            }
            bx += w;
        }
        rx = track.left() - 8.0;

        // omnibox: encolhe até o espaço que sobra entre o seletor e os botões,
        // sem nunca invadir o seletor de modos.
        let ob = Rect::from_min_max(
            pos2(ob_left, cy - 18.0),
            pos2((rx).max(ob_left + 40.0), cy + 18.0),
        );
        let compact_ob = ob.width() < 140.0;
        let ob_id = ui.make_persistent_id(("wc-omnibox", "field"));
        let focused = ui.memory(|m| m.has_focus(ob_id));
        painter.rect_filled(ob, 10.0, p.bg);
        if focused {
            painter.rect_stroke(
                ob,
                10.0,
                Stroke::new(1.5_f32, p.accent_strong),
                egui::StrokeKind::Inside,
            );
        } else {
            painter.rect_stroke(
                ob,
                10.0,
                Stroke::new(1.0_f32, p.border),
                egui::StrokeKind::Inside,
            );
        }
        painter.text(
            pos2(ob.left() + 15.0, cy),
            Align2::CENTER_CENTER,
            icons::SEARCH,
            kit::icon_font(14.5),
            if focused { p.accent_strong } else { p.muted },
        );
        let trimmed_now = self.omnibox.trim().to_string();
        let batch_now = parse_url_batch(&trimmed_now);
        let chip_label = if trimmed_now.is_empty() {
            String::new()
        } else if !batch_now.urls.is_empty() {
            format!("abrir {}", batch_now.urls.len())
        } else {
            "buscar".to_string()
        };
        let chip_w = if chip_label.is_empty() {
            34.0
        } else {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(chip_label.clone(), FontId::proportional(10.5), p.muted)
                    .size()
                    .x
            }) + 18.0
        };
        let text_right = if compact_ob {
            ob.right() - 8.0
        } else {
            ob.right() - chip_w - 14.0
        };
        let text_rect = Rect::from_min_max(
            pos2(ob.left() + 33.0, cy - 11.0),
            pos2(text_right.max(ob.left() + 40.0), cy + 11.0),
        );
        let mut resp: Option<egui::Response> = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
            ui.set_clip_rect(ob.intersect(ui.clip_rect()));
            let hint = if ob.width() > 520.0 {
                "cole endereços ou busque no canvas — separe por vírgula, espaço ou linha"
            } else {
                "endereços ou busca…"
            };
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.omnibox)
                    .id(ob_id)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .desired_width(f32::INFINITY)
                    .font(FontId::proportional(14.0))
                    .hint_text(egui::RichText::new(hint).color(p.faint)),
            );
            if self.focus_omnibox {
                r.request_focus();
            }
            resp = Some(r);
        });
        if self.focus_omnibox {
            self.focus_omnibox = false;
        }
        let r = resp.unwrap_or_else(|| ui.interact(ob, ob_id, Sense::click()));
        let after_text = self.omnibox.trim().to_string();
        let after_batch = parse_url_batch(&after_text);
        let after_chip = if after_text.is_empty() {
            String::new()
        } else if !after_batch.urls.is_empty() {
            format!("abrir {}", after_batch.urls.len())
        } else {
            "buscar".to_string()
        };
        if r.changed() {
            if !after_text.is_empty() && after_batch.urls.is_empty() {
                self.search_for = after_text.clone();
                self.search_hits = self.canvas.search(&after_text);
                self.search_at = 0;
            } else {
                self.search_for.clear();
                self.search_hits.clear();
            }
        }
        if r.has_focus() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if !self.omnibox.is_empty() {
                self.omnibox.clear();
                self.search_hits.clear();
                self.search_for.clear();
            } else {
                r.surrender_focus();
            }
        }
        let enter =
            (r.has_focus() || r.lost_focus()) && ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let mut submitted = enter;
        // chip / atalho à direita dentro do campo
        let draw_chip_w = if after_chip.is_empty() {
            34.0
        } else {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(after_chip.clone(), FontId::proportional(10.5), p.muted)
                    .size()
                    .x
            }) + 18.0
        };
        let chip_rect = Rect::from_min_size(
            pos2(ob.right() - draw_chip_w - 8.0, cy - 10.0),
            vec2(draw_chip_w, 20.0),
        );
        // sem espaço para a cápsula o campo continua legível e o Enter abre
        if !compact_ob {
            if after_chip.is_empty() {
                keycap(ui, &painter, ob.right() - 10.0, cy, "⌘L", p);
            } else {
                let cid = ui.scope_id().with("wc-ob-chip");
                let cr = ui.interact(chip_rect, cid, Sense::click());
                let active = !after_batch.urls.is_empty();
                painter.rect_filled(
                    chip_rect,
                    6.0,
                    if active { p.accent_soft } else { p.bg_hover },
                );
                let fg = if active { p.accent_strong } else { p.muted };
                let g =
                    ui.fonts_mut(|f| f.layout_no_wrap(after_chip.clone(), kit::medium(10.5), fg));
                painter.galley(
                    pos2(
                        chip_rect.center().x - g.size().x / 2.0,
                        cy - g.size().y / 2.0,
                    ),
                    g,
                    fg,
                );
                if cr.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if cr.clicked() {
                    submitted = true;
                }
            }
        }
        if submitted {
            self.submit_omnibox(ctx);
            ctx.memory_mut(|m| m.surrender_focus(ob_id));
        }
    }

    // ── barra de status ──────────────────────────────────────────────────

    fn status_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context, p: Palette, rect: Rect) {
        let painter = ui.painter_at(rect);
        let cy = rect.center().y;
        painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0_f32, p.border));
        let mut left = rect.left() + 2.0;
        let frames_n = self.canvas.frames.len();
        let live_n = self.live.len();
        painter.circle_filled(
            pos2(left + 3.0, cy),
            3.0,
            if live_n > 0 && native::Backend::available() {
                p.accent_strong
            } else {
                p.faint
            },
        );
        left += 12.0;
        let s = format!(
            "{} página{}",
            frames_n,
            if frames_n == 1 { "" } else { "s" }
        );
        let g = ui.fonts_mut(|f| f.layout_no_wrap(s, FontId::proportional(11.5), p.muted));
        let w = g.size().x;
        painter.galley(pos2(left, cy - g.size().y / 2.0), g, p.muted);
        left += w + 12.0;
        let live_text = if native::Backend::available() {
            format!("{live_n} viva{}", if live_n == 1 { "" } else { "s" })
        } else {
            "página viva só no macOS".to_string()
        };
        painter.text(
            pos2(left, cy),
            Align2::LEFT_CENTER,
            &live_text,
            FontId::proportional(11.5),
            p.faint,
        );

        // dica central contextual
        let hint = if self.focus.is_some() {
            "esc volta ao canvas"
        } else {
            match self.canvas.layout {
                LayoutMode::Canvas => {
                    if frames_n == 0 {
                        "cole endereços na barra acima"
                    } else {
                        "arraste o vazio para mover · espaço foca · duplo clique cria"
                    }
                }
                LayoutMode::Tiles => {
                    if self.canvas.frames.len() > 8 {
                        "as 8 mais usadas ficam vivas · foque para carregar as outras"
                    } else {
                        "páginas vivas lado a lado · arraste o topo para reordenar"
                    }
                }
                LayoutMode::Compare => {
                    if self.canvas.pinned().is_empty() {
                        "fixe até 4 páginas para escolher a mesa"
                    } else {
                        "mesa de comparação · fixe ou desafixe pelo topo"
                    }
                }
            }
        };
        let hint_w = rect.width() - 520.0;
        if hint_w > 180.0 {
            let g = ellipsis(ui, hint, FontId::proportional(11.0), p.faint, hint_w);
            painter.galley(
                pos2(rect.center().x - g.size().x / 2.0, cy - g.size().y / 2.0),
                g,
                p.faint,
            );
        }

        // direita: controles de zoom/organização no mapa
        let side = 28.0;
        let mut rx = rect.right();
        if self.focus.is_none() && self.canvas.layout == LayoutMode::Canvas {
            rx -= side;
            if icon_button(
                ui,
                Rect::from_min_size(pos2(rx, cy - side / 2.0), vec2(side, side)),
                icons::FRAME,
                "enquadrar tudo (⇧1)",
                false,
                p,
            )
            .clicked()
            {
                self.fit();
            }
            rx -= side;
            if icon_button(
                ui,
                Rect::from_min_size(pos2(rx, cy - side / 2.0), vec2(side, side)),
                icons::LAYOUT_GRID,
                "organizar em grade",
                false,
                p,
            )
            .clicked()
            {
                self.arrange_canvas_grid();
            }
            if !self.canvas.closed.is_empty() {
                rx -= side;
                if icon_button(
                    ui,
                    Rect::from_min_size(pos2(rx, cy - side / 2.0), vec2(side, side)),
                    icons::UNDO_2,
                    "reabrir página fechada (⌘⇧T)",
                    false,
                    p,
                )
                .clicked()
                {
                    self.reopen_closed();
                }
            }
            rx -= 8.0;
            painter.vline(rx, (cy - 8.0)..=(cy + 8.0), Stroke::new(1.0_f32, p.border));
            rx -= 8.0;
            rx -= side;
            if icon_button(
                ui,
                Rect::from_min_size(pos2(rx, cy - side / 2.0), vec2(side, side)),
                icons::PLUS,
                "aproximar (+)",
                false,
                p,
            )
            .clicked()
            {
                self.zoom_by(1.2);
            }
            rx -= 46.0;
            let zr = Rect::from_min_size(pos2(rx, cy - 12.0), vec2(46.0, 24.0));
            let zresp = ui.interact(zr, ui.scope_id().with("wc-zoom-label"), Sense::click());
            let ztxt = format!("{:.0}%", self.zoom * 100.0);
            let zcolor = if zresp.hovered() { p.text } else { p.muted };
            painter.text(
                zr.center(),
                Align2::CENTER_CENTER,
                &ztxt,
                FontId::proportional(11.5),
                zcolor,
            );
            if zresp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if zresp.clicked() {
                self.zoom_to_one();
            }
            rx -= side;
            if icon_button(
                ui,
                Rect::from_min_size(pos2(rx, cy - side / 2.0), vec2(side, side)),
                icons::MINUS,
                "afastar (−)",
                false,
                p,
            )
            .clicked()
            {
                self.zoom_by(1.0 / 1.2);
            }
        } else if self.focus.is_none() {
            let t = match self.canvas.layout {
                LayoutMode::Tiles => "grade",
                LayoutMode::Compare => "comparar",
                LayoutMode::Canvas => "",
            };
            if !t.is_empty() {
                painter.text(
                    pos2(rect.right() - 2.0, cy),
                    Align2::RIGHT_CENTER,
                    t,
                    FontId::proportional(11.0),
                    p.faint,
                );
            }
        }
    }

    // ── canvas espacial ──────────────────────────────────────────────────

    fn canvas_view(&mut self, ui: &mut Ui, ctx: &egui::Context, p: Palette, rect: Rect) {
        self.placements.clear();
        let resp = ui.interact(rect, ui.scope_id().with("wc-map"), Sense::click_and_drag());
        if !self.overlay_open() {
            self.canvas_input(ui, &resp, rect);
        }
        self.update_live_canvas();
        let painter = ui.painter_at(rect);
        painter.add(frame_shadow(p).as_shape(rect, 12.0));
        painter.rect_filled(rect, 12.0, p.bg);
        painter.rect_stroke(
            rect,
            12.0,
            Stroke::new(1.0_f32, p.border),
            egui::StrokeKind::Inside,
        );
        self.draw_grid(&painter, rect, p);
        self.draw_zones(&painter, rect, p);
        self.draw_trails(&painter, rect, p);
        self.draw_snap_guides(&painter, rect, p);
        if let Some(Drag::Connector(from)) = self.drag {
            if let (Some(r), Some(q)) =
                (self.frame_rect(from), ctx.input(|i| i.pointer.hover_pos()))
            {
                let start = self.connector_center(r);
                painter.line_segment([start, q], Stroke::new(1.5_f32, p.accent_strong));
                painter.circle_filled(q, 4.0, p.accent_strong);
            }
        }
        let ids: Vec<Id> = self.canvas.frames.iter().map(|f| f.id).collect();
        for id in ids {
            self.draw_map_frame(ui, &painter, id, rect, p);
        }
        if self.canvas.frames.is_empty() {
            self.empty_state(ui, &painter, rect, p);
        }
    }

    fn connector_center(&self, r: Rect) -> Pos2 {
        pos2(r.right() + 10.0, r.center().y)
    }
    fn resize_grip_center(&self, r: Rect) -> Pos2 {
        pos2(r.right() + 7.0, r.bottom() + 7.0)
    }

    fn draw_grid(&self, painter: &egui::Painter, rect: Rect, p: Palette) {
        let minor = 32.0 * self.zoom;
        let major = 160.0 * self.zoom;
        let o = self.origin();
        if minor >= 13.0 {
            let color = mix(p.bg, p.text, 0.09);
            let mut x = rect.left() + (o.x - rect.left()).rem_euclid(minor);
            while x < rect.right() {
                let mut y = rect.top() + (o.y - rect.top()).rem_euclid(minor);
                while y < rect.bottom() {
                    if rect.contains(pos2(x, y)) {
                        painter.circle_filled(pos2(x, y), 1.0, color);
                    }
                    y += minor;
                }
                x += minor;
            }
        }
        if major >= 14.0 {
            let color = mix(p.bg, p.muted, 0.35);
            let mut x = rect.left() + (o.x - rect.left()).rem_euclid(major);
            while x < rect.right() {
                let mut y = rect.top() + (o.y - rect.top()).rem_euclid(major);
                while y < rect.bottom() {
                    if rect.contains(pos2(x, y)) {
                        painter.circle_filled(pos2(x, y), 1.6, color);
                    }
                    y += major;
                }
                x += major;
            }
        }
    }

    fn draw_zones(&self, painter: &egui::Painter, rect: Rect, p: Palette) {
        for z in &self.canvas.zones {
            let r = Rect::from_min_size(
                self.to_screen(z.x, z.y),
                vec2(z.w as f32 * self.zoom, z.h as f32 * self.zoom),
            );
            if !r.intersects(rect) {
                continue;
            }
            let c = zone_color(&z.color, p);
            painter.rect(
                r,
                12.0,
                veil(c, 0.08),
                Stroke::new(1.0_f32, veil(c, 0.55)),
                egui::StrokeKind::Inside,
            );
            if r.width() > 60.0 && r.height() > 28.0 {
                let label = &z.name;
                let g = chrome::ellipsis_ctx(
                    painter.ctx(),
                    label,
                    kit::medium(11.5),
                    mix(c, p.text, 0.45),
                    (r.width() - 36.0).max(20.0),
                );
                let chip =
                    Rect::from_min_size(r.min + vec2(8.0, 7.0), vec2(g.size().x + 26.0, 22.0));
                painter.rect_filled(chip, 6.0, veil(p.bg, 0.82));
                painter.circle_filled(pos2(chip.left() + 10.0, chip.center().y), 3.5, c);
                painter.galley(
                    pos2(chip.left() + 18.0, chip.center().y - g.size().y / 2.0),
                    g,
                    mix(c, p.text, 0.45),
                );
            }
        }
    }

    fn trail_points(&self, a: Rect, b: Rect) -> (Pos2, Pos2, f32) {
        let ac = a.center();
        let bc = b.center();
        if bc.x >= ac.x {
            let start = pos2(a.right(), ac.y);
            let end = pos2(b.left(), bc.y);
            let bend = ((end.x - start.x).abs() * 0.45).clamp(40.0, 200.0);
            (start, end, bend)
        } else {
            let start = pos2(a.left(), ac.y);
            let end = pos2(b.right(), bc.y);
            let bend = -(((end.x - start.x).abs() * 0.45).clamp(40.0, 200.0));
            (start, end, bend)
        }
    }

    fn draw_trails(&self, painter: &egui::Painter, rect: Rect, p: Palette) {
        for t in &self.canvas.trails {
            let (Some(a), Some(b)) = (self.frame_rect(t.from), self.frame_rect(t.to)) else {
                continue;
            };
            if !a.intersects(rect) && !b.intersects(rect) {
                continue;
            }
            let (start, end, bend) = self.trail_points(a, b);
            let hot = self.selected == Some(t.from) || self.selected == Some(t.to);
            let pts = [
                start,
                pos2(start.x + bend, start.y),
                pos2(end.x - bend, end.y),
                end,
            ];
            if hot {
                let glow = Stroke::new(6.0_f32, veil(p.accent_strong, 0.16));
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    pts,
                    false,
                    Color32::TRANSPARENT,
                    glow,
                ));
            }
            let stroke = Stroke::new(
                if hot { 2.0_f32 } else { 1.25_f32 },
                if hot {
                    p.accent_strong
                } else {
                    mix(p.bg, p.muted, 0.7)
                },
            );
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                pts,
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            // ponta: pequeno nó e seta discreta
            painter.circle_filled(end, if hot { 4.5 } else { 3.5 }, stroke.color);
            painter.circle_filled(end, 1.8, p.bg);
        }
    }

    fn draw_snap_guides(&self, painter: &egui::Painter, rect: Rect, p: Palette) {
        let stroke = Stroke::new(1.0_f32, veil(p.accent_strong, 0.65));
        if let Some(wx) = self.snap_guides.0 {
            let x = self.to_screen(wx, 0.0).x;
            if x >= rect.left() && x <= rect.right() {
                painter.vline(x, rect.y_range(), stroke);
            }
        }
        if let Some(wy) = self.snap_guides.1 {
            let y = self.to_screen(0.0, wy).y;
            if y >= rect.top() && y <= rect.bottom() {
                painter.hline(rect.x_range(), y, stroke);
            }
        }
    }

    /// Encaixa a página em movimento nas bordas/centros das outras (limiar
    /// de 8 px de tela, convertido para unidades do mundo) e devolve as
    /// linhas-guia a desenhar.
    fn snapped_move(&self, id: Id, x: f64, y: f64) -> (f64, f64, Option<f64>, Option<f64>) {
        let Some(f) = self.canvas.frame(id) else {
            return (x, y, None, None);
        };
        let (w, h) = (f.w, f.h);
        let thr = 8.0 / self.zoom.max(0.1) as f64;
        let moving_x = [x, x + w / 2.0, x + w];
        let moving_y = [y, y + h / 2.0, y + h];
        let (mut best_dx, mut guide_x) = (thr, None);
        let (mut best_dy, mut guide_y) = (thr, None);
        for other in &self.canvas.frames {
            if other.id == id {
                continue;
            }
            for ox in [other.x, other.x + other.w / 2.0, other.x + other.w] {
                for mx in moving_x {
                    let d = (mx - ox).abs();
                    if d < best_dx {
                        best_dx = d;
                        guide_x = Some(ox);
                    }
                }
            }
            for oy in [other.y, other.y + other.h / 2.0, other.y + other.h] {
                for my in moving_y {
                    let d = (my - oy).abs();
                    if d < best_dy {
                        best_dy = d;
                        guide_y = Some(oy);
                    }
                }
            }
        }
        let nx = match guide_x {
            Some(gx) => {
                // desloca pelo par mais próximo (borda ou centro)
                let mut best = 0.0;
                let mut dist = f64::INFINITY;
                for mx in [x, x + w / 2.0, x + w] {
                    let d = (mx - gx).abs();
                    if d < dist {
                        dist = d;
                        best = gx - mx;
                    }
                }
                x + best
            }
            None => x,
        };
        let ny = match guide_y {
            Some(gy) => {
                let mut best = 0.0;
                let mut dist = f64::INFINITY;
                for my in [y, y + h / 2.0, y + h] {
                    let d = (my - gy).abs();
                    if d < dist {
                        dist = d;
                        best = gy - my;
                    }
                }
                y + best
            }
            None => y,
        };
        (nx, ny, guide_x, guide_y)
    }

    fn trail_at(&self, q: Pos2) -> Option<Trail> {
        for t in &self.canvas.trails {
            let (Some(a), Some(b)) = (self.frame_rect(t.from), self.frame_rect(t.to)) else {
                continue;
            };
            let (s, e, bend) = self.trail_points(a, b);
            let c1 = pos2(s.x + bend, s.y);
            let c2 = pos2(e.x - bend, e.y);
            // amostra a curva em alguns pontos: mais fiel que só o meio
            for i in 1..8 {
                let u = i as f32 / 8.0;
                let v = 1.0 - u;
                let pt = pos2(
                    s.x * (v * v * v)
                        + c1.x * (3.0 * v * v * u)
                        + c2.x * (3.0 * v * u * u)
                        + e.x * (u * u * u),
                    s.y * (v * v * v)
                        + c1.y * (3.0 * v * v * u)
                        + c2.y * (3.0 * v * u * u)
                        + e.y * (u * u * u),
                );
                if q.distance(pt) < 12.0 {
                    return Some(*t);
                }
            }
        }
        None
    }

    fn header_buttons(&self, r: Rect) -> Vec<(&'static str, Rect)> {
        let header_h = (HEADER as f32 * self.zoom).min(r.height());
        let side = header_h.min(28.0);
        let mut x = r.right() - 4.0;
        let mut out = Vec::new();
        for label in [
            "fechar",
            "duplicar",
            "fixar",
            "foco",
            "recarregar",
            "avançar",
            "voltar",
        ] {
            x -= side + 2.0;
            out.push((
                label,
                Rect::from_min_size(pos2(x, r.min.y + (header_h - side) / 2.0), vec2(side, side)),
            ));
            if side < 12.0 {
                break;
            }
        }
        out
    }

    fn header_glyph(label: &str) -> &'static str {
        match label {
            "voltar" => icons::ARROW_LEFT,
            "avançar" => icons::ARROW_RIGHT,
            "recarregar" => icons::ROTATE_CW,
            "foco" => icons::MAXIMIZE_2,
            "fixar" => icons::BOOKMARK,
            "duplicar" => icons::COPY_PLUS,
            _ => icons::X,
        }
    }

    fn header_action(&mut self, id: Id, label: &str) {
        match label {
            "voltar" => self.backend_command(id, native::CMD_BACK),
            "avançar" => self.backend_command(id, native::CMD_FORWARD),
            "recarregar" => self.reload_frame(id),
            "foco" => self.enter_focus(id),
            "fixar" => self.toggle_pin(id),
            "duplicar" => self.duplicate_frame(id),
            "fechar" => self.close_frame(id),
            _ => {}
        }
    }

    fn draw_map_frame(
        &mut self,
        ui: &mut Ui,
        painter: &egui::Painter,
        id: Id,
        clip: Rect,
        p: Palette,
    ) {
        let Some(f) = self.canvas.frame(id).cloned() else {
            return;
        };
        let Some(r) = self.frame_rect(id) else { return };
        if !r.intersects(self.visible_rect()) {
            return;
        }
        let selected = self.selected == Some(id);
        let hovered = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|q| r.contains(q));
        let lod = self.lod(r);
        let header_h = (HEADER as f32 * self.zoom).min(r.height());
        let header = Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + header_h));
        let body = Rect::from_min_max(pos2(r.min.x, header.max.y), r.max);
        let radius = (8.0 * self.zoom).clamp(4.0, 10.0);

        painter.add(frame_shadow(p).as_shape(r, radius));
        painter.rect_filled(r, radius, p.bg_secondary);
        let border_color = if selected {
            p.accent_strong
        } else if hovered {
            mix(p.border, p.muted, 0.45)
        } else {
            p.border
        };
        painter.rect_stroke(
            r,
            radius,
            Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, border_color),
            egui::StrokeKind::Inside,
        );
        if !lod {
            painter.rect_filled(
                header,
                chrome::top_radius(radius),
                if selected {
                    mix(p.bg_secondary, p.accent, if p.dark { 0.18 } else { 0.12 })
                } else {
                    p.bg_secondary
                },
            );
            painter.hline(
                header.x_range(),
                header.bottom(),
                Stroke::new(1.0_f32, p.border),
            );
        }
        if let Some((pid, at)) = self.pulse {
            if pid == id && at.elapsed() < Duration::from_millis(750) {
                let a = 1.0 - at.elapsed().as_secs_f32() / 0.75;
                painter.rect_stroke(
                    r.expand(4.0),
                    radius + 3.0,
                    Stroke::new(2.5_f32, veil(p.accent_strong, a)),
                    egui::StrokeKind::Outside,
                );
                ui.ctx().request_repaint();
            }
        }
        let show_hdr = header_h > 16.0;
        if show_hdr {
            let dot_c = state_color(f.state, p);
            let dot = pos2(header.left() + 13.0 * self.zoom.max(0.6), header.center().y);
            if !lod {
                painter.circle_filled(dot, 3.2, dot_c);
            }
            let buttons = self.header_buttons(r);
            let right_reserved = if !lod && (selected || hovered) {
                buttons
                    .last()
                    .map(|(_, br)| r.right() - br.left() + 4.0)
                    .unwrap_or(0.0)
            } else {
                8.0
            };
            if !lod && header_h >= 20.0 {
                let left = dot.x + 10.0;
                let max_w = (r.right() - right_reserved - left - 6.0).max(20.0);
                let title = frame_title(&f);
                text_left(
                    ui,
                    painter,
                    left,
                    header.center().y,
                    max_w,
                    &title,
                    kit::medium((12.5 * self.zoom).clamp(9.5, 13.0)),
                    p.text,
                );
                if selected || hovered {
                    for (label, br) in &buttons {
                        let active = *label == "fixar" && f.pinned;
                        let glyph = Self::header_glyph(label);
                        let color = if active {
                            p.accent_strong
                        } else if hovered
                            && br
                                .contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO))
                        {
                            p.text
                        } else {
                            p.muted
                        };
                        painter.text(
                            br.center(),
                            Align2::CENTER_CENTER,
                            glyph,
                            kit::icon_font((br.width() * 0.55).clamp(10.0, 14.0)),
                            color,
                        );
                    }
                }
            }
        }
        // corpo: miniatura / placeholder; a view viva cobre por cima
        let live_here = self.live.contains(&id) && native::Backend::available();
        let thumb_shown = if lod {
            false
        } else {
            self.thumbs.contains_key(&id)
        };
        if let Some(tex) = if thumb_shown {
            self.thumbs.get(&id)
        } else {
            None
        } {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(tex.id(), body, uv, Color32::WHITE);
        } else if !live_here {
            painter.rect_filled(body, 0.0, p.bg);
            if body.height() > 54.0 && body.width() > 110.0 {
                let host = host_of(&f.url);
                let font = FontId::proportional(if lod { 12.0 } else { 15.0 });
                painter.text(
                    body.center() + vec2(0.0, -9.0),
                    Align2::CENTER_CENTER,
                    host,
                    font,
                    p.muted,
                );
                if !lod {
                    let sub = match f.state {
                        FrameState::Error => "não carregou — recarregue ou abra fora",
                        FrameState::Loading => "carregando…",
                        _ if !native::Backend::available() => {
                            "página viva só no macOS — abra no navegador"
                        }
                        _ => "aproxime para a página ficar viva",
                    };
                    painter.text(
                        body.center() + vec2(0.0, 12.0),
                        Align2::CENTER_CENTER,
                        sub,
                        FontId::proportional(11.5),
                        p.faint,
                    );
                }
            }
        } else {
            painter.rect_filled(body, 0.0, p.bg);
        }
        if live_here && !self.lod(r) {
            self.placements.push((
                id,
                native::Placement {
                    rect: body,
                    clip,
                    visible: true,
                    interactive: false,
                },
            ));
        }
        if selected {
            // alça de redimensionar e nó de trilha ficam FORA do corpo (a
            // view nativa cobre o corpo; estes pontos continuam clicáveis)
            let grip = self.resize_grip_center(r);
            painter.circle_filled(grip, 7.5, p.bg);
            painter.circle_stroke(grip, 7.5, Stroke::new(1.0_f32, p.border_strong));
            painter.text(
                grip,
                Align2::CENTER_CENTER,
                icons::CORNER_DOWN_RIGHT,
                kit::icon_font(9.5),
                p.accent_strong,
            );
            let node = self.connector_center(r);
            painter.line_segment(
                [pos2(r.right(), r.center().y), node],
                Stroke::new(1.5_f32, p.accent_strong),
            );
            painter.circle_filled(node, 6.0, p.bg);
            painter.circle_filled(node, 4.0, p.accent_strong);
        }
    }

    fn empty_state(&self, ui: &Ui, painter: &egui::Painter, rect: Rect, p: Palette) {
        let c = rect.center();

        // Mede tudo antes de posicionar: o bloco inteiro fica centralizado
        // verticalmente e nada encosta no diagrama, na descrição ou nas dicas.
        let title_text = "um lugar para pensar o que você encontrou";
        let title_g = ellipsis(
            ui,
            title_text,
            kit::medium(17.0),
            p.text,
            (rect.width() - 24.0).max(120.0),
        );

        let sub = "cole um ou vários endereços na barra acima — separe por vírgula, espaço ou linha — e abra todos lado a lado.";
        let sub_max_w = (rect.width() - 56.0).clamp(140.0, 640.0);
        let mut job = egui::text::LayoutJob::single_section(
            sub.to_string(),
            egui::TextFormat {
                font_id: FontId::proportional(12.5),
                color: p.muted,
                ..Default::default()
            },
        );
        job.wrap = egui::text::TextWrapping {
            max_width: sub_max_w,
            max_rows: 2,
            break_anywhere: false,
            overflow_character: Some('…'),
        };
        let sub_g = ui.fonts_mut(|f| f.layout_job(job));
        let title_h = title_g.size().y;
        let sub_h = sub_g.size().y;

        // três pistas discretas: cada uma é [cápsula + 6 + rótulo]; a linha
        // quebra em blocos centralizados quando não cabe inteira.
        let hints = [
            ("⌘L", "endereços"),
            ("espaço", "foca a página"),
            ("⌘1 2 3", "mapa · grade · comparar"),
        ];
        let hint_font = FontId::proportional(11.0);
        let mut widths = Vec::new();
        for (key, label) in hints {
            let kw = keycap_width(ui, key);
            let lw = ui.fonts_mut(|f| {
                f.layout_no_wrap(label.to_string(), hint_font.clone(), p.muted)
                    .size()
                    .x
            });
            widths.push((kw, lw));
        }
        let item_w: Vec<f32> = widths.iter().map(|(kw, lw)| kw + 6.0 + *lw).collect();
        let hint_gap = 22.0;
        let hint_max_w = (rect.width() - 48.0).max(120.0);
        let widest_item = item_w.iter().copied().fold(0.0_f32, f32::max);
        let rows = if hint_max_w >= widest_item {
            flow_rows(&item_w, hint_gap, hint_max_w)
        } else {
            Vec::new()
        };
        let row_h = 18.0;
        let row_gap = 8.0;
        let hints_h = if rows.is_empty() {
            0.0
        } else {
            rows.len() as f32 * row_h + (rows.len() - 1) as f32 * row_gap
        };

        let diagram_h = 94.0;
        let diagram_gap = 14.0;
        let title_gap = 6.0;
        let hints_gap = if rows.is_empty() { 0.0 } else { 12.0 };
        let text_h = title_h + title_gap + sub_h + hints_gap + hints_h;
        let with_diagram_h = diagram_h + diagram_gap + text_h;
        let show_diagram = rect.height() >= with_diagram_h + 28.0;
        let total_h = if show_diagram {
            with_diagram_h
        } else {
            text_h
        };
        let top = (c.y - total_h / 2.0)
            .min(rect.bottom() - 12.0 - total_h)
            .max(rect.top() + 12.0);
        let mut y = top;

        if show_diagram {
            // pequeno diagrama: três cartões ligados por curvas (ancorado 36 px
            // abaixo do topo do bloco; a figura ocupa 94 px de altura)
            let y0 = y + 36.0;
            let card = |dx: f32, dy: f32, w: f32, h: f32| {
                Rect::from_center_size(pos2(c.x + dx, y0 + dy), vec2(w, h))
            };
            let a = card(-70.0, 10.0, 58.0, 40.0);
            let b = card(64.0, -16.0, 58.0, 40.0);
            let d = card(46.0, 38.0, 58.0, 40.0);
            let link_color = mix(p.bg, p.accent_strong, 0.55);
            for (from, to, bend) in [(a, b, 26.0_f32), (a, d, 20.0_f32)] {
                let s = pos2(from.right(), from.center().y);
                let e = pos2(to.left(), to.center().y);
                let pts = [s, pos2(s.x + bend, s.y), pos2(e.x - bend, e.y), e];
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    pts,
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(1.4_f32, link_color),
                ));
                painter.circle_filled(e, 3.2, p.accent_strong);
            }
            for r in [a, b, d] {
                painter.rect_filled(r, 7.0, p.bg_secondary);
                painter.rect_stroke(
                    r,
                    7.0,
                    Stroke::new(1.0_f32, p.border_strong),
                    egui::StrokeKind::Inside,
                );
                painter.circle_filled(pos2(r.left() + 11.0, r.top() + 11.0), 3.0, p.accent_soft);
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(r.left() + 8.0, r.bottom() - 13.0),
                        vec2(r.width() - 16.0, 5.0),
                    ),
                    2.5,
                    p.border,
                );
            }
            y += diagram_h + diagram_gap;
        }

        painter.galley(
            pos2(c.x - title_g.size().x / 2.0, y),
            title_g,
            p.text,
        );
        y += title_h + title_gap;
        painter.galley(
            pos2(c.x - sub_g.size().x / 2.0, y),
            sub_g,
            p.muted,
        );
        y += sub_h + hints_gap;

        for (ri, row) in rows.iter().enumerate() {
            let row_w: f32 = row.iter().map(|&i| item_w[i]).sum::<f32>()
                + hint_gap * (row.len().saturating_sub(1) as f32);
            let mut hx = c.x - row_w / 2.0;
            let ry = y + row_h / 2.0 + ri as f32 * (row_h + row_gap);
            for &i in row {
                let (kw, lw) = widths[i];
                let (key, label) = hints[i];
                keycap(ui, painter, hx + kw, ry, key, p);
                let g = ui.fonts_mut(|f| {
                    f.layout_no_wrap(label.to_string(), hint_font.clone(), p.muted)
                });
                painter.galley(pos2(hx + kw + 6.0, ry - g.size().y / 2.0), g, p.muted);
                hx += kw + 6.0 + lw + hint_gap;
            }
        }
    }

    fn canvas_input(&mut self, ui: &mut Ui, resp: &egui::Response, rect: Rect) {
        let hover = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|q| rect.contains(*q));
        let typing = ui.ctx().egui_wants_keyboard_input();
        if resp.hovered() && !typing {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            let factor = if pinch != 1.0 {
                pinch
            } else {
                (1.0 + scroll.y * 0.0025).clamp(0.5, 2.0)
            };
            if factor != 1.0 {
                if let Some(q) = hover {
                    let before = self.to_world(q);
                    self.zoom = (self.zoom * factor).clamp(0.05, 3.0);
                    self.pan = q - rect.min - vec2(before.0 as f32, before.1 as f32) * self.zoom;
                    self.last_zoom_change = Some(Instant::now());
                    self.changed();
                }
            }
            if scroll.x != 0.0 && pinch == 1.0 {
                self.pan.x += scroll.x;
                self.changed();
            }
        }
        if resp.double_clicked() && !typing {
            if let Some(q) = hover {
                if let Some(id) = self.frame_at(q) {
                    let r = self.frame_rect(id).unwrap_or(rect);
                    if q.y < r.min.y + HEADER as f32 * self.zoom {
                        let url = self
                            .canvas
                            .frame(id)
                            .map(|f| f.url.clone())
                            .unwrap_or_default();
                        self.prompt = Some((Prompt::Address(id), url));
                        self.prompt_focus = true;
                    } else {
                        self.enter_focus(id);
                    }
                } else if let Some(t) = self.trail_at(q) {
                    self.canvas.disconnect(t.from, t.to);
                    self.changed();
                } else {
                    let at = self.to_world(q);
                    self.prompt = Some((Prompt::NewFrame(at), String::new()));
                    self.prompt_focus = true;
                }
                return;
            }
        }
        if resp.drag_started() {
            if let Some(q) = hover {
                let space_down = ui.input(|i| i.key_down(egui::Key::Space));
                self.drag = Some(self.drag_target(q, space_down, ui));
                self.snap_guides = (None, None);
            }
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            match self.drag {
                Some(Drag::Pan) => {
                    self.pan += d;
                    self.changed();
                }
                Some(Drag::Move(id)) => {
                    let (dx, dy) = (d.x as f64 / self.zoom as f64, d.y as f64 / self.zoom as f64);
                    if let Some(f) = self.canvas.frame(id) {
                        let (x, y) = (f.x + dx, f.y + dy);
                        let (sx, sy, gx, gy) = self.snapped_move(id, x, y);
                        self.canvas.move_frame(id, sx, sy);
                        self.snap_guides = (gx, gy);
                    }
                    self.changed();
                }
                Some(Drag::Resize(id)) => {
                    if let Some(f) = self.canvas.frame(id) {
                        let (w, h) = (
                            f.w + d.x as f64 / self.zoom as f64,
                            f.h + d.y as f64 / self.zoom as f64,
                        );
                        self.canvas.resize_frame(id, w, h);
                    }
                    self.last_zoom_change = Some(Instant::now());
                    self.changed();
                }
                Some(Drag::Zone(id)) => {
                    self.canvas.move_zone(
                        id,
                        d.x as f64 / self.zoom as f64,
                        d.y as f64 / self.zoom as f64,
                    );
                    self.changed();
                }
                Some(Drag::Connector(_)) | Some(Drag::TileOrder(_)) | None => {}
            }
        }
        if resp.drag_stopped() {
            if let Some(Drag::Connector(from)) = self.drag {
                if let Some(to) = hover.and_then(|q| self.frame_at(q)) {
                    if self.canvas.connect(from, to) {
                        self.changed();
                    }
                }
            }
            self.drag = None;
            self.snap_guides = (None, None);
        }
        if resp.clicked() && !typing {
            if let Some(q) = hover {
                let mut acted = false;
                if let Some(id) = self.frame_at(q) {
                    if let Some(r) = self.frame_rect(id) {
                        let buttons_visible = !self.lod(r) && (HEADER as f32 * self.zoom) >= 20.0;
                        if buttons_visible {
                            for (label, br) in self.header_buttons(r) {
                                if br.contains(q) && (self.selected == Some(id) || r.contains(q)) {
                                    self.selected = Some(id);
                                    self.header_action(id, label);
                                    acted = true;
                                    break;
                                }
                            }
                        }
                    }
                }
                if !acted {
                    self.selected = self.frame_at(q);
                    if let Some(id) = self.selected {
                        self.canvas.touch(id);
                    }
                }
            }
        }
    }

    fn drag_target(&mut self, q: Pos2, space_down: bool, ui: &Ui) -> Drag {
        let middle = ui.input(|i| i.pointer.middle_down());
        if middle || (space_down && self.frame_at(q).is_none()) {
            return Drag::Pan;
        }
        // alça e nó do quadro selecionado, fora do corpo
        if let Some(id) = self.selected {
            if let Some(r) = self.frame_rect(id) {
                if q.distance(self.resize_grip_center(r)) < 13.0 {
                    return Drag::Resize(id);
                }
                if q.distance(self.connector_center(r)) < 13.0 {
                    self.canvas.touch(id);
                    return Drag::Connector(id);
                }
            }
        }
        if let Some(id) = self.frame_at(q) {
            self.selected = Some(id);
            self.canvas.touch(id);
            return Drag::Move(id);
        }
        // rótulo da zona arrasta a zona (e carrega os contidos)
        for z in self.canvas.zones.clone() {
            let r =
                Rect::from_min_size(self.to_screen(z.x, z.y), vec2(z.w as f32 * self.zoom, 28.0));
            if r.contains(q) {
                return Drag::Zone(z.id);
            }
        }
        Drag::Pan
    }

    // ── grade ────────────────────────────────────────────────────────────

    fn tiles_view(&mut self, ui: &mut Ui, ctx: &egui::Context, p: Palette, rect: Rect) {
        self.placements.clear();
        let painter = ui.painter_at(rect);
        let resp = ui.interact(
            rect,
            ui.scope_id().with("wc-tiles"),
            Sense::click_and_drag(),
        );
        let hover = ctx
            .input(|i| i.pointer.hover_pos())
            .filter(|q| rect.contains(*q));
        let typing = ctx.egui_wants_keyboard_input();
        let cells_before = tile_cells(rect, &self.canvas.frames);
        if !self.overlay_open() {
            if resp.drag_started() {
                if let Some(q) = hover {
                    if let Some((id, outer)) = cells_before.iter().find(|(_, r)| r.contains(q)) {
                        if q.y < outer.top() + FRAME_HEADER
                            && self.tile_header_button_at(*outer, q).is_none()
                        {
                            self.drag = Some(Drag::TileOrder(*id));
                            self.tile_drag = Some(*id);
                        }
                    }
                }
            }
            if resp.drag_stopped() {
                if let Some(id) = self.tile_drag.take() {
                    if let Some(q) = hover {
                        if let Some(target) = cells_before.iter().position(|(_, r)| r.contains(q)) {
                            if self.canvas.reorder_frame(id, target) {
                                self.changed();
                            }
                        }
                    }
                }
                if matches!(self.drag, Some(Drag::TileOrder(_))) {
                    self.drag = None;
                }
            }
            if resp.clicked() && !typing {
                if let Some(q) = hover {
                    if let Some((id, outer)) =
                        cells_before.iter().find(|(_, r)| r.contains(q)).copied()
                    {
                        let mut acted = false;
                        if q.y < outer.top() + FRAME_HEADER {
                            if let Some(label) = self.tile_header_button_at(outer, q) {
                                self.selected = Some(id);
                                match label {
                                    "foco" => self.enter_focus(id),
                                    "fixar" => self.toggle_pin(id),
                                    "fechar" => self.close_frame(id),
                                    _ => {}
                                }
                                acted = true;
                            }
                        }
                        if !acted {
                            self.selected = Some(id);
                            self.canvas.touch(id);
                        }
                    } else {
                        self.selected = None;
                    }
                }
            }
            if resp.double_clicked() && !typing {
                if let Some(q) = hover {
                    if let Some((id, outer)) =
                        cells_before.iter().find(|(_, r)| r.contains(q)).copied()
                    {
                        if q.y < outer.top() + FRAME_HEADER {
                            if let Some(label) = self.tile_header_button_at(outer, q) {
                                if label == "fixar" {
                                    self.toggle_pin(id);
                                } else if label == "fechar" {
                                    self.close_frame(id);
                                } else {
                                    self.enter_focus(id);
                                }
                            } else {
                                self.enter_focus(id);
                            }
                        }
                    }
                }
            }
        }
        let cells = tile_cells(rect, &self.canvas.frames);
        let visible: Vec<(Id, Rect)> = cells
            .iter()
            .filter_map(|(id, outer)| {
                let b = tile_body(*outer);
                (b.width() >= 150.0 && b.height() >= 96.0).then_some((*id, b))
            })
            .collect();
        self.update_live_rects(&visible, None);

        if self.canvas.frames.is_empty() {
            painter.rect_filled(rect, 12.0, p.bg);
            painter.rect_stroke(
                rect,
                12.0,
                Stroke::new(1.0_f32, p.border),
                egui::StrokeKind::Inside,
            );
            self.empty_state(ui, &painter, rect, p);
            return;
        }
        let drop_target = if self.tile_drag.is_some() {
            hover.and_then(|q| cells.iter().position(|(_, r)| r.contains(q)))
        } else {
            None
        };
        for (id, outer) in &cells {
            let Some(f) = self.canvas.frame(*id).cloned() else {
                continue;
            };
            if !outer.intersects(rect) {
                continue;
            }
            let selected = self.selected == Some(*id);
            let hovered = hover.is_some_and(|q| outer.contains(q));
            let body = tile_body(*outer);
            painter.add(frame_shadow(p).as_shape(*outer, 12.0));
            painter.rect_filled(*outer, 12.0, p.bg_secondary);
            let border = if selected {
                p.accent_strong
            } else if hovered {
                mix(p.border, p.muted, 0.45)
            } else {
                p.border
            };
            painter.rect_stroke(
                *outer,
                12.0,
                Stroke::new(if selected { 1.8_f32 } else { 1.0_f32 }, border),
                egui::StrokeKind::Inside,
            );
            let header = Rect::from_min_size(outer.min, vec2(outer.width(), FRAME_HEADER));
            painter.rect_filled(
                header,
                chrome::top_radius(12.0),
                if selected {
                    mix(p.bg_secondary, p.accent, if p.dark { 0.18 } else { 0.10 })
                } else {
                    p.bg_secondary
                },
            );
            painter.hline(
                header.x_range(),
                header.bottom(),
                Stroke::new(1.0_f32, p.border),
            );
            // cabeçalho: estado, título, host e botões
            let dot = pos2(header.left() + 14.0, header.center().y);
            painter.circle_filled(dot, 3.2, state_color(f.state, p));
            let show_buttons = selected || hovered;
            let buttons = self.tile_header_buttons(*outer);
            let right_reserved = if show_buttons {
                buttons
                    .iter()
                    .map(|(_, r)| outer.right() - r.left())
                    .fold(0.0_f32, f32::max)
                    + 4.0
            } else if f.pinned {
                22.0
            } else {
                8.0
            };
            let left = dot.x + 10.0;
            let max_w = (outer.right() - right_reserved - left - 6.0).max(20.0);
            let title = frame_title(&f);
            text_left(
                ui,
                &painter,
                left,
                header.center().y - 5.0,
                max_w,
                &title,
                kit::medium(12.5),
                p.text,
            );
            text_left(
                ui,
                &painter,
                left,
                header.center().y + 8.0,
                max_w,
                &host_of(&f.url),
                FontId::proportional(10.5),
                p.faint,
            );
            if f.pinned && !show_buttons {
                painter.text(
                    pos2(outer.right() - 14.0, header.center().y),
                    Align2::CENTER_CENTER,
                    icons::BOOKMARK,
                    kit::icon_font(12.0),
                    p.accent_strong,
                );
            }
            if show_buttons {
                for (label, br) in &buttons {
                    let active = *label == "fixar" && f.pinned;
                    let color = if active {
                        p.accent_strong
                    } else if br.contains(hover.unwrap_or(Pos2::ZERO)) {
                        p.text
                    } else {
                        p.muted
                    };
                    painter.text(
                        br.center(),
                        Align2::CENTER_CENTER,
                        Self::header_glyph(label),
                        kit::icon_font(12.5),
                        color,
                    );
                }
            }
            // corpo
            let live_here = self.live.contains(id)
                && native::Backend::available()
                && body.width() >= 150.0
                && body.height() >= 96.0;
            if let Some(tex) = self.thumbs.get(id).filter(|_| !live_here) {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(tex.id(), body, uv, Color32::WHITE);
            } else if !live_here {
                painter.rect_filled(body, 0.0, p.bg);
                if body.width() > 100.0 && body.height() > 50.0 {
                    painter.text(
                        body.center() + vec2(0.0, -8.0),
                        Align2::CENTER_CENTER,
                        host_of(&f.url),
                        FontId::proportional(13.0),
                        p.muted,
                    );
                    let sub = if !native::Backend::available() {
                        "abra no navegador pelo painel"
                    } else if self.canvas.frames.len() > 8 {
                        "em pausa — foque para carregar"
                    } else {
                        "carregando…"
                    };
                    painter.text(
                        body.center() + vec2(0.0, 10.0),
                        Align2::CENTER_CENTER,
                        sub,
                        FontId::proportional(11.0),
                        p.faint,
                    );
                }
            } else {
                painter.rect_filled(body, 0.0, p.bg);
            }
            if live_here {
                self.placements.push((
                    *id,
                    native::Placement {
                        rect: body,
                        clip: rect,
                        visible: true,
                        interactive: true,
                    },
                ));
            }
            if self.tile_drag == Some(*id) {
                let inner = outer.shrink(3.0);
                painter.rect_stroke(
                    inner,
                    10.0,
                    Stroke::new(2.0_f32, p.accent_strong),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if let Some(target) = drop_target {
            if let Some((_, outer)) = cells.get(target) {
                painter.rect_stroke(
                    outer.expand(2.0),
                    13.0,
                    Stroke::new(2.0_f32, p.accent_strong),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if let (Some(id), Some(q)) = (self.tile_drag, hover) {
            if let Some(f) = self.canvas.frame(id) {
                let label = frame_title(f);
                let g = ellipsis(ui, &label, kit::medium(12.0), p.text, 200.0);
                let chip = Rect::from_min_size(
                    pos2(q.x + 14.0, q.y + 14.0),
                    vec2(g.size().x + 20.0, 26.0),
                );
                painter.add(chrome::card_shadow(p).as_shape(chip, 8.0));
                painter.rect_filled(chip, 8.0, p.bg_secondary);
                painter.rect_stroke(
                    chip,
                    8.0,
                    Stroke::new(1.0_f32, p.accent_strong),
                    egui::StrokeKind::Inside,
                );
                painter.galley(
                    pos2(chip.left() + 10.0, chip.center().y - g.size().y / 2.0),
                    g,
                    p.text,
                );
            }
        }
    }

    fn tile_header_buttons(&self, outer: Rect) -> Vec<(&'static str, Rect)> {
        let side = 26.0;
        let mut x = outer.right() - 6.0;
        let cy = outer.top() + FRAME_HEADER / 2.0;
        let mut out = Vec::new();
        for label in ["fechar", "foco", "fixar"] {
            x -= side;
            out.push((
                label,
                Rect::from_min_size(pos2(x, cy - side / 2.0), vec2(side, side)),
            ));
        }
        out
    }

    fn tile_header_button_at(&self, outer: Rect, q: Pos2) -> Option<&'static str> {
        if q.y >= outer.top() + FRAME_HEADER {
            return None;
        }
        self.tile_header_buttons(outer)
            .into_iter()
            .find(|(_, r)| r.contains(q))
            .map(|(l, _)| l)
    }

    // ── mesa de comparação ───────────────────────────────────────────────

    fn compare_view(&mut self, ui: &mut Ui, ctx: &egui::Context, p: Palette, rect: Rect) {
        self.placements.clear();
        let painter = ui.painter_at(rect);
        let bg = ui.interact(rect, ui.scope_id().with("wc-compare"), Sense::click());
        if !self.overlay_open() && bg.clicked() {
            self.selected = None;
        }
        if self.compare_ids().is_empty() {
            painter.rect_filled(rect, 12.0, p.bg);
            painter.rect_stroke(
                rect,
                12.0,
                Stroke::new(1.0_f32, p.border),
                egui::StrokeKind::Inside,
            );
            self.empty_state(ui, &painter, rect, p);
            return;
        }
        let cells = self.compare_cells(rect);
        // corpo e faixa de nota por coluna
        let note_h = if cells.iter().all(|(_, r)| r.height() >= 320.0) {
            76.0
        } else {
            0.0
        };
        let body_rects: Vec<(Id, Rect)> = cells
            .iter()
            .filter_map(|(id, outer)| {
                let top = outer.top() + FRAME_HEADER;
                let bottom = outer.bottom() - 1.0 - if note_h > 0.0 { note_h } else { 0.0 };
                let b = Rect::from_min_max(
                    pos2(outer.left() + 1.0, top),
                    pos2(outer.right() - 1.0, bottom),
                );
                (b.width() >= 120.0 && b.height() >= 80.0).then_some((*id, b))
            })
            .collect();
        self.update_live_rects(&body_rects, None);
        let hover = ctx.input(|i| i.pointer.hover_pos());
        for (id, outer) in &cells {
            let Some(f) = self.canvas.frame(*id).cloned() else {
                continue;
            };
            let selected = self.selected == Some(*id);
            let hovered = hover.is_some_and(|q| outer.contains(q));
            let header = Rect::from_min_size(outer.min, vec2(outer.width(), FRAME_HEADER));
            let body = Rect::from_min_max(
                pos2(outer.left() + 1.0, outer.top() + FRAME_HEADER),
                pos2(outer.right() - 1.0, outer.bottom() - 1.0 - note_h),
            );
            painter.add(frame_shadow(p).as_shape(*outer, 12.0));
            painter.rect_filled(*outer, 12.0, p.bg_secondary);
            let border = if selected {
                p.accent_strong
            } else if hovered {
                mix(p.border, p.muted, 0.45)
            } else {
                p.border
            };
            painter.rect_stroke(
                *outer,
                12.0,
                Stroke::new(if selected { 1.8_f32 } else { 1.0_f32 }, border),
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(
                header,
                chrome::top_radius(12.0),
                if selected {
                    mix(p.bg_secondary, p.accent, if p.dark { 0.18 } else { 0.10 })
                } else {
                    p.bg_secondary
                },
            );
            painter.hline(
                header.x_range(),
                header.bottom(),
                Stroke::new(1.0_f32, p.border),
            );
            let head_id = ui.scope_id().with(("wc-compare-head", *id));
            let hresp = ui.interact(header, head_id, Sense::click());
            if hresp.clicked() {
                self.selected = Some(*id);
                self.canvas.touch(*id);
            }
            if hresp.double_clicked() {
                self.enter_focus(*id);
            }
            let dot = pos2(header.left() + 14.0, header.center().y);
            painter.circle_filled(dot, 3.2, state_color(f.state, p));
            let buttons = self.tile_header_buttons(*outer);
            let right_reserved = buttons
                .iter()
                .map(|(_, r)| outer.right() - r.left())
                .fold(0.0_f32, f32::max)
                + 4.0;
            let left = dot.x + 10.0;
            let max_w = (outer.right() - right_reserved - left - 6.0).max(20.0);
            let title = frame_title(&f);
            text_left(
                ui,
                &painter,
                left,
                header.center().y - 5.0,
                max_w,
                &title,
                kit::medium(12.5),
                p.text,
            );
            text_left(
                ui,
                &painter,
                left,
                header.center().y + 8.0,
                max_w,
                &host_of(&f.url),
                FontId::proportional(10.5),
                p.faint,
            );
            for (label, br) in &buttons {
                let active = *label == "fixar" && f.pinned;
                let clicked = icon_button(
                    ui,
                    *br,
                    Self::header_glyph(label),
                    match *label {
                        "fixar" => {
                            if f.pinned {
                                "desafixar"
                            } else {
                                "fixar na comparação"
                            }
                        }
                        "foco" => "focar",
                        _ => "fechar",
                    },
                    active,
                    p,
                )
                .clicked();
                if clicked {
                    match *label {
                        "fixar" => self.toggle_pin(*id),
                        "foco" => self.enter_focus(*id),
                        "fechar" => self.close_frame(*id),
                        _ => {}
                    }
                }
            }
            // corpo vivo
            let live_here = self.live.contains(id)
                && native::Backend::available()
                && body.width() >= 120.0
                && body.height() >= 80.0;
            if let Some(tex) = self.thumbs.get(id).filter(|_| !live_here) {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(tex.id(), body, uv, Color32::WHITE);
            } else if !live_here {
                painter.rect_filled(body, 0.0, p.bg);
                if body.height() > 50.0 {
                    painter.text(
                        body.center(),
                        Align2::CENTER_CENTER,
                        format!(
                            "{}\n{}",
                            host_of(&f.url),
                            if native::Backend::available() {
                                "carregando…"
                            } else {
                                "página viva só no macOS"
                            }
                        ),
                        FontId::proportional(12.0),
                        p.muted,
                    );
                }
            } else {
                painter.rect_filled(body, 0.0, p.bg);
            }
            if live_here {
                self.placements.push((
                    *id,
                    native::Placement {
                        rect: body,
                        clip: rect,
                        visible: true,
                        interactive: true,
                    },
                ));
            }
            if note_h > 0.0 {
                let note_rect = Rect::from_min_max(
                    pos2(outer.left() + 1.0, outer.bottom() - 1.0 - note_h),
                    pos2(outer.right() - 1.0, outer.bottom() - 1.0),
                );
                painter.hline(
                    note_rect.x_range(),
                    note_rect.top(),
                    Stroke::new(1.0_f32, p.border),
                );
                let inner = note_rect.shrink2(vec2(8.0, 6.0));
                let mut buf = f.note.clone();
                let r = text_area(
                    ui,
                    inner,
                    &mut buf,
                    "anotar a comparação…",
                    p,
                    &format!("compare-note-{}", id),
                    12.0,
                    false,
                );
                if r.changed() {
                    if let Some(fr) = self.canvas.frame_mut(*id) {
                        fr.note = buf;
                    }
                    self.changed();
                }
            }
        }
    }

    // ── foco ─────────────────────────────────────────────────────────────

    fn focus_view(&mut self, ui: &mut Ui, ctx: &egui::Context, p: Palette, rect: Rect, id: Id) {
        self.placements.clear();
        let Some(f) = self.canvas.frame(id).cloned() else {
            self.focus = None;
            return;
        };
        let painter = ui.painter_at(rect);
        let strip_h = 46.0;
        let strip = Rect::from_min_size(rect.min, vec2(rect.width(), strip_h));
        let body = Rect::from_min_max(
            pos2(rect.left() + 1.0, strip.bottom()),
            pos2(rect.right() - 1.0, rect.bottom() - 1.0),
        );
        self.update_live_rects(&[(id, body)], Some(id));
        painter.add(frame_shadow(p).as_shape(rect, 12.0));
        painter.rect_filled(rect, 12.0, p.bg);
        painter.rect_stroke(
            rect,
            12.0,
            Stroke::new(1.0_f32, p.border),
            egui::StrokeKind::Inside,
        );
        painter.rect_filled(strip, chrome::top_radius(12.0), p.bg_secondary);
        painter.hline(
            strip.x_range(),
            strip.bottom(),
            Stroke::new(1.0_f32, p.border),
        );
        let cy = strip.center().y;
        let mut x = strip.left() + 8.0;
        let side = 32.0;
        for (glyph, tip, cmd) in [
            (icons::ARROW_LEFT, "voltar", native::CMD_BACK),
            (icons::ARROW_RIGHT, "avançar", native::CMD_FORWARD),
            (icons::ROTATE_CW, "recarregar", native::CMD_RELOAD),
        ] {
            let b = Rect::from_min_size(pos2(x, cy - side / 2.0), vec2(side, side));
            if icon_button(ui, b, glyph, tip, false, p).clicked() {
                if cmd == native::CMD_RELOAD {
                    self.reload_frame(id);
                } else {
                    self.backend_command(id, cmd);
                }
            }
            x += side + 2.0;
        }
        painter.vline(
            x + 2.0,
            (cy - 12.0)..=(cy + 12.0),
            Stroke::new(1.0_f32, p.border),
        );
        x += 12.0;
        // direita: fechar, fixar, externo e voltar ao canvas
        let mut rx = strip.right() - 8.0;
        if icon_button(
            ui,
            Rect::from_min_size(pos2(rx - 32.0, cy - 16.0), vec2(32.0, 32.0)),
            icons::X,
            "fechar página",
            false,
            p,
        )
        .clicked()
        {
            self.close_frame(id);
            return;
        }
        rx -= 34.0;
        if icon_button(
            ui,
            Rect::from_min_size(pos2(rx - 32.0, cy - 16.0), vec2(32.0, 32.0)),
            icons::BOOKMARK,
            if f.pinned {
                "desafixar"
            } else {
                "fixar na comparação"
            },
            f.pinned,
            p,
        )
        .clicked()
        {
            self.toggle_pin(id);
        }
        rx -= 34.0;
        if icon_button(
            ui,
            Rect::from_min_size(pos2(rx - 32.0, cy - 16.0), vec2(32.0, 32.0)),
            icons::EXTERNAL_LINK,
            "abrir no navegador",
            false,
            p,
        )
        .clicked()
        {
            self.open_external(id);
        }
        rx -= 34.0 + 6.0;
        let back_w = 158.0;
        let back_rect = Rect::from_min_size(pos2(rx - back_w, cy - 15.0), vec2(back_w, 30.0));
        if label_button(
            ui,
            back_rect,
            Some(icons::MINIMIZE),
            "voltar ao canvas",
            false,
            false,
            p,
        )
        .clicked()
        {
            self.exit_focus();
            return;
        }
        // título e url no meio
        let title_left = x;
        let title_right = back_rect.left() - 12.0;
        if title_right - title_left > 80.0 {
            let title = frame_title(&f);
            text_left(
                ui,
                &painter,
                title_left,
                cy - 6.0,
                title_right - title_left,
                &title,
                kit::medium(12.5),
                p.text,
            );
            text_left(
                ui,
                &painter,
                title_left,
                cy + 8.0,
                title_right - title_left,
                &short_url(&f.url),
                FontId::proportional(10.5),
                p.faint,
            );
        }
        // corpo
        let live_here = self.live.contains(&id) && native::Backend::available();
        if live_here {
            painter.rect_filled(body, 0.0, p.bg);
            self.placements.push((
                id,
                native::Placement {
                    rect: body,
                    clip: rect,
                    visible: true,
                    interactive: true,
                },
            ));
        } else {
            painter.rect_filled(body, 0.0, p.bg);
            let c = body.center();
            painter.text(
                c + vec2(0.0, -18.0),
                Align2::CENTER_CENTER,
                frame_title(&f),
                kit::medium(20.0),
                p.text,
            );
            painter.text(
                c + vec2(0.0, 8.0),
                Align2::CENTER_CENTER,
                if native::Backend::available() {
                    "carregando a página…"
                } else {
                    "página viva só no macOS"
                },
                FontId::proportional(13.0),
                p.muted,
            );
            let btn = Rect::from_center_size(c + vec2(0.0, 46.0), vec2(196.0, 34.0));
            if label_button(
                ui,
                btn,
                Some(icons::EXTERNAL_LINK),
                "abrir no navegador",
                true,
                false,
                p,
            )
            .clicked()
            {
                self.open_external(id);
            }
            let _ = ctx;
        }
    }

    // ── painel lateral ───────────────────────────────────────────────────

    fn panel_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, p: Palette, rect: Rect) {
        let painter = ui.painter_at(rect);
        card(&painter, rect, p);
        let inner = rect.shrink2(vec2(12.0, 10.0));
        let header = Rect::from_min_size(inner.min, vec2(inner.width(), 30.0));
        let cy = header.center().y;
        // abas
        let mut tx = header.left();
        for (tab, label) in [
            (PanelTab::Pages, "páginas"),
            (PanelTab::Research, "pesquisa"),
        ] {
            let font = if self.panel_tab == tab {
                kit::medium(12.5)
            } else {
                FontId::proportional(12.5)
            };
            let g = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font.clone(), p.text));
            let w = g.size().x + 14.0;
            let r = Rect::from_min_size(pos2(tx, header.top()), vec2(w, header.height()));
            let id = ui.scope_id().with(("wc-panel-tab", label));
            let resp = ui.interact(r, id, Sense::click());
            let active = self.panel_tab == tab;
            let color = if active {
                p.text
            } else if resp.hovered() {
                p.text
            } else {
                p.muted
            };
            painter.text(
                pos2(r.center().x, cy),
                Align2::CENTER_CENTER,
                label,
                font,
                color,
            );
            if active {
                painter.hline(
                    (r.left() + 6.0)..=(r.right() - 6.0),
                    header.bottom() - 1.0,
                    Stroke::new(2.0_f32, p.accent_strong),
                );
            }
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.panel_tab = tab;
            }
            tx += w + 2.0;
        }
        // botão + (abre endereços)
        let plus = Rect::from_min_size(pos2(header.right() - 30.0, cy - 15.0), vec2(30.0, 30.0));
        if icon_button(ui, plus, icons::PLUS, "abrir endereços (⌘L)", false, p).clicked() {
            self.focus_omnibox = true;
        }
        painter.hline(
            inner.x_range(),
            header.bottom(),
            Stroke::new(1.0_f32, p.border),
        );
        let content = Rect::from_min_max(
            pos2(inner.left(), header.bottom() + 8.0),
            pos2(inner.right(), inner.bottom()),
        );
        if content.height() < 30.0 {
            return;
        }
        match self.panel_tab {
            PanelTab::Pages => self.pages_tab(ui, ctx, p, content),
            PanelTab::Research => self.research_tab(ui, p, content),
        }
    }

    fn pages_tab(&mut self, ui: &mut Ui, ctx: &egui::Context, p: Palette, content: Rect) {
        let has_content = !self.canvas.frames.is_empty() || !self.canvas.zones.is_empty();
        let show_map = has_content && content.height() >= 360.0;
        let mut y = content.top();
        if show_map {
            let map_rect =
                Rect::from_min_size(pos2(content.left(), y), vec2(content.width(), 94.0));
            self.minimap_ui(ui, ctx, p, map_rect);
            y += 100.0;
        }
        let frames: Vec<ateliet_core::webcanvas::Frame> = self.canvas.frames.clone();
        let zones: Vec<(Id, String, String, usize, f64, f64, f64, f64)> = self
            .canvas
            .zones
            .iter()
            .map(|z| {
                (
                    z.id,
                    z.name.clone(),
                    z.color.clone(),
                    self.canvas.zone_members(z.id).len(),
                    z.x,
                    z.y,
                    z.w,
                    z.h,
                )
            })
            .collect();
        let footer_h = 32.0;
        let detail_show = self.selected.is_some()
            && content.height() >= 470.0
            && self.canvas.frame(self.selected.unwrap()).is_some();
        let detail_h = if detail_show { 176.0 } else { 0.0 };
        let zones_h = if zones.is_empty() {
            0.0
        } else {
            let n = zones.len().min(2) as f32;
            (20.0 + n * 26.0 + if zones.len() > 2 { 16.0 } else { 0.0 }).min(88.0)
        };
        let footer = Rect::from_min_size(
            pos2(content.left(), content.bottom() - footer_h),
            vec2(content.width(), footer_h),
        );
        let mut cursor_bottom = footer.top() - 6.0;
        let detail_rect = if detail_show {
            let r = Rect::from_min_size(
                pos2(content.left(), cursor_bottom - detail_h),
                vec2(content.width(), detail_h),
            );
            cursor_bottom = r.top() - 6.0;
            Some(r)
        } else {
            None
        };
        let zones_rect = if zones_h > 0.0 {
            let r = Rect::from_min_size(
                pos2(content.left(), cursor_bottom - zones_h),
                vec2(content.width(), zones_h),
            );
            cursor_bottom = r.top() - 4.0;
            Some(r)
        } else {
            None
        };
        let list_rect = Rect::from_min_max(
            pos2(content.left(), y),
            pos2(content.right(), cursor_bottom.max(y + 30.0)),
        );

        // lista de páginas
        let scroll_id = ("wc-pages-scroll", self.name.clone());
        let list_bg_p = p;
        ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
            ui.set_clip_rect(list_rect);
            egui::ScrollArea::vertical()
                .id_salt(scroll_id)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(list_rect.width());
                    if frames.is_empty() {
                        let (r, _) =
                            ui.allocate_exact_size(vec2(list_rect.width(), 64.0), Sense::hover());
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            "nenhuma página ainda\ncole endereços na barra acima",
                            FontId::proportional(11.5),
                            list_bg_p.faint,
                        );
                        return;
                    }
                    for f in &frames {
                        let (row, resp) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
                        let selected = self.selected == Some(f.id);
                        let row_hover = resp.hovered();
                        let painter = ui.painter();
                        if selected {
                            painter.rect_filled(row, 8.0, p.accent_soft);
                            painter.rect_filled(
                                Rect::from_min_size(
                                    pos2(row.left() + 3.0, row.top() + 9.0),
                                    vec2(2.5, row.height() - 18.0),
                                ),
                                1.2,
                                p.accent_strong,
                            );
                        } else if row_hover {
                            painter.rect_filled(row, 8.0, p.bg_hover);
                        }
                        let cy = row.center().y;
                        let avatar =
                            Rect::from_center_size(pos2(row.left() + 24.0, cy), vec2(26.0, 26.0));
                        painter.rect_filled(avatar, 7.0, if selected { p.bg } else { p.bg_hover });
                        let title = frame_title(f);
                        let initial = title
                            .chars()
                            .find(|c| c.is_alphanumeric())
                            .unwrap_or('•')
                            .to_uppercase()
                            .next()
                            .unwrap_or('•');
                        painter.text(
                            avatar.center(),
                            Align2::CENTER_CENTER,
                            initial.to_string(),
                            kit::medium(11.5),
                            if selected { p.accent_strong } else { p.muted },
                        );
                        let close_w = 24.0;
                        let pin_w = 16.0;
                        let note_w = if !f.note.trim().is_empty() { 16.0 } else { 0.0 };
                        let text_left_x = avatar.right() + 8.0;
                        let max_w =
                            (row.right() - close_w - 8.0 - pin_w - note_w - 6.0 - text_left_x)
                                .max(24.0);
                        text_left(
                            ui,
                            painter,
                            text_left_x,
                            cy - 7.0,
                            max_w,
                            &title,
                            kit::medium(12.5),
                            p.text,
                        );
                        text_left(
                            ui,
                            painter,
                            text_left_x,
                            cy + 8.0,
                            max_w,
                            &short_url(&f.url),
                            FontId::proportional(10.5),
                            p.faint,
                        );
                        let mut ix = row.right() - close_w - 2.0;
                        if !f.note.trim().is_empty() {
                            painter.text(
                                pos2(ix - note_w / 2.0, cy),
                                Align2::CENTER_CENTER,
                                icons::STICKY_NOTE,
                                kit::icon_font(11.5),
                                p.faint,
                            );
                            ix -= note_w;
                        }
                        if f.pinned {
                            painter.text(
                                pos2(ix - pin_w / 2.0, cy),
                                Align2::CENTER_CENTER,
                                icons::BOOKMARK,
                                kit::icon_font(12.0),
                                p.accent_strong,
                            );
                        }
                        let close_rect = Rect::from_center_size(
                            pos2(row.right() - close_w / 2.0 - 2.0, cy),
                            vec2(close_w, 26.0),
                        );
                        let mut closed = false;
                        if selected || row_hover {
                            if icon_button(ui, close_rect, icons::X, "fechar página", false, p)
                                .clicked()
                            {
                                closed = true;
                            }
                        }
                        if closed {
                            self.close_frame(f.id);
                        } else if resp.double_clicked() {
                            self.enter_focus(f.id);
                        } else if resp.clicked() {
                            self.go_to(f.id);
                            self.canvas.touch(f.id);
                        }
                        if resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                    }
                });
        });

        // zonas
        if let Some(zr) = zones_rect {
            let painter = ui.painter_at(zr);
            painter.text(
                pos2(zr.left() + 2.0, zr.top() + 9.0),
                Align2::LEFT_CENTER,
                "zonas",
                kit::medium(10.5),
                p.faint,
            );
            let mut zy = zr.top() + 20.0;
            let shown = zones.len().min(2);
            for (zid, name, color, members, zx, zy_w, zw, zh) in zones.iter().take(shown) {
                let r = Rect::from_min_size(pos2(zr.left(), zy), vec2(zr.width(), 24.0));
                let id = ui.scope_id().with(("wc-zone-row", *zid));
                let resp = ui.interact(r, id, Sense::click());
                if resp.hovered() {
                    painter.rect_filled(r, 6.0, p.bg_hover);
                }
                let c = zone_color(color, p);
                painter.circle_filled(pos2(r.left() + 8.0, r.center().y), 4.0, c);
                text_left(
                    ui,
                    &painter,
                    r.left() + 18.0,
                    r.center().y,
                    r.width() - 70.0,
                    name,
                    FontId::proportional(11.5),
                    p.text,
                );
                painter.text(
                    pos2(r.right() - 28.0, r.center().y),
                    Align2::RIGHT_CENTER,
                    format!("{members}"),
                    FontId::proportional(10.5),
                    p.faint,
                );
                let del =
                    Rect::from_center_size(pos2(r.right() - 12.0, r.center().y), vec2(22.0, 22.0));
                let dr = icon_button(ui, del, icons::X, "remover zona", false, p);
                if dr.clicked() {
                    self.canvas.remove_zone(*zid);
                    self.changed();
                } else if resp.clicked() {
                    if self.canvas.layout != LayoutMode::Canvas {
                        self.focus = None;
                        self.canvas.layout = LayoutMode::Canvas;
                    }
                    if self.canvas_rect.is_positive() {
                        self.zoom = 0.8;
                        self.pan = self.canvas_rect.size() / 2.0
                            - vec2((*zx + *zw / 2.0) as f32, (*zy_w + *zh / 2.0) as f32)
                                * self.zoom;
                        self.last_zoom_change = Some(Instant::now());
                    }
                    self.changed();
                }
                zy += 26.0;
            }
            if zones.len() > shown {
                painter.text(
                    pos2(zr.left() + 18.0, zy + 6.0),
                    Align2::LEFT_CENTER,
                    format!(
                        "+{} zona{}",
                        zones.len() - shown,
                        if zones.len() - shown == 1 { "" } else { "s" }
                    ),
                    FontId::proportional(10.5),
                    p.faint,
                );
            }
        }

        // detalhe da página selecionada
        if let Some(dr) = detail_rect {
            if let Some(id) = self.selected {
                if let Some(f) = self.canvas.frame(id).cloned() {
                    let painter = ui.painter_at(dr);
                    painter.rect_filled(dr, 8.0, p.bg);
                    painter.rect_stroke(
                        dr,
                        8.0,
                        Stroke::new(1.0_f32, p.border),
                        egui::StrokeKind::Inside,
                    );
                    let din = dr.shrink2(vec2(10.0, 8.0));
                    painter.text(
                        pos2(din.left(), din.top() + 5.0),
                        Align2::LEFT_CENTER,
                        "página selecionada",
                        kit::medium(10.5),
                        p.faint,
                    );
                    let title = frame_title(&f);
                    text_left(
                        ui,
                        &painter,
                        din.left(),
                        din.top() + 23.0,
                        din.width(),
                        &title,
                        kit::medium(12.5),
                        p.text,
                    );
                    text_left(
                        ui,
                        &painter,
                        din.left(),
                        din.top() + 38.0,
                        din.width(),
                        &short_url(&f.url),
                        FontId::proportional(10.5),
                        p.faint,
                    );
                    let actions = [
                        ("foco", icons::MAXIMIZE_2, "focar página"),
                        ("fixar", icons::BOOKMARK, "fixar na comparação"),
                        ("duplicar", icons::COPY_PLUS, "duplicar página"),
                        ("externo", icons::EXTERNAL_LINK, "abrir no navegador"),
                        ("fechar", icons::X, "fechar página"),
                    ];
                    let mut ax = din.left();
                    let mut action: Option<&'static str> = None;
                    for (key, glyph, tip) in actions {
                        let br = Rect::from_min_size(pos2(ax, din.top() + 48.0), vec2(28.0, 28.0));
                        let active = key == "fixar" && f.pinned;
                        if icon_button(ui, br, glyph, tip, active, p).clicked() {
                            action = Some(key);
                        }
                        ax += 30.0;
                    }
                    painter.text(
                        pos2(din.left(), din.top() + 89.0),
                        Align2::LEFT_CENTER,
                        "nota",
                        kit::medium(10.5),
                        p.faint,
                    );
                    let note_rect = Rect::from_min_max(
                        pos2(din.left(), din.top() + 98.0),
                        pos2(din.right(), dr.bottom() - 8.0),
                    );
                    let mut buf = f.note.clone();
                    let r = text_area(
                        ui,
                        note_rect,
                        &mut buf,
                        "o que você viu nesta página…",
                        p,
                        &format!("frame-note-{}", id),
                        12.0,
                        false,
                    );
                    if r.changed() {
                        self.canvas.set_note(id, &buf);
                        self.changed();
                    }
                    if let Some(a) = action {
                        match a {
                            "foco" => self.enter_focus(id),
                            "fixar" => self.toggle_pin(id),
                            "duplicar" => self.duplicate_frame(id),
                            "externo" => self.open_external(id),
                            "fechar" => self.close_frame(id),
                            _ => {}
                        }
                    }
                }
            }
        }

        // rodapé: nova zona
        if label_button(
            ui,
            footer,
            Some(icons::SHAPES),
            "nova zona",
            false,
            false,
            p,
        )
        .clicked()
        {
            self.new_zone();
        }
    }

    fn minimap_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, p: Palette, map: Rect) {
        let painter = ui.painter_at(map);
        painter.rect_filled(map, 8.0, p.bg);
        painter.rect_stroke(
            map,
            8.0,
            Stroke::new(1.0_f32, p.border),
            egui::StrokeKind::Inside,
        );
        let Some(b) = self.canvas.bounds() else {
            painter.text(
                map.center(),
                Align2::CENTER_CENTER,
                "mapa",
                FontId::proportional(11.0),
                p.faint,
            );
            return;
        };
        let inner = map.shrink(10.0);
        let pad = 120.0;
        let (x0, y0, w, h) = (b.x - pad, b.y - pad, b.w + pad * 2.0, b.h + pad * 2.0);
        let scale = (inner.width() / w as f32).min(inner.height() / h as f32);
        let ox = inner.center().x - (w as f32 * scale) / 2.0;
        let oy = inner.center().y - (h as f32 * scale) / 2.0;
        let at = |x: f64, y: f64| pos2(ox + (x - x0) as f32 * scale, oy + (y - y0) as f32 * scale);
        for z in &self.canvas.zones {
            let r = Rect::from_min_size(
                at(z.x, z.y),
                vec2((z.w as f32 * scale).max(3.0), (z.h as f32 * scale).max(3.0)),
            );
            painter.rect_filled(r.intersect(inner), 2.0, veil(zone_color(&z.color, p), 0.22));
        }
        for f in &self.canvas.frames {
            let r = Rect::from_min_size(
                at(f.x, f.y),
                vec2((f.w as f32 * scale).max(3.0), (f.h as f32 * scale).max(3.0)),
            );
            let c = if self.selected == Some(f.id) {
                p.accent_strong
            } else {
                p.muted
            };
            painter.rect_filled(r.intersect(inner), 1.5, c);
        }
        if self.canvas.layout == LayoutMode::Canvas && self.canvas_rect.is_positive() {
            let vp = self.viewport_world();
            let vr = Rect::from_min_size(
                at(vp.x, vp.y),
                vec2(
                    (vp.w as f32 * scale).max(2.0),
                    (vp.h as f32 * scale).max(2.0),
                ),
            );
            let vi = vr.intersect(inner);
            if vi.is_positive() {
                painter.rect_filled(vi, 2.0, veil(p.accent_strong, 0.08));
                painter.rect_stroke(
                    vi,
                    2.0,
                    Stroke::new(1.2_f32, p.accent_strong),
                    egui::StrokeKind::Inside,
                );
            }
        }
        let resp = ui.interact(
            map,
            ui.scope_id().with(("wc-minimap", &self.name)),
            Sense::click_and_drag(),
        );
        if self.canvas.layout == LayoutMode::Canvas
            && self.canvas_rect.is_positive()
            && (resp.clicked() || resp.dragged())
        {
            if let Some(q) = resp.interact_pointer_pos() {
                let wx = x0 + ((q.x - ox) / scale) as f64;
                let wy = y0 + ((q.y - oy) / scale) as f64;
                self.pan = self.canvas_rect.size() / 2.0 - vec2(wx as f32, wy as f32) * self.zoom;
                self.last_zoom_change = Some(Instant::now());
                self.changed();
            }
        }
        if resp.hovered() {
            ctx.set_cursor_icon(if self.canvas.layout == LayoutMode::Canvas {
                egui::CursorIcon::PointingHand
            } else {
                egui::CursorIcon::Default
            });
        }
    }

    fn research_tab(&mut self, ui: &mut Ui, p: Palette, content: Rect) {
        let closed = self.canvas.closed.len();
        let save_h = 36.0;
        let row_h = 32.0;
        let reopen_h = if closed > 0 { row_h + 6.0 } else { 0.0 };
        let actions_h = save_h + 6.0 + row_h + 6.0 + reopen_h;
        let stats_h = 18.0;
        let note_h = (content.height() - actions_h - stats_h - 34.0).max(40.0);
        let painter = ui.painter_at(content);
        painter.text(
            pos2(content.left() + 2.0, content.top() + 6.0),
            Align2::LEFT_CENTER,
            "nota da pesquisa",
            kit::medium(10.5),
            p.faint,
        );
        let note_rect = Rect::from_min_size(
            pos2(content.left(), content.top() + 16.0),
            vec2(content.width(), note_h),
        );
        let mut buf = self.canvas.notes.clone();
        let r = text_area(
            ui,
            note_rect,
            &mut buf,
            "perguntas, achados, o fio que une as páginas…",
            p,
            "canvas-notes",
            12.5,
            false,
        );
        if r.changed() {
            self.canvas.set_notes(&buf);
            self.changed();
        }
        let mut y = note_rect.bottom() + 8.0;
        let frames_n = self.canvas.frames.len();
        let notes_n = self
            .canvas
            .frames
            .iter()
            .filter(|f| !f.note.trim().is_empty())
            .count();
        let trails_n = self.canvas.trails.len();
        let pins_n = self.canvas.pinned().len();
        let stats = format!(
            "{frames_n} página{} · {notes_n} nota{} · {trails_n} trilha{} · {pins_n} fixa{}",
            if frames_n == 1 { "" } else { "s" },
            if notes_n == 1 { "" } else { "s" },
            if trails_n == 1 { "" } else { "s" },
            if pins_n == 1 { "" } else { "s" },
        );
        text_left(
            ui,
            &painter,
            content.left() + 2.0,
            y + stats_h / 2.0,
            content.width() - 4.0,
            &stats,
            FontId::proportional(10.5),
            p.faint,
        );
        y += stats_h + 4.0;
        let save_rect = Rect::from_min_size(pos2(content.left(), y), vec2(content.width(), save_h));
        if label_button(
            ui,
            save_rect,
            Some(icons::SAVE),
            "salvar como nota no cofre",
            true,
            false,
            p,
        )
        .clicked()
        {
            self.save_note();
        }
        y += save_h + 6.0;
        let half = (content.width() - 6.0) / 2.0;
        let copy_full_w = ui.fonts_mut(|f| {
            f.layout_no_wrap("copiar markdown".to_string(), kit::medium(12.5), p.text)
                .size()
                .x
        }) + 19.0;
        let trail_full_w = ui.fonts_mut(|f| {
            f.layout_no_wrap("copiar trilha".to_string(), kit::medium(12.5), p.text)
                .size()
                .x
        }) + 19.0;
        let copy_label = if copy_full_w <= half - 2.0 {
            "copiar markdown"
        } else {
            "copiar md"
        };
        let trail_label = if trail_full_w <= half - 2.0 {
            "copiar trilha"
        } else {
            "trilha"
        };
        let copy_rect = Rect::from_min_size(pos2(content.left(), y), vec2(half, row_h));
        if label_button(
            ui,
            copy_rect,
            Some(icons::COPY),
            copy_label,
            false,
            false,
            p,
        )
        .clicked()
        {
            self.copy_research(ui.ctx());
        }
        let trail_rect =
            Rect::from_min_size(pos2(content.left() + half + 6.0, y), vec2(half, row_h));
        if label_button(
            ui,
            trail_rect,
            Some(icons::ROUTE),
            trail_label,
            false,
            false,
            p,
        )
        .clicked()
        {
            self.copy_trail(ui.ctx());
        }
        y += row_h + 6.0;
        if closed > 0 {
            let reopen_rect =
                Rect::from_min_size(pos2(content.left(), y), vec2(content.width(), row_h));
            if label_button(
                ui,
                reopen_rect,
                Some(icons::UNDO_2),
                &format!("reabrir fechada ({closed})"),
                false,
                false,
                p,
            )
            .clicked()
            {
                self.reopen_closed();
            }
        }
    }

    // ── overlays ─────────────────────────────────────────────────────────

    fn overlays_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, p: Palette, full: Rect) {
        if !self.overlay_open() {
            return;
        }
        // scrim para prompt e ajuda
        if self.help_open || self.prompt.is_some() {
            ui.painter().rect_filled(
                full,
                0.0,
                Color32::from_black_alpha(if p.dark { 110 } else { 36 }),
            );
        }
        if self.manager_open {
            self.canvas_manager_ui(ui, ctx, p, full);
        }
        if self.help_open {
            self.help_ui(ui, ctx, p, full);
        }
        if self.prompt.is_some() {
            self.prompt_ui(ui, ctx, p, full);
        }
    }

    fn canvas_manager_ui(&mut self, _ui: &mut Ui, ctx: &egui::Context, p: Palette, full: Rect) {
        // nomes atuais: pede ao workspace via lista do diretório
        let names = self.file.parent().map(list_canvases).unwrap_or_default();
        let current = self.name.clone();
        let list_h = ((names.len().max(1) as f32) * 36.0).min(198.0).max(44.0);
        let mut h = 12.0 + 20.0 + 8.0 + list_h + 10.0 + 1.0 + 10.0 + 34.0 + 10.0 + 30.0 + 12.0;
        if self.rename_open {
            h += 40.0;
        }
        if self.delete_confirm.is_some() {
            h += 40.0;
        }
        let w = 360.0_f32.min(full.width() - 24.0);
        let pos = pos2(
            full.left() + MARGIN + 12.0,
            full.top() + MARGIN + chrome::BAR_H + 10.0,
        );
        let mut pending: Option<Out> = None;
        egui::Area::new(egui::Id::unique(("wc-manager", &self.name)))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                let painter = ui.painter_at(rect);
                painter.add(chrome::overlay_shadow(p).as_shape(rect, CARD_RADIUS));
                painter.rect_filled(rect, CARD_RADIUS, p.bg_secondary);
                painter.rect_stroke(
                    rect,
                    CARD_RADIUS,
                    Stroke::new(1.0_f32, p.border),
                    egui::StrokeKind::Inside,
                );
                let inner = rect.shrink(12.0);
                let mut y = inner.top();
                painter.text(
                    pos2(inner.left(), y + 10.0),
                    Align2::LEFT_CENTER,
                    "pesquisa",
                    kit::medium(13.5),
                    p.text,
                );
                painter.text(
                    pos2(inner.right(), y + 10.0),
                    Align2::RIGHT_CENTER,
                    format!(
                        "{} canvas{}",
                        names.len(),
                        if names.len() == 1 { "" } else { "s" }
                    ),
                    FontId::proportional(10.5),
                    p.faint,
                );
                y += 28.0;
                // lista
                let list_rect =
                    Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), list_h));
                let scroll_id = ("wc-manager-scroll", self.name.clone());
                ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
                    ui.set_clip_rect(list_rect);
                    egui::ScrollArea::vertical()
                        .id_salt(scroll_id)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(list_rect.width());
                            if names.is_empty() {
                                let (r, _) = ui.allocate_exact_size(
                                    vec2(list_rect.width(), 44.0),
                                    Sense::hover(),
                                );
                                ui.painter().text(
                                    r.center(),
                                    Align2::CENTER_CENTER,
                                    "nenhum canvas salvo ainda",
                                    FontId::proportional(11.5),
                                    p.faint,
                                );
                            }
                            for name in &names {
                                let (row, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 36.0),
                                    Sense::click(),
                                );
                                let is_current =
                                    file_stem(&current).as_deref() == Some(name.as_str());
                                let pr = ui.painter();
                                if is_current || resp.hovered() {
                                    pr.rect_filled(
                                        row,
                                        7.0,
                                        if is_current {
                                            p.accent_soft
                                        } else {
                                            p.bg_hover
                                        },
                                    );
                                }
                                if is_current {
                                    pr.circle_filled(
                                        pos2(row.left() + 12.0, row.center().y),
                                        3.5,
                                        p.accent_strong,
                                    );
                                } else {
                                    pr.circle_filled(
                                        pos2(row.left() + 12.0, row.center().y),
                                        2.5,
                                        p.border_strong,
                                    );
                                }
                                text_left(
                                    ui,
                                    pr,
                                    row.left() + 24.0,
                                    row.center().y,
                                    row.width() - 86.0,
                                    name,
                                    if is_current {
                                        kit::medium(12.5)
                                    } else {
                                        FontId::proportional(12.5)
                                    },
                                    if is_current { p.accent_strong } else { p.text },
                                );
                                if is_current {
                                    pr.text(
                                        pos2(row.right() - 10.0, row.center().y),
                                        Align2::RIGHT_CENTER,
                                        "aberto",
                                        FontId::proportional(10.0),
                                        p.accent_strong,
                                    );
                                }
                                if resp.clicked() {
                                    if is_current {
                                        self.manager_open = false;
                                    } else {
                                        pending = Some(Out::SwitchCanvas(name.clone()));
                                    }
                                }
                                if resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                            }
                        });
                });
                y += list_h + 10.0;
                painter.hline(inner.x_range(), y, Stroke::new(1.0_f32, p.border));
                y += 10.0;
                // novo canvas
                let create_w = 78.0;
                let field_rect = Rect::from_min_size(
                    pos2(inner.left(), y),
                    vec2(inner.width() - create_w - 6.0, 34.0),
                );
                let fr = chrome::single_line(
                    ui,
                    field_rect,
                    &mut self.new_canvas_name,
                    "novo canvas…",
                    12.5,
                    p,
                    "manager-new",
                    10.0,
                    false,
                );
                let create_rect = Rect::from_min_size(
                    pos2(inner.left() + inner.width() - create_w, y),
                    vec2(create_w, 34.0),
                );
                let create_clicked =
                    label_button(ui, create_rect, None, "criar", true, false, p).clicked();
                let create_enter =
                    fr.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
                if create_clicked || create_enter {
                    let name = self.new_canvas_name.trim().to_string();
                    if name.is_empty() {
                        self.out.push(Out::Toast("dê um nome ao canvas".into()));
                    } else {
                        self.new_canvas_name.clear();
                        pending = Some(Out::CreateCanvas(name));
                    }
                }
                y += 34.0 + 10.0;
                // ações do atual
                let actions = [("renomear", 82.0), ("duplicar", 78.0), ("excluir", 70.0)];
                let mut ax = inner.left();
                for (label, aw) in actions {
                    let r = Rect::from_min_size(pos2(ax, y), vec2(aw, 30.0));
                    let clicked = if label == "excluir" && self.delete_confirm.is_some() {
                        danger_button(ui, r, label, p).clicked()
                    } else {
                        label_button(
                            ui,
                            r,
                            None,
                            label,
                            false,
                            label == "renomear" && self.rename_open,
                            p,
                        )
                        .clicked()
                    };
                    if clicked {
                        match label {
                            "renomear" => {
                                self.rename_open = !self.rename_open;
                                if self.rename_open {
                                    self.rename_name = current.clone();
                                    self.rename_focus = true;
                                    self.delete_confirm = None;
                                }
                            }
                            "duplicar" => pending = Some(Out::DuplicateCanvas(current.clone())),
                            "excluir" => {
                                if self.delete_confirm.as_deref() == Some(current.as_str()) {
                                    pending = Some(Out::DeleteCanvas(current.clone()));
                                } else {
                                    self.delete_confirm = Some(current.clone());
                                    self.rename_open = false;
                                }
                            }
                            _ => {}
                        }
                    }
                    ax += aw + 6.0;
                }
                y += 30.0 + 10.0;
                if self.rename_open {
                    let rw = 78.0;
                    let rr = Rect::from_min_size(
                        pos2(inner.left(), y),
                        vec2(inner.width() - rw - 6.0, 32.0),
                    );
                    let rf = self.rename_focus;
                    self.rename_focus = false;
                    let resp = chrome::single_line(
                        ui,
                        rr,
                        &mut self.rename_name,
                        "novo nome…",
                        12.5,
                        p,
                        "manager-rename",
                        10.0,
                        rf,
                    );
                    let to = self.rename_name.trim().to_string();
                    let br = Rect::from_min_size(
                        pos2(inner.left() + inner.width() - rw, y),
                        vec2(rw, 32.0),
                    );
                    let clicked = label_button(ui, br, None, "renomear", true, false, p).clicked();
                    let enter = resp.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
                    if (clicked || enter) && !to.is_empty() {
                        pending = Some(Out::RenameCanvas {
                            from: current.clone(),
                            to,
                        });
                    }
                    y += 40.0;
                }
                if self.delete_confirm.as_deref() == Some(current.as_str()) {
                    let bw = 74.0;
                    let confirm_w = (inner.width() - 2.0 * bw - 6.0 - 10.0).max(24.0);
                    text_left(
                        ui,
                        &painter,
                        inner.left(),
                        y + 14.0,
                        confirm_w,
                        &format!("excluir “{current}” e as notas?"),
                        FontId::proportional(11.5),
                        p.error,
                    );
                    let cancel = Rect::from_min_size(
                        pos2(inner.right() - 2.0 * bw - 6.0, y),
                        vec2(bw, 28.0),
                    );
                    let confirm = Rect::from_min_size(pos2(inner.right() - bw, y), vec2(bw, 28.0));
                    if label_button(ui, cancel, None, "cancelar", false, false, p).clicked() {
                        self.delete_confirm = None;
                    }
                    if danger_button(ui, confirm, "excluir", p).clicked() {
                        pending = Some(Out::DeleteCanvas(current.clone()));
                    }
                }
            });
        // fechar por Esc ou clique fora
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && pending.is_none() {
            self.manager_open = false;
        }
        let _ = &mut pending;
        if let Some(o) = pending {
            match o {
                Out::SwitchCanvas(_)
                | Out::CreateCanvas(_)
                | Out::RenameCanvas { .. }
                | Out::DuplicateCanvas(_)
                | Out::DeleteCanvas(_) => {
                    self.manager_open = false;
                }
                _ => {}
            }
            self.out.push(o);
        }
        // clique fora fecha (mas não quando o próprio seletor na barra foi clicado neste quadro)
        let sel_clicked = ctx.input(|i| i.pointer.any_click());
        if sel_clicked {
            if let Some(q) = ctx.input(|i| i.pointer.interact_pos()) {
                let bar_sel = !full.contains(q); // nunca: só para manter o tipo
                let _ = bar_sel;
                let inside_manager = q.x >= full.left() + MARGIN + 12.0
                    && q.x <= full.left() + MARGIN + 12.0 + w
                    && q.y >= full.top() + MARGIN + chrome::BAR_H + 10.0
                    && q.y <= full.top() + MARGIN + chrome::BAR_H + 10.0 + h;
                let in_bar = q.y <= full.top() + MARGIN + chrome::BAR_H;
                if !inside_manager && !in_bar {
                    self.manager_open = false;
                }
            }
        }
    }

    fn help_ui(&mut self, _ui: &mut Ui, ctx: &egui::Context, p: Palette, full: Rect) {
        let w = 620.0_f32.min((full.width() - 40.0).max(240.0));
        let h = 372.0_f32.min((full.height() - 40.0).max(220.0));
        let pos = full.center() - vec2(w / 2.0, h / 2.0);
        let mut close = false;
        egui::Area::new(egui::Id::unique(("wc-help", &self.name)))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                let painter = ui.painter_at(rect);
                painter.add(chrome::overlay_shadow(p).as_shape(rect, CARD_RADIUS));
                painter.rect_filled(rect, CARD_RADIUS, p.bg_secondary);
                painter.rect_stroke(
                    rect,
                    CARD_RADIUS,
                    Stroke::new(1.0_f32, p.border),
                    egui::StrokeKind::Inside,
                );
                let inner = rect.shrink2(vec2(22.0, 18.0));
                painter.text(
                    pos2(inner.left(), inner.top() + 10.0),
                    Align2::LEFT_CENTER,
                    "gestos do webcanvas",
                    kit::medium(17.0),
                    p.text,
                );
                let xr = Rect::from_min_size(
                    pos2(inner.right() - 28.0, inner.top() - 2.0),
                    vec2(28.0, 28.0),
                );
                if icon_button(ui, xr, icons::X, "fechar", false, p).clicked() {
                    close = true;
                }
                let cols = [
                    (
                        "estúdio",
                        vec![
                            ("abrir endereços (vários de uma vez)", "⌘L"),
                            ("buscar no canvas", "⌘F"),
                            ("mapa · grade · comparar", "⌘1 2 3"),
                            ("salvar como nota", "barra"),
                            ("novo canvas", "seletor"),
                            ("fechar o webcanvas", "botão ×"),
                        ],
                    ),
                    (
                        "páginas",
                        vec![
                            ("focar a página sob o ponteiro", "espaço"),
                            ("voltar do foco", "esc"),
                            ("mover a vista no mapa", "arrastar o vazio"),
                            ("aproximar / afastar", "roda ou ⌘+ −"),
                            ("enquadrar tudo", "⇧1"),
                            ("fechar a página selecionada", "delete"),
                            ("reabrir fechada", "⌘⇧T"),
                            ("reordenar na grade", "arrastar o topo"),
                            ("remover trilha", "duplo clique nela"),
                        ],
                    ),
                ];
                let col_w = (inner.width() - 28.0) / 2.0;
                let top = inner.top() + 38.0;
                let ok_top = inner.bottom() - 32.0;
                let max_rows = cols
                    .iter()
                    .map(|(_, rows)| rows.len())
                    .max()
                    .unwrap_or(1) as f32;
                let first_ry = top + 24.0;
                let last_ry = ok_top - 12.0;
                let step = if max_rows > 1.0 {
                    ((last_ry - first_ry) / (max_rows - 1.0))
                        .clamp(12.0, 27.0)
                } else {
                    27.0
                };
                for (ci, (title, rows)) in cols.iter().enumerate() {
                    let cx = inner.left() + ci as f32 * (col_w + 28.0);
                    painter.text(
                        pos2(cx, top),
                        Align2::LEFT_CENTER,
                        *title,
                        kit::medium(10.5),
                        p.faint,
                    );
                    let mut ry = first_ry;
                    for (label, key) in rows {
                        let kw = keycap_width(ui, key);
                        let label_w = (col_w - kw - 10.0).max(20.0);
                        text_left(
                            ui,
                            &painter,
                            cx,
                            ry,
                            label_w,
                            label,
                            FontId::proportional(12.0),
                            p.text,
                        );
                        keycap(ui, &painter, cx + col_w, ry, key, p);
                        ry += step;
                    }
                }
                let ok = Rect::from_min_size(
                    pos2(inner.right() - 92.0, ok_top),
                    vec2(92.0, 32.0),
                );
                if label_button(ui, ok, None, "entendi", true, false, p).clicked() {
                    close = true;
                }
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || close {
            self.help_open = false;
        }
        // clique fora fecha
        if ctx.input(|i| i.pointer.any_click()) {
            if let Some(q) = ctx.input(|i| i.pointer.interact_pos()) {
                let inside = q.x >= pos.x && q.x <= pos.x + w && q.y >= pos.y && q.y <= pos.y + h;
                if !inside {
                    self.help_open = false;
                }
            }
        }
    }

    fn prompt_ui(&mut self, _ui: &mut Ui, ctx: &egui::Context, p: Palette, full: Rect) {
        let Some((kind, mut buf)) = self.prompt.take() else {
            return;
        };
        let (title, hint) = match &kind {
            Prompt::NewFrame(_) => ("endereço do quadro", "example.com ou https://…"),
            Prompt::Address(_) => ("endereço", "example.com ou https://…"),
            Prompt::ZoneName(_) => ("nome da zona", "tema"),
        };
        let w = 440.0_f32.min(full.width() - 40.0);
        let h = 126.0;
        let pos = pos2(full.center().x - w / 2.0, full.top() + 92.0);
        let mut done: Option<bool> = None;
        egui::Area::new(egui::Id::unique(("wc-prompt", &self.name)))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                let painter = ui.painter_at(rect);
                painter.add(chrome::overlay_shadow(p).as_shape(rect, CARD_RADIUS));
                painter.rect_filled(rect, CARD_RADIUS, p.bg_secondary);
                painter.rect_stroke(
                    rect,
                    CARD_RADIUS,
                    Stroke::new(1.0_f32, p.border),
                    egui::StrokeKind::Inside,
                );
                let inner = rect.shrink2(vec2(16.0, 14.0));
                painter.text(
                    pos2(inner.left(), inner.top() + 7.0),
                    Align2::LEFT_CENTER,
                    title,
                    kit::medium(11.5),
                    p.muted,
                );
                let field = Rect::from_min_size(
                    pos2(inner.left(), inner.top() + 22.0),
                    vec2(inner.width(), 36.0),
                );
                let focus = self.prompt_focus;
                self.prompt_focus = false;
                let r = chrome::single_line(
                    ui,
                    field,
                    &mut buf,
                    hint,
                    14.0,
                    p,
                    "prompt-field",
                    12.0,
                    focus,
                );
                let enter = (r.has_focus() || r.lost_focus())
                    && ctx.input(|i| i.key_pressed(egui::Key::Enter));
                let bw = 86.0;
                let ok_rect = Rect::from_min_size(
                    pos2(inner.right() - bw, inner.bottom() - 30.0),
                    vec2(bw, 30.0),
                );
                let cancel_rect = Rect::from_min_size(
                    pos2(ok_rect.left() - bw - 8.0, inner.bottom() - 30.0),
                    vec2(bw, 30.0),
                );
                if label_button(ui, cancel_rect, None, "cancelar", false, false, p).clicked() {
                    done = Some(false);
                }
                if label_button(ui, ok_rect, None, "confirmar", true, false, p).clicked() || enter {
                    done = Some(true);
                }
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            done = Some(false);
        }
        match done {
            Some(true) => self.confirm_prompt(kind, buf),
            Some(false) => {}
            None => {
                self.prompt = Some((kind, buf));
            }
        }
    }

    fn confirm_prompt(&mut self, kind: Prompt, buf: String) {
        match kind {
            Prompt::NewFrame(at) => match self.canvas.add_frame(&buf, at, None) {
                Some(id) => {
                    self.selected = Some(id);
                    self.pulse = Some((id, Instant::now()));
                    self.canvas.touch(id);
                    self.changed();
                }
                None => self.out.push(Out::Toast(
                    "endereço inválido — só http, https ou um domínio".into(),
                )),
            },
            Prompt::Address(id) => {
                if normalize_url(&buf).is_some() && self.canvas.set_url(id, &buf) {
                    self.loaded_url.remove(&id);
                    self.changed();
                } else {
                    self.out.push(Out::Toast(
                        "endereço inválido — só http, https ou um domínio".into(),
                    ));
                }
            }
            Prompt::ZoneName(id) => {
                if let Some(z) = self.canvas.zones.iter_mut().find(|z| z.id == id) {
                    if !buf.trim().is_empty() {
                        z.name = buf.trim().to_string();
                    }
                }
                self.changed();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{bar_selector_width, flow_rows};

    fn row_width(widths: &[f32], row: &[usize], gap: f32) -> f32 {
        row.iter().map(|&i| widths[i]).sum::<f32>() + gap * (row.len().saturating_sub(1) as f32)
    }

    #[test]
    fn dicas_ficam_numa_linha_quando_cabem() {
        // larguras aproximadas das três dicas ("⌘L endereços", etc.)
        let widths = [85.0, 128.0, 191.0];
        let rows = flow_rows(&widths, 22.0, 800.0);
        assert_eq!(rows, vec![vec![0, 1, 2]]);
        assert!(row_width(&widths, &rows[0], 22.0) <= 800.0);
    }

    #[test]
    fn dicas_quebram_em_linhas_sem_colidir_nem_sumir() {
        let widths = [85.0, 128.0, 191.0];
        let gap = 22.0;
        for max_w in [400.0, 300.0, 200.0, 100.0] {
            let rows = flow_rows(&widths, gap, max_w);
            let flat: Vec<usize> = rows.iter().flatten().copied().collect();
            assert_eq!(flat, vec![0, 1, 2], "ordem preservada em {max_w}");
            for (i, row) in rows.iter().enumerate() {
                assert!(!row.is_empty());
                // uma linha só passa do limite quando tem um único item maior
                // que a largura disponível (nesse caso ele fica sozinho)
                if row.len() > 1 {
                    assert!(
                        row_width(&widths, row, gap) <= max_w,
                        "linha {i} estourou em {max_w}"
                    );
                }
            }
        }
        // 400 px: primeira linha com duas dicas, segunda com a mais longa
        assert_eq!(
            flow_rows(&widths, gap, 400.0),
            vec![vec![0, 1], vec![2]]
        );
    }

    #[test]
    fn seletor_da_barra_encolhe_em_janela_estreita() {
        assert_eq!(bar_selector_width(1200.0), 176.0);
        assert_eq!(bar_selector_width(900.0), 176.0);
        assert_eq!(bar_selector_width(616.0), 128.0);
        assert_eq!(bar_selector_width(520.0), 104.0);
        assert_eq!(bar_selector_width(400.0), 0.0);
        let widths: Vec<f32> = [1200.0, 900.0, 700.0, 500.0, 400.0]
            .into_iter()
            .map(bar_selector_width)
            .collect();
        assert!(widths.windows(2).all(|w| w[0] >= w[1]));
    }
}
