//! Peças visuais locais do estúdio webcanvas: botões, cartões, campos e
//! truncamento desenhados à mão sobre o `Palette` do cofre. Fica dentro de
//! `webcanvas_ui/` de propósito — o `kit.rs` é compartilhado com o resto do
//! app e não é alterado por esta tela.

use crate::kit;
use crate::theme::{mix, veil, Palette};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Galley, Pos2, Rect, Response, RichText, Sense,
    Stroke, Ui, Vec2,
};
use std::sync::Arc;

/// Raio dos cartões flutuantes (barra, painel, overlays).
pub const CARD_RADIUS: f32 = 12.0;
/// Raio de controles e campos.
pub const CTL_RADIUS: f32 = 8.0;
/// Altura da barra de comando.
pub const BAR_H: f32 = 56.0;
/// Margem externa do estúdio.
pub const MARGIN: f32 = 12.0;
/// Faixa de status no rodapé.
pub const STATUS_H: f32 = 30.0;
/// Largura do painel lateral.
pub const PANEL_W: f32 = 252.0;
/// Altura do cabeçalho de um cartão de página (fora da view nativa).
pub const FRAME_HEADER: f32 = 34.0;

pub fn card_shadow(p: Palette) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 8],
        blur: 26,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 110 } else { 30 }),
    }
}

pub fn frame_shadow(p: Palette) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 5],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 95 } else { 26 }),
    }
}

/// Um cartão de papel flutuante: sombra, preenchimento e fio de 1 px.
pub fn card(painter: &egui::Painter, rect: Rect, p: Palette) {
    painter.add(card_shadow(p).as_shape(rect, CARD_RADIUS));
    painter.rect_filled(rect, CARD_RADIUS, p.bg_secondary);
    painter.rect_stroke(
        rect,
        CARD_RADIUS,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
}

/// Um campo de texto de uma linha com moldura própria; devolve a resposta do
/// `TextEdit` para foco/Enter/Esc.
pub fn single_line(
    ui: &mut Ui,
    rect: Rect,
    buf: &mut String,
    hint: &str,
    font_size: f32,
    p: Palette,
    id_salt: &str,
    pad_left: f32,
    focus: bool,
) -> Response {
    let id = ui.make_persistent_id(("wc-single", id_salt));
    let focused = ui.memory(|m| m.has_focus(id));
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CTL_RADIUS, p.bg);
    if focused {
        painter.rect_stroke(
            rect,
            CTL_RADIUS,
            Stroke::new(1.5_f32, p.accent_strong),
            egui::StrokeKind::Inside,
        );
    } else {
        painter.rect_stroke(
            rect,
            CTL_RADIUS,
            Stroke::new(1.0_f32, p.border),
            egui::StrokeKind::Inside,
        );
    }
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + pad_left, rect.top() + 1.0),
        Pos2::new(rect.right() - 10.0, rect.bottom() - 1.0),
    );
    let h = (font_size * 1.5).min(inner.height());
    let text_rect = Rect::from_center_size(inner.center(), Vec2::new(inner.width(), h));
    let mut resp = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        let r = ui.add(
            egui::TextEdit::singleline(buf)
                .id(id)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .desired_width(f32::INFINITY)
                .font(FontId::proportional(font_size))
                .hint_text(RichText::new(hint).color(p.faint)),
        );
        if focus {
            r.request_focus();
        }
        resp = Some(r);
    });
    resp.unwrap_or_else(|| ui.interact(rect, id, Sense::click()))
}

/// Campo multilinha dentro de um retângulo fixo, com rolagem interna.
#[allow(clippy::too_many_arguments)]
pub fn text_area(
    ui: &mut Ui,
    rect: Rect,
    buf: &mut String,
    hint: &str,
    p: Palette,
    id_salt: &str,
    font_size: f32,
    focus: bool,
) -> Response {
    let id = ui.make_persistent_id(("wc-area", id_salt));
    let focused = ui.memory(|m| m.has_focus(id));
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CTL_RADIUS, p.bg);
    if focused {
        painter.rect_stroke(
            rect,
            CTL_RADIUS,
            Stroke::new(1.5_f32, p.accent_strong),
            egui::StrokeKind::Inside,
        );
    } else {
        painter.rect_stroke(
            rect,
            CTL_RADIUS,
            Stroke::new(1.0_f32, p.border),
            egui::StrokeKind::Inside,
        );
    }
    let inner = rect.shrink2(Vec2::new(9.0, 7.0));
    let mut resp = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .max_width(inner.width())
            .max_height(inner.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let r = ui.add(
                    egui::TextEdit::multiline(buf)
                        .id(id)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .font(FontId::proportional(font_size))
                        .hint_text(RichText::new(hint).color(p.faint)),
                );
                if focus {
                    r.request_focus();
                }
                resp = Some(r);
            });
    });
    resp.unwrap_or_else(|| ui.interact(rect, id, Sense::click()))
}

/// Botão só de ícone, desenhado à mão. O hover anima a cor de fundo em
/// 120 ms; o estado ativo usa o lavado do acento.
pub fn icon_button(
    ui: &mut Ui,
    rect: Rect,
    glyph: &str,
    tip: &str,
    active: bool,
    p: Palette,
) -> Response {
    let id = ui.make_persistent_id(("wc-icon", rect.min.x.to_bits(), rect.min.y.to_bits(), tip));
    let r = ui.interact(rect, id, Sense::click());
    let label = if tip.is_empty() { glyph } else { tip };
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hov"), r.hovered() && !active, 0.12);
    let fill = if active {
        p.accent_soft
    } else if r.is_pointer_button_down_on() {
        p.bg_active
    } else if hover > 0.0 {
        veil(p.text, 0.07 * hover)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CTL_RADIUS, fill);
    }
    let color = if active {
        p.accent_strong
    } else if r.hovered() {
        p.text
    } else {
        p.muted
    };
    let size = (rect.width().min(rect.height()) * 0.5).clamp(13.0, 16.0);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        kit::icon_font(size),
        color,
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if tip.is_empty() {
        r
    } else {
        r.on_hover_text(RichText::new(tip).size(11.5))
    }
}

/// Botão com ícone opcional e rótulo, alinhado à esquerda. `primary` usa o
/// preenchimento forte; `active` o lavado do acento; o resto é fantasma.
pub fn label_button(
    ui: &mut Ui,
    rect: Rect,
    glyph: Option<&str>,
    label: &str,
    primary: bool,
    active: bool,
    p: Palette,
) -> Response {
    let id = ui.make_persistent_id(("wc-btn", label, rect.min.x.to_bits(), rect.min.y.to_bits()));
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hov"), r.hovered(), 0.12);
    let fill = if primary {
        if r.is_pointer_button_down_on() {
            mix(p.accent_strong, p.text, 0.18)
        } else {
            p.accent_strong
        }
    } else if active {
        p.accent_soft
    } else if r.is_pointer_button_down_on() {
        p.bg_active
    } else if hover > 0.0 {
        veil(p.text, 0.06 * hover)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CTL_RADIUS, fill);
    } else if !primary {
        ui.painter().rect_stroke(
            rect,
            CTL_RADIUS,
            Stroke::new(1.0_f32, p.border),
            egui::StrokeKind::Inside,
        );
    }
    let fg = if primary {
        p.on_accent
    } else if active {
        p.accent_strong
    } else if r.hovered() {
        p.text
    } else {
        p.muted
    };
    let font = kit::medium(12.5);
    // Se o botão encolher (painel estreito), o rótulo trunca em vez de
    // vazar para fora do retângulo e invadir o botão vizinho.
    let glyph_extra = if glyph.is_some() { 19.0 } else { 0.0 };
    let max_text = (rect.width() - glyph_extra - 4.0).max(8.0);
    let galley = ellipsis(ui, label, font, fg, max_text);
    let mut width = galley.size().x;
    let text_left;
    if let Some(glyph) = glyph {
        width += 19.0;
        text_left = rect.center().x - width / 2.0 + 19.0;
        ui.painter().text(
            Pos2::new(rect.center().x - width / 2.0 + 7.0, rect.center().y),
            Align2::CENTER_CENTER,
            glyph,
            kit::icon_font(13.5),
            fg,
        );
    } else {
        text_left = rect.center().x - width / 2.0;
    }
    ui.painter().galley(
        Pos2::new(text_left, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// Trunca um texto com reticências na largura dada.
pub fn ellipsis_ctx(
    ctx: &egui::Context,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(12.0));
    ctx.fonts_mut(|f| f.layout_job(job))
}

pub fn ellipsis(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    ellipsis_ctx(ui.ctx(), text, font, color, max_w)
}

/// Escreve um texto truncado à esquerda, centralizado verticalmente em `cy`.
pub fn text_left(
    ui: &Ui,
    painter: &egui::Painter,
    left: f32,
    cy: f32,
    max_w: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    if max_w < 8.0 {
        return;
    }
    let g = ellipsis(ui, text, font, color, max_w);
    painter.galley(Pos2::new(left, cy - g.size().y / 2.0), g, color);
}

fn keycap_font() -> FontId {
    FontId::proportional(10.5)
}

/// Largura (com o respiro interno) que uma cápsula de tecla vai ocupar.
pub fn keycap_width(ui: &Ui, label: &str) -> f32 {
    ui.fonts_mut(|f| {
        f.layout_no_wrap(label.to_string(), keycap_font(), Color32::WHITE)
            .size()
            .x
    }) + 12.0
}

/// Uma tecla desenhada como cápsula discreta. `right` é a borda direita;
/// devolve a borda esquerda do retângulo desenhado.
pub fn keycap(
    ui: &Ui,
    painter: &egui::Painter,
    right: f32,
    cy: f32,
    label: &str,
    p: Palette,
) -> f32 {
    let font = keycap_font();
    let g = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font, p.muted));
    let w = g.size().x + 12.0;
    let rect = Rect::from_min_size(Pos2::new(right - w, cy - 9.0), Vec2::new(w, 18.0));
    painter.rect(
        rect,
        5.0,
        p.bg_secondary,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(rect.left() + 6.0, cy - g.size().y / 2.0),
        g,
        p.muted,
    );
    rect.left()
}

/// O fundo do estúdio: um tom de papel levemente aquecido em relação à
/// página, para o canvas não brigar com o branco das notas.
pub fn studio_bg(p: Palette) -> Color32 {
    if p.dark {
        mix(p.bg, p.bg_secondary, 0.55)
    } else {
        mix(p.bg, p.bg_secondary, 0.72)
    }
}

/// Sombra para overlays (mais funda que a dos cartões).
pub fn overlay_shadow(p: Palette) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 16],
        blur: 48,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 150 } else { 42 }),
    }
}

/// Cantos arredondados só no topo (cabeçalho de cartão).
pub fn top_radius(r: f32) -> CornerRadius {
    CornerRadius {
        nw: r as u8,
        ne: r as u8,
        sw: 0,
        se: 0,
    }
}

#[allow(dead_code)]
pub fn bottom_radius(r: f32) -> CornerRadius {
    CornerRadius {
        nw: 0,
        ne: 0,
        sw: r as u8,
        se: r as u8,
    }
}

#[allow(dead_code)]
pub fn shadow_pad(p: Palette) -> Vec2 {
    Vec2::new(0.0, if p.dark { 8.0 } else { 5.0 })
}
