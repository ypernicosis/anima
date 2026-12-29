//! The chrome of a desktop studio: the thin menu line, the tool rail, panel
//! heads and the status bar. The shapes are borrowed from the programs each
//! studio follows (EffectCraft, KiCad, Blender), but the voice is the house's:
//! quiet icons, small caps, hairlines, no heavy toolbars.

use crate::icons;
use crate::kit;
use crate::theme::Palette;
use eframe::egui::{self, Color32, Response, Sense, Ui};

/// A text menu of the top line ("arquivo", "camada", "ver"). Frameless, like
/// the menu bar of a drawing program: the words alone, with a soft hover.
pub fn menu(ui: &mut Ui, label: &str, p: Palette, content: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.bg_stroke = egui::Stroke::NONE;
        }
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.hovered.weak_bg_fill = p.bg_hover;
        w.active.weak_bg_fill = p.bg_active;
        w.open.weak_bg_fill = p.bg_hover;
        ui.menu_button(
            egui::RichText::new(label).size(11.5).color(p.muted),
            content,
        );
    });
}

/// The breadcrumb of a studio: `techne / cinema`. Returns true when the
/// `techne` root is clicked, so the caller can go back to the hub. Long
/// titles are truncated to the available width (with the full path in the
/// tooltip) so the header's actions never get pushed off the sheet.
pub fn breadcrumb(ui: &mut Ui, root: &str, current: &str, p: Palette) -> bool {
    let mut back = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if kit::quiet(ui, Some(icons::CHEVRON_LEFT), root, p).clicked() {
            back = true;
        }
        ui.label(egui::RichText::new("/").size(11.0).color(p.faint));
        let avail = ui.available_width().max(24.0);
        let font = kit::medium(13.5);
        let full_w = ui.fonts_mut(|f| {
            f.layout_no_wrap(current.to_string(), font.clone(), p.text)
                .size()
                .x
        });
        let mut job = egui::text::LayoutJob::single_section(
            current.to_string(),
            egui::TextFormat {
                font_id: font,
                color: p.text,
                ..Default::default()
            },
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(avail);
        let r = ui.add(egui::Label::new(job).selectable(false));
        if full_w > avail {
            let _ = r.on_hover_text(current);
        }
    });
    back
}

/// The door back to the notes, in the same place and voice on the hub and in
/// every studio.
pub fn notes(ui: &mut Ui, p: Palette) -> Response {
    kit::quiet(ui, Some(icons::STICKY_NOTE), "notas", p)
}

/// The door to the ateliet, the companion app on the same vault.
pub fn ateliet(ui: &mut Ui, p: Palette) -> Response {
    kit::quiet(ui, Some(icons::EXTERNAL_LINK), "ateliet", p)
}

/// A vertical strip of tools, the KiCad/Blender rail. Returns the clicked one.
pub fn tool_rail(
    ui: &mut Ui,
    tools: &[(&str, &str)],
    active: Option<usize>,
    p: Palette,
) -> Option<usize> {
    let mut out = None;
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add_space(3.0);
        for (i, (glyph, label)) in tools.iter().enumerate() {
            if kit::icon_button_sized(ui, glyph, label, active == Some(i), p, 32.0, 16.0).clicked()
            {
                out = Some(i);
            }
        }
    });
    out
}

/// The quiet head of a panel: an icon and a tracked small-caps title.
pub fn panel_head(ui: &mut Ui, glyph: Option<&str>, title: &str, p: Palette) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some(g) = glyph {
            ui.label(kit::icon(g, 11.0).color(p.faint));
        }
        let mut job = egui::text::LayoutJob::single_section(
            title.to_uppercase(),
            egui::TextFormat {
                font_id: kit::medium(kit::EYEBROW),
                color: p.muted,
                extra_letter_spacing: kit::EYEBROW_TRACK,
                ..Default::default()
            },
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
        ui.label(job)
    })
    .inner
}

/// A colour swatch the width of a glyph, for layer rows.
pub fn swatch(ui: &mut Ui, color: Color32) -> Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), Sense::hover());
    ui.painter().rect_filled(r.shrink(1.0), 2.0, color);
    resp
}

/// The visibility eye of a layer.
pub fn eye(ui: &mut Ui, on: bool, p: Palette) -> Response {
    kit::icon_button_sized(
        ui,
        if on { icons::EYE } else { icons::EYE_OFF },
        if on { "visível" } else { "oculta" },
        false,
        p,
        28.0,
        13.0,
    )
}

/// The one-line footer of a studio: counters and hints, in quiet monospace.
pub fn status_bar(ui: &mut Ui, left: &str, right: &str, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.top(),
        egui::Stroke::new(1.0_f32, p.border),
    );
    if !left.is_empty() {
        ui.painter().text(
            rect.left_center() + egui::vec2(6.0, 0.0),
            egui::Align2::LEFT_CENTER,
            left,
            egui::FontId::monospace(9.5),
            p.muted,
        );
    }
    if !right.is_empty() {
        ui.painter().text(
            rect.right_center() - egui::vec2(6.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            right,
            egui::FontId::monospace(9.5),
            p.muted,
        );
    }
}

/// The same footer, but the right side is a row of keycaps: the shortcuts
/// that actually work on this screen. `hints` is ordered left to right.
pub fn status_bar_hints(ui: &mut Ui, left: &str, hints: &[(&str, &str)], p: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), Sense::hover());
    let painter = ui.painter();
    painter.hline(
        rect.x_range(),
        rect.top(),
        egui::Stroke::new(1.0_f32, p.border),
    );
    if !left.is_empty() {
        painter.text(
            rect.left_center() + egui::vec2(6.0, 0.0),
            egui::Align2::LEFT_CENTER,
            left,
            egui::FontId::monospace(9.5),
            p.muted,
        );
    }
    let cy = rect.center().y;
    let mut x = rect.right() - 6.0;
    for (key, label) in hints.iter().rev() {
        let lg = painter.layout_no_wrap(
            (*label).to_string(),
            egui::FontId::proportional(9.5),
            p.muted,
        );
        x -= lg.size().x;
        painter.galley(egui::pos2(x, cy - lg.size().y / 2.0), lg, p.muted);
        x -= 5.0;
        let kg = painter.layout_no_wrap((*key).to_string(), egui::FontId::monospace(9.0), p.text);
        let kw = (kg.size().x + 8.0).max(16.0);
        let kr = egui::Rect::from_min_size(egui::pos2(x - kw, cy - 7.0), egui::vec2(kw, 14.0));
        painter.rect_filled(kr, 4.0, p.bg_secondary);
        painter.rect_stroke(
            kr,
            4.0,
            egui::Stroke::new(1.0_f32, p.border_strong),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            egui::pos2(kr.center().x - kg.size().x / 2.0, cy - kg.size().y / 2.0),
            kg,
            p.text,
        );
        x = kr.left() - 10.0;
    }
}

/// The "painéis" menu of the shared studio header: opens and closes the dock
/// panels, switches between workspace presets and restores the default layout
/// (two columns, default height). Returns true when the workspace changed.
pub fn workspace_menu(ui: &mut Ui, p: Palette, ws: &mut crate::studios::dock::Workspace) -> bool {
    use crate::studios::dock::{self, Layout};
    let mut changed = false;
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.bg_stroke = egui::Stroke::NONE;
        }
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.hovered.weak_bg_fill = p.bg_hover;
        w.active.weak_bg_fill = p.bg_active;
        w.open.weak_bg_fill = p.bg_hover;
        let resp = ui.menu_button(kit::icon(icons::LAYOUT_GRID, 14.0).color(p.muted), |ui| {
            ui.set_min_width(220.0);
            kit::eyebrow(ui, "painéis do dock", p);
            ui.add_space(4.0);
            for info in dock::PANELS {
                let open = ws.layout.contains(info.id);
                if kit::menu_check(ui, open, info.title, p) {
                    let did = if open {
                        ws.layout.close(info.id)
                    } else {
                        ws.layout.open(info.id)
                    };
                    if did {
                        changed = true;
                    }
                }
            }
            kit::menu_sep(ui, p);
            if kit::menu_item(ui, icons::LAYOUT_TEMPLATE, "layout padrão", p) {
                let default = Layout::default_for(&dock::PANEL_IDS);
                if ws.layout != default || (ws.height - dock::DEFAULT_HEIGHT).abs() > 0.05 {
                    ws.layout = default;
                    ws.height = dock::DEFAULT_HEIGHT;
                    changed = true;
                }
            }
            if kit::menu_item(ui, icons::LAYOUT_LIST, "todas em abas", p) {
                let tabs = Layout::tabs(&dock::PANEL_IDS);
                if ws.layout != tabs {
                    ws.layout = tabs;
                    changed = true;
                }
            }
            if kit::menu_item(ui, icons::X, "fechar todos os painéis", p) {
                if ws.layout.close_all() {
                    changed = true;
                }
            }
        });
        resp.response
            .on_hover_text("Painéis do dock · arraste as abas para reorganizar ou dividir");
    });
    changed
}
