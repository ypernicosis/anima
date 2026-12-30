//! Shared visual pieces of the letter studio: the cover board, small card
//! frames, labels and hex colours. Everything here is drawn with the house
//! palette (paper, ink, one accent) and tokens from `design/TOKENS.md`.

use crate::host::{self, Caches};
use crate::kit;
use crate::theme::Palette;
use crate::vault::Vault;
use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, Response, RichText, Sense, Stroke, Ui,
};
use techne_core::scriptorium::book::Book;

pub(super) fn hex_color(hex: &str) -> Option<Color32> {
    let h = hex.trim().trim_start_matches('#');
    let h = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        h.to_string()
    };
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(&h, 16).ok()?;
    Some(Color32::from_rgb(
        ((v >> 16) & 255) as u8,
        ((v >> 8) & 255) as u8,
        (v & 255) as u8,
    ))
}

pub(super) fn paper() -> Color32 {
    Color32::from_rgb(0xF4, 0xF2, 0xEC)
}

/// A panel with a hairline and the house's small radius.
pub(super) fn panel_frame(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(4.0)
}

pub(super) fn soft_frame(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg_secondary)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(4.0)
}

/// A small caps section rule with an optional count.
pub(super) fn section_head(ui: &mut Ui, title: &str, detail: &str, p: Palette) {
    ui.horizontal(|ui| {
        kit::eyebrow(ui, title, p);
        if !detail.is_empty() {
            ui.label(RichText::new(detail).size(11.0).color(p.faint));
        }
    });
}

/// The book's cover: composed art when it exists, else the coloured board
/// with the title. This is the shelf and spotlight cover, shared by the
/// landing and the workspace.
pub(super) fn cover_art(
    ui: &mut Ui,
    vault: &Vault,
    caches: &mut Caches,
    b: &Book,
    size: egui::Vec2,
    selected: bool,
    p: Palette,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let painter = ui.painter_at(rect.expand(8.0));
    painter.rect_filled(
        rect.translate(vec2(0.0, 2.0)),
        3.0,
        Color32::from_black_alpha(if p.dark { 70 } else { 22 }),
    );
    let capa =
        techne_core::scriptorium::link_text(b.fm.get("capa").unwrap_or(&serde_json::Value::Null));
    let tex = host::cover_front(ui.ctx(), vault, caches, b).or_else(|| {
        if capa.is_empty() {
            None
        } else {
            host::image(ui.ctx(), vault, caches, &capa, &b.path)
        }
    });
    if let Some((id, sz)) = tex {
        let k = (rect.width() / sz.x.max(1.0)).max(rect.height() / sz.y.max(1.0));
        let uv = egui::Rect::from_center_size(
            pos2(0.5, 0.5),
            vec2(rect.width() / (sz.x * k), rect.height() / (sz.y * k)),
        );
        painter
            .add(egui::epaint::RectShape::filled(rect, 3.0, Color32::WHITE).with_texture(id, uv));
    } else {
        let c = hex_color(&b.color).unwrap_or(p.bg_active);
        painter.rect_filled(rect, 3.0, c);
        let ink = paper();
        let inner = rect.shrink(rect.width() * 0.07);
        painter.rect_stroke(
            inner,
            1.0,
            Stroke::new(0.8_f32, Color32::from_white_alpha(55)),
            egui::StrokeKind::Inside,
        );
        let fs = (rect.width() / 9.0).clamp(11.0, 23.0);
        let title = if b.title.is_empty() {
            "Sem título"
        } else {
            &b.title
        };
        let g = painter.layout(title.to_string(), kit::serif(fs), ink, rect.width() * 0.78);
        let ty = rect.top() + rect.height() * 0.26;
        let tx = rect.center().x - g.size().x / 2.0;
        let title_h = g.size().y;
        painter.galley(pos2(tx, ty), g, ink);
        if !b.author.is_empty() {
            let ag = painter.layout(
                b.author.clone(),
                egui::FontId::proportional(fs * 0.48),
                ink.gamma_multiply(0.86),
                rect.width() * 0.78,
            );
            let ay = rect.bottom() - rect.height() * 0.13 - ag.size().y;
            let ax = rect.center().x - ag.size().x / 2.0;
            painter.galley(pos2(ax, ay), ag, ink);
        }
        // small rule under the title, like a cover typographer would set
        let rule_y = ty + title_h + 6.0;
        if rule_y < rect.bottom() - 22.0 {
            painter.hline(
                (rect.center().x - rect.width() * 0.14)..=(rect.center().x + rect.width() * 0.14),
                rule_y,
                Stroke::new(1.0_f32, Color32::from_white_alpha(90)),
            );
        }
    }
    // spine shadow
    let spine_w = (rect.width() * 0.035).max(3.0);
    painter.rect_filled(
        egui::Rect::from_min_size(rect.min, vec2(spine_w, rect.height())),
        CornerRadius {
            nw: 3,
            sw: 3,
            ne: 0,
            se: 0,
        },
        Color32::from_black_alpha(42),
    );
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    if selected {
        painter.rect_stroke(
            rect.expand(3.0),
            4.0,
            Stroke::new(2.0_f32, p.accent_strong),
            egui::StrokeKind::Outside,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A tiny circular avatar (initials) for the cast list and inspector.
pub(super) fn avatar(ui: &mut Ui, name: &str, color: Option<Color32>, side: f32, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let bg = color.unwrap_or(p.bg_active);
    ui.painter().circle_filled(rect.center(), side / 2.0, bg);
    let fg = if color.is_some() { paper() } else { p.muted };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        techne_core::scriptorium::sheet::initials(name),
        kit::medium((side * 0.36).max(10.0)),
        fg,
    );
}

/// A compact icon + label keycap hint line (bottom of a tool).
pub(super) fn hints(ui: &mut Ui, items: &[(&str, &str)], p: Palette) {
    let mut job = egui::text::LayoutJob::default();
    for (i, (key, label)) in items.iter().enumerate() {
        if i > 0 {
            job.append(
                "   ·   ",
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::proportional(10.5),
                    color: p.faint,
                    ..Default::default()
                },
            );
        }
        job.append(
            key,
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::monospace(10.0),
                color: p.muted,
                ..Default::default()
            },
        );
        job.append(
            &format!(" {label}"),
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(10.5),
                color: p.faint,
                ..Default::default()
            },
        );
    }
    ui.add(egui::Label::new(job).wrap());
}

/// A dashed empty-state box with one phrase and one optional action. The
/// caller passes a closure that draws the action (e.g. a primary button).
pub(super) fn empty_state(
    ui: &mut Ui,
    glyph: &str,
    title: &str,
    body: &str,
    p: Palette,
    action: impl FnOnce(&mut Ui),
) {
    ui.add_space(22.0);
    ui.vertical_centered(|ui| {
        ui.label(kit::icon(glyph, 26.0).color(p.faint));
        ui.add_space(8.0);
        ui.label(RichText::new(title).font(kit::serif(20.0)).color(p.text));
        if !body.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(body).size(12.5).color(p.muted));
        }
        ui.add_space(12.0);
        action(ui);
    });
    ui.add_space(18.0);
}

/// The little save indicator used by every tool ("salvo" / "escrevendo…").
pub(super) fn save_state(ui: &mut Ui, dirty: bool, p: Palette) {
    let (label, color) = if dirty {
        ("escrevendo…", p.muted)
    } else {
        ("salvo", p.faint)
    };
    ui.label(RichText::new(label).size(11.0).color(color));
}
