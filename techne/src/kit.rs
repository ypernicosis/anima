//! The interface's building blocks, so every screen speaks the same visual
//! language: icon buttons, list rows, primary and quiet buttons, section
//! labels, hairlines, toasts.

use crate::icons;
use crate::theme::{mix, Palette, UI, UI_SMALL};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Response, RichText, Sense, Stroke, Ui};

// Gêmeos: techne/src/kit.rs e ateliet/src/kit.rs são cópias — mudou num,
// mude no outro. Alvos de clique (lei 2, Fitts): 32 px no desktop, piso 28
// em trilhos densos; estes pisos não descem.
/// Alvo mínimo de clique (Fitts): 32 px no desktop.
pub const HIT: f32 = 32.0;
/// Piso absoluto de alvo em trilhos densos.
pub const HIT_MIN: f32 = 28.0;
pub const ROW_H: f32 = 32.0;
pub const BTN_H: f32 = 32.0;
pub const CHIP_H: f32 = 30.0;
pub const SEG_H: f32 = 30.0;
pub const MENU_H: f32 = 32.0;
pub const TAB_H: f32 = 40.0;

// Contrato de forma da suíte (lei 16, semelhança): botão — primário,
// secundário e perigo — usa BTN_RADIUS, BTN_ICON e BTN_FONT; chip é
// retângulo arredondado de CHIP_RADIUS, sem fio (nunca pílula); sobretítulo
// usa EYEBROW/EYEBROW_TRACK. Mudou num kit, mude no outro.
pub const BTN_RADIUS: f32 = 7.0;
pub const BTN_ICON: f32 = 14.0;
pub const BTN_FONT: f32 = 13.5; // UI
pub const CHIP_RADIUS: f32 = 7.0;
/// Ícone-botão padrão: HIT/16 (32 px, lei 2). `icon_button_sized` aceita
/// lados menores para barras densas, mas nunca desce abaixo de HIT_MIN.
pub const ICON_BTN: f32 = HIT;
pub const EYEBROW: f32 = 9.5;
pub const EYEBROW_TRACK: f32 = 1.2;

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// An icon as text (for buttons and labels).
pub fn icon(glyph: &str, size: f32) -> RichText {
    RichText::new(glyph).font(icon_font(size))
}

/// A square, frameless icon button: muted at rest, a soft fill on hover,
/// the "selected" fill when active.
pub fn icon_button(ui: &mut Ui, glyph: &str, tip: &str, active: bool, p: Palette) -> Response {
    icon_button_sized(ui, glyph, tip, active, p, ICON_BTN, 16.0)
}

pub fn icon_button_sized(ui: &mut Ui, glyph: &str, tip: &str, active: bool, p: Palette, side: f32, size: f32) -> Response {
    let side = side.max(HIT_MIN);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(side, side), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if active {
            p.accent_soft
        } else if r.is_pointer_button_down_on() {
            p.bg_active
        } else if r.hovered() {
            p.bg_hover
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, 7.0, fill);
        }
        let color = if active {
            p.accent_strong
        } else if r.hovered() || r.is_pointer_button_down_on() {
            p.text
        } else {
            p.muted
        };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, icon_font(size), color);
    }
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if tip.is_empty() { r } else { r.on_hover_text(tip) }
}

/// Gives a filled button real hover/pressed states without changing its shape:
/// the default egui button style is used for the fill, with the explicit
/// `.fill()`/`.stroke()` overrides reserved for static states.
fn filled_button(
    ui: &mut Ui,
    base: Color32,
    hover: Color32,
    active: Color32,
    add: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let r = ui
        .scope(|ui| {
            let visuals = &mut ui.style_mut().visuals;
            visuals.button_frame = true;
            let w = &mut visuals.widgets;
            for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                s.bg_stroke = Stroke::NONE;
                s.weak_bg_fill = base;
                s.bg_fill = base;
                s.expansion = 0.0;
            }
            w.hovered.weak_bg_fill = hover;
            w.hovered.bg_fill = hover;
            w.active.weak_bg_fill = active;
            w.active.bg_fill = active;
            w.open.weak_bg_fill = active;
            w.open.bg_fill = active;
            add(ui)
        })
        .inner;
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// The one strong button of a screen.
pub fn primary(ui: &mut Ui, label: &str, p: Palette) -> Response {
    let hover = mix(p.accent_strong, Color32::WHITE, 0.10);
    let active = mix(p.accent_strong, Color32::BLACK, 0.10);
    filled_button(ui, p.accent_strong, hover, active, |ui| {
        ui.add(
            egui::Button::new(RichText::new(label).font(medium(UI)).color(p.on_accent))
                .corner_radius(BTN_RADIUS)
                .min_size(egui::vec2(0.0, BTN_H)),
        )
    })
}

fn srgb_luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// White or near-black ink for text on `bg`, whichever has more contrast.
fn contrast_text(bg: Color32) -> Color32 {
    let l = srgb_luminance(bg);
    let ink = Color32::from_rgb(0x12, 0x12, 0x12);
    let on_white = 1.05 / (l + 0.05);
    let on_ink = (l + 0.05) / (srgb_luminance(ink) + 0.05);
    if on_white >= on_ink { Color32::WHITE } else { ink }
}

/// A destructive confirmation: error fill, text picked for contrast.
pub fn danger(ui: &mut Ui, label: &str, p: Palette) -> Response {
    let hover = mix(p.error, Color32::BLACK, 0.08);
    let active = mix(p.error, Color32::BLACK, 0.16);
    filled_button(ui, p.error, hover, active, |ui| {
        ui.add(
            egui::Button::new(RichText::new(label).font(medium(UI)).color(contrast_text(p.error)))
                .corner_radius(BTN_RADIUS)
                .min_size(egui::vec2(0.0, BTN_H)),
        )
    })
}

/// A quiet destructive button: error-coloured text and outline, no fill.
pub fn danger_quiet(ui: &mut Ui, label: &str, p: Palette) -> Response {
    let hover_fill = mix(p.bg, p.error, if p.dark { 0.16 } else { 0.08 });
    let active_fill = mix(p.bg, p.error, if p.dark { 0.24 } else { 0.14 });
    let r = ui
        .scope(|ui| {
            let visuals = &mut ui.style_mut().visuals;
            visuals.button_frame = true;
            let w = &mut visuals.widgets;
            for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                s.bg_stroke = Stroke::new(1.0_f32, p.error);
                s.weak_bg_fill = Color32::TRANSPARENT;
                s.bg_fill = Color32::TRANSPARENT;
                s.expansion = 0.0;
            }
            w.hovered.weak_bg_fill = hover_fill;
            w.hovered.bg_fill = hover_fill;
            w.active.weak_bg_fill = active_fill;
            w.active.bg_fill = active_fill;
            w.open.weak_bg_fill = hover_fill;
            w.open.bg_fill = hover_fill;
            ui.add(
                egui::Button::new(RichText::new(label).font(medium(UI)).color(p.error))
                    .corner_radius(BTN_RADIUS)
                    .min_size(egui::vec2(0.0, BTN_H)),
            )
        })
        .inner;
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// A primary button with an icon before the label.
pub fn primary_icon(ui: &mut Ui, glyph: &str, label: &str, p: Palette) -> Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(glyph, 0.0, egui::TextFormat { font_id: icon_font(BTN_ICON), color: p.on_accent, valign: egui::Align::Center, ..Default::default() });
    job.append(label, 8.0, egui::TextFormat { font_id: medium(UI), color: p.on_accent, valign: egui::Align::Center, ..Default::default() });
    let hover = mix(p.accent_strong, Color32::WHITE, 0.10);
    let active = mix(p.accent_strong, Color32::BLACK, 0.10);
    filled_button(ui, p.accent_strong, hover, active, |ui| {
        ui.add(
            egui::Button::new(job)
                .corner_radius(BTN_RADIUS)
                .min_size(egui::vec2(0.0, BTN_H)),
        )
    })
}

/// A secondary button: hairline outline, with an optional icon. Same numbers
/// in both apps: icon BTN_ICON (14), label BTN_FONT (13.5 = UI), radius
/// BTN_RADIUS (7), height BTN_H.
pub fn button(ui: &mut Ui, glyph: Option<&str>, label: &str, p: Palette) -> Response {
    let mut job = egui::text::LayoutJob::default();
    if let Some(g) = glyph {
        job.append(g, 0.0, egui::TextFormat { font_id: icon_font(BTN_ICON), color: p.muted, valign: egui::Align::Center, ..Default::default() });
    }
    job.append(label, if glyph.is_some() { 8.0 } else { 0.0 }, egui::TextFormat { font_id: FontId::proportional(BTN_FONT), color: p.text, valign: egui::Align::Center, ..Default::default() });
    let r = ui.add(egui::Button::new(job).corner_radius(BTN_RADIUS).min_size(egui::vec2(0.0, BTN_H)));
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// A frameless text button (links, "show more"…). It keeps its footprint at
/// rest and grows a soft hover wash when pointed at, without a permanent box.
pub fn quiet(ui: &mut Ui, glyph: Option<&str>, label: &str, p: Palette) -> Response {
    let mut job = egui::text::LayoutJob::default();
    if let Some(g) = glyph {
        job.append(g, 0.0, egui::TextFormat { font_id: icon_font(13.0), color: p.muted, valign: egui::Align::Center, ..Default::default() });
    }
    job.append(label, if glyph.is_some() { 6.0 } else { 0.0 }, egui::TextFormat { font_id: FontId::proportional(UI), color: p.muted, valign: egui::Align::Center, ..Default::default() });
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
            ui.add(
                egui::Button::new(job)
                    .frame_when_inactive(false)
                    .min_size(egui::vec2(0.0, HIT_MIN)),
            )
        })
        .inner;
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// A small label above a group ("Files", "Linked mentions"…).
pub fn section(ui: &mut Ui, title: &str, p: Palette) {
    ui.add_space(4.0);
    ui.label(RichText::new(title).font(medium(UI_SMALL)).color(p.muted));
    ui.add_space(2.0);
}

/// A small caps label, tracked like a printer's eyebrow: the quiet voice of
/// the section titles ("os estúdios", "o pipeline").
pub fn eyebrow(ui: &mut Ui, title: &str, p: Palette) -> Response {
    let mut job = egui::text::LayoutJob::single_section(
        title.to_uppercase(),
        egui::TextFormat { font_id: medium(EYEBROW), color: p.muted, extra_letter_spacing: EYEBROW_TRACK, ..Default::default() },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
    ui.label(job)
}

/// The display serif of the house (Playfair): titles and the wordmark.
pub fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("playfair".into()))
}

pub fn serif_italic(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("playfair-italic".into()))
}

/// A row of underline tabs, the navigation of a studio. The selected tab is
/// ink with the blue hairline of the house beneath it; nothing is filled.
pub fn tabs(ui: &mut Ui, items: &[(&str, &str)], selected: usize, p: Palette) -> Option<usize> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (i, (glyph, label)) in items.iter().enumerate() {
            let on = i == selected;
            let mut job = egui::text::LayoutJob::default();
            if !glyph.is_empty() {
                job.append(
                    glyph,
                    0.0,
                    egui::TextFormat { font_id: icon_font(13.0), color: if on { p.accent_strong } else { p.muted }, valign: egui::Align::Center, ..Default::default() },
                );
            }
            job.append(
                label,
                if glyph.is_empty() { 0.0 } else { 7.0 },
                egui::TextFormat {
                    font_id: if on { medium(12.5) } else { FontId::proportional(12.5) },
                    color: if on { p.text } else { p.muted },
                    valign: egui::Align::Center,
                    ..Default::default()
                },
            );
            let g = ui.fonts_mut(|f| f.layout_job(job));
            let tw = g.size().x.min(ui.available_width() - 24.0).max(1.0);
            let (rect, r) = ui.allocate_exact_size(egui::vec2(tw + 22.0, TAB_H), Sense::click());
            if !ui.is_rect_visible(rect) {
                continue;
            }
            if !on {
                let fill = egui::Rect::from_min_max(rect.min + egui::vec2(0.0, 5.0), rect.max - egui::vec2(0.0, 5.0));
                if r.is_pointer_button_down_on() {
                    ui.painter().rect_filled(fill, 7.0, p.bg_active);
                } else if r.hovered() {
                    ui.painter().rect_filled(fill, 7.0, p.bg_hover);
                }
            }
            let gy = rect.center().y - 2.0;
            ui.painter().galley(egui::pos2(rect.center().x - g.size().x / 2.0, gy - g.size().y / 2.0), g, p.text);
            if on {
                let u = egui::Rect::from_min_size(egui::pos2(rect.center().x - tw / 2.0, rect.bottom() - 2.5), egui::vec2(tw, 2.0));
                ui.painter().rect_filled(u, 1.0, p.accent_strong);
            }
            if r.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if r.clicked() {
                out = Some(i);
            }
        }
    });
    out
}

/// A hairline the width of the page, the quiet division of a section.
pub fn rule(ui: &mut Ui, p: Palette) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, p.border));
}

pub fn hairline(ui: &mut Ui, p: Palette) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, p.border));
}

/// A connected container: one surface around related controls.
pub fn group<R>(ui: &mut Ui, p: Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8.0).inner_margin(egui::Margin::same(12)).show(ui, add).inner
}

/// A completion row: glyph, what finished, and an optional detail.
pub fn done_row(ui: &mut Ui, glyph: &str, title: &str, detail: &str, p: Palette) -> Response {
    egui::Frame::new()
        .fill(p.accent_soft)
        .stroke(Stroke::new(1.0_f32, p.accent_strong))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(icon(glyph, 15.0).color(p.accent_strong));
                ui.label(RichText::new(title).font(medium(UI)).color(p.text));
                if !detail.is_empty() {
                    ui.label(RichText::new(detail).font(FontId::proportional(UI_SMALL)).color(p.muted));
                }
            })
            .response
        })
        .inner
}

/// Clamps a progress fraction to 0..=1; NaN counts as zero.
pub fn clamp_fraction(f: f32) -> f32 {
    if f.is_nan() { 0.0 } else { f.clamp(0.0, 1.0) }
}

/// A thin progress bar with an optional label above it.
pub fn progress(ui: &mut Ui, fraction: f32, label: &str, p: Palette) -> Response {
    let f = clamp_fraction(fraction);
    ui.vertical(|ui| {
        if !label.is_empty() {
            ui.label(RichText::new(label).font(FontId::proportional(UI_SMALL)).color(p.muted));
        }
        let w = ui.available_width();
        let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 4.0), Sense::hover());
        ui.painter().rect_filled(rect, 2.0, p.bg_active);
        if f > 0.0 {
            let fill = egui::Rect::from_min_size(rect.min, egui::vec2(w * f, rect.height()));
            ui.painter().rect_filled(fill, 2.0, p.accent_strong);
        }
        r
    })
    .inner
}

/// One row of a list (file tree, outline, results, menus).
pub struct Row<'a> {
    pub label: &'a str,
    pub icon: Option<&'a str>,
    pub depth: usize,
    pub selected: bool,
    pub dim: bool,
    /// `Some(open)` draws a disclosure chevron.
    pub chevron: Option<bool>,
    pub trailing: Option<String>,
    /// A coloured dot instead of an icon.
    pub dot: Option<Color32>,
    pub height: f32,
    /// Can be dragged (to drop somewhere else).
    pub drag: bool,
}

impl<'a> Row<'a> {
    pub fn new(label: &'a str) -> Row<'a> {
        Row { label, icon: None, depth: 0, selected: false, dim: false, chevron: None, trailing: None, dot: None, height: ROW_H, drag: false }
    }
    pub fn draggable(mut self) -> Self {
        self.drag = true;
        self
    }
    pub fn icon(mut self, g: &'a str) -> Self {
        self.icon = Some(g);
        self
    }
    pub fn depth(mut self, d: usize) -> Self {
        self.depth = d;
        self
    }
    pub fn selected(mut self, s: bool) -> Self {
        self.selected = s;
        self
    }
    pub fn dim(mut self, d: bool) -> Self {
        self.dim = d;
        self
    }
    pub fn chevron(mut self, open: bool) -> Self {
        self.chevron = Some(open);
        self
    }
    pub fn trailing(mut self, t: impl Into<String>) -> Self {
        self.trailing = Some(t.into());
        self
    }
    pub fn dot(mut self, c: Color32) -> Self {
        self.dot = Some(c);
        self
    }

    pub fn show(self, ui: &mut Ui, p: Palette) -> Response {
        let w = ui.available_width();
        let (rect, r) = ui.allocate_exact_size(egui::vec2(w, self.height), if self.drag { Sense::click_and_drag() } else { Sense::click() });
        if !ui.is_rect_visible(rect) {
            return r;
        }
        if r.hovered() && !self.dim {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let painter = ui.painter_at(rect);
        let fill = if self.selected {
            p.bg_active
        } else if r.is_pointer_button_down_on() && !self.dim {
            p.bg_active
        } else if r.hovered() && !self.dim {
            p.bg_hover
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            painter.rect_filled(rect, CornerRadius::same(7), fill);
        }
        let mut x = rect.left() + 9.0 + self.depth as f32 * 14.0;
        let cy = rect.center().y;
        if let Some(open) = self.chevron {
            painter.text(egui::pos2(x + 6.0, cy), Align2::CENTER_CENTER, if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, icon_font(12.0), p.faint);
            x += 16.0;
        }
        if let Some(c) = self.dot {
            painter.circle_filled(egui::pos2(x + 4.0, cy), 3.5, c);
            x += 16.0;
        } else if let Some(g) = self.icon {
            painter.text(egui::pos2(x + 7.0, cy), Align2::CENTER_CENTER, g, icon_font(14.0), if self.selected { p.accent_strong } else { p.muted });
            x += 22.0;
        }
        let mut right = rect.right() - 9.0;
        if let Some(t) = &self.trailing {
            let mut job = egui::text::LayoutJob::single_section(t.clone(), egui::TextFormat { font_id: FontId::proportional(UI_SMALL), color: p.faint, ..Default::default() });
            job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() * 0.5);
            let g = ui.fonts_mut(|f| f.layout_job(job));
            let gw = g.size().x;
            painter.galley(egui::pos2(right - gw, cy - g.size().y / 2.0), g, p.faint);
            right -= gw.max(24.0) + 10.0;
        }
        let color = if self.dim { p.faint } else if self.selected { p.text } else { p.text.gamma_multiply(0.92) };
        let font = if self.selected { medium(UI) } else { FontId::proportional(UI) };
        let galley = painter.layout(self.label.to_string(), font, color, f32::INFINITY);
        let max = (right - x).max(10.0);
        let g = if galley.size().x > max {
            let mut job = egui::text::LayoutJob::single_section(self.label.to_string(), egui::TextFormat { font_id: if self.selected { medium(UI) } else { FontId::proportional(UI) }, color, ..Default::default() });
            job.wrap = egui::text::TextWrapping::truncate_at_width(max);
            ui.fonts_mut(|f| f.layout_job(job))
        } else {
            galley
        };
        painter.galley(egui::pos2(x, cy - g.size().y / 2.0), g, color);
        r
    }
}

/// A text field with a leading icon (search boxes). The frame owns the fill,
/// hairline and focus ring; the inner TextEdit stays frameless so the icon and
/// field line up at the same 32 px height as buttons.
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str, p: Palette) -> Response {
    let field_bg = if p.dark { p.code_bg } else { p.bg_secondary };
    let out = egui::Frame::new()
        .fill(field_bg)
        .corner_radius(7.0)
        .inner_margin(egui::Margin { left: 10, right: 8, top: 0, bottom: 0 })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(icon(icons::SEARCH, 13.0).color(p.faint));
                ui.add(
                    egui::TextEdit::singleline(text)
                        .hint_text(RichText::new(hint).color(p.faint))
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY),
                )
            })
            .inner
        });
    let frame_rect = out.response.rect;
    let resp = out.inner;
    let border = if resp.has_focus() { p.accent_strong } else { p.border_strong };
    // Painted inside the frame so the stroke never adds to the 32 px height.
    ui.painter().rect_stroke(
        frame_rect,
        7.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    resp
}

/// An on/off switch.
pub fn toggle(ui: &mut Ui, on: &mut bool, p: Palette) -> Response {
    // The hit is 40×28; the switch itself is drawn 34×20 in the middle.
    let (rect, mut r) = ui.allocate_exact_size(egui::vec2(40.0, 28.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(r.id, *on, 0.12);
    let track = egui::Rect::from_center_size(rect.center(), egui::vec2(34.0, 20.0));
    let color = if *on { p.accent_strong } else { p.border_strong };
    ui.painter().rect_filled(track, 10.0, color);
    let x = egui::lerp((track.left() + 10.0)..=(track.right() - 10.0), t);
    ui.painter().circle_filled(egui::pos2(x, track.center().y), 8.0, Color32::WHITE);
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// Room kept free for a wide control (a 220 px combo plus its frame).
const SETTING_CONTROL: f32 = 248.0;

/// A settings row: the label, its description right under it, and the control
/// 12 px to the label's right (proximity); a hairline separates one row from the next.
pub fn setting<R>(ui: &mut Ui, label: &str, desc: &str, p: Palette, control: impl FnOnce(&mut Ui) -> R) -> R {
    let mut out = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let w = ui.available_width();
        let reserve = SETTING_CONTROL.min(w * 0.5);
        let label_w = (w - 12.0 - reserve).max(48.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.vertical(|ui| {
                ui.set_max_width(label_w);
                ui.add(egui::Label::new(RichText::new(label).font(medium(UI)).color(p.text)).wrap());
            });
            out = Some(control(ui));
        });
        if !desc.is_empty() {
            ui.scope(|ui| {
                ui.set_max_width(label_w);
                ui.add(egui::Label::new(RichText::new(desc).size(UI_SMALL + 0.5).color(p.faint)).wrap());
            });
        }
    });
    ui.add_space(12.0);
    hairline(ui, p);
    ui.add_space(12.0);
    out.unwrap()
}

/// A veil over the app behind a modal (drawn, not clickable).
pub fn scrim(ctx: &egui::Context, p: Palette) {
    let screen = ctx.input(|i| i.viewport_rect());
    egui::Area::new(egui::Id::unique("modal-scrim")).order(egui::Order::Middle).interactable(false).fixed_pos(screen.min).show(ctx, |ui| {
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(if p.dark { 110 } else { 46 }));
    });
}

/// A segmented control: icon + label pills on a soft track. Returns the
/// index clicked. The 1 px track inset keeps the whole control 32 px tall,
/// matching buttons and fields; the selected pill is a paper tab on the track.
pub fn segmented(ui: &mut Ui, items: &[(&str, &str)], selected: usize, p: Palette) -> Option<usize> {
    let mut out = None;
    egui::Frame::new().fill(p.bg_secondary).corner_radius(8.0).inner_margin(egui::Margin { left: 1, right: 1, top: 0, bottom: 0 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (i, (glyph, label)) in items.iter().enumerate() {
                let on = i == selected;
                let mut job = egui::text::LayoutJob::default();
                if !glyph.is_empty() {
                    job.append(glyph, 0.0, egui::TextFormat { font_id: icon_font(13.0), color: if on { p.text } else { p.muted }, valign: egui::Align::Center, ..Default::default() });
                }
                if !label.is_empty() {
                    job.append(label, if glyph.is_empty() { 0.0 } else { 6.0 }, egui::TextFormat { font_id: if on { medium(12.5) } else { FontId::proportional(12.5) }, color: if on { p.text } else { p.muted }, valign: egui::Align::Center, ..Default::default() });
                }
                let g = ui.fonts_mut(|f| f.layout_job(job));
                let (rect, r) = ui.allocate_exact_size(egui::vec2(g.size().x + 20.0, SEG_H), Sense::click());
                if on {
                    ui.painter().rect(rect, 7.0, p.bg, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                } else if r.is_pointer_button_down_on() {
                    ui.painter().rect_filled(rect, 7.0, p.bg_active);
                } else if r.hovered() {
                    ui.painter().rect_filled(rect, 7.0, p.bg_hover);
                }
                ui.painter().galley(rect.center() - g.size() / 2.0, g, p.text);
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if r.clicked() {
                    out = Some(i);
                }
            }
        });
    });
    out
}

/// The width `segmented` takes for these items.
pub fn segmented_width(ui: &Ui, items: &[(&str, &str)]) -> f32 {
    let mut w = 2.0 + 2.0 * items.len().saturating_sub(1) as f32;
    for (glyph, label) in items {
        w += 20.0 + ui.fonts_mut(|f| {
            let g = if glyph.is_empty() { 0.0 } else { f.layout_no_wrap(glyph.to_string(), icon_font(13.0), Color32::WHITE).size().x };
            let l = if label.is_empty() { 0.0 } else { f.layout_no_wrap(label.to_string(), medium(12.5), Color32::WHITE).size().x };
            g + l + if glyph.is_empty() || label.is_empty() { 0.0 } else { 6.0 }
        });
    }
    w
}

/// The width `chip` takes.
pub fn chip_width(ui: &Ui, glyph: Option<&str>, label: &str) -> f32 {
    let inner = ui.fonts_mut(|f| {
        let g = glyph.map(|g| f.layout_no_wrap(g.to_string(), icon_font(12.5), Color32::WHITE).size().x).unwrap_or(0.0);
        let l = if label.is_empty() { 0.0 } else { f.layout_no_wrap(label.to_string(), FontId::proportional(12.5), Color32::WHITE).size().x };
        g + l + if glyph.is_some() && !label.is_empty() { 6.0 } else { 0.0 }
    });
    inner.min(260.0) + 20.0
}

/// The width `primary_icon` takes.
pub fn primary_icon_width(ui: &Ui, glyph: &str, label: &str) -> f32 {
    let inner = ui.fonts_mut(|f| f.layout_no_wrap(glyph.to_string(), icon_font(14.0), Color32::WHITE).size().x + 8.0 + f.layout_no_wrap(label.to_string(), medium(UI), Color32::WHITE).size().x);
    inner + 2.0 * ui.spacing().button_padding.x
}

/// A filter chip with an optional icon (pickers, filters): a rounded rectangle
/// (CHIP_RADIUS, never a pill), fixed CHIP_H, text 12.5. One rule in both apps:
/// active = accent_soft with no stroke; pressed = accent_soft; hover =
/// bg_hover; rest = transparent. PointingHand on hover.
pub fn chip(ui: &mut Ui, glyph: Option<&str>, label: &str, active: bool, p: Palette) -> Response {
    let mut job = egui::text::LayoutJob::default();
    let fg = if active { p.accent_strong } else { p.muted };
    if let Some(g) = glyph {
        job.append(g, 0.0, egui::TextFormat { font_id: icon_font(12.5), color: fg, valign: egui::Align::Center, ..Default::default() });
    }
    if !label.is_empty() {
        job.append(label, if glyph.is_some() { 6.0 } else { 0.0 }, egui::TextFormat { font_id: FontId::proportional(12.5), color: if active { p.accent_strong } else { p.text }, valign: egui::Align::Center, ..Default::default() });
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(260.0);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, r) = ui.allocate_exact_size(egui::vec2(g.size().x + 20.0, CHIP_H), Sense::click());
    let fill = if active {
        p.accent_soft
    } else if r.is_pointer_button_down_on() {
        p.accent_soft
    } else if r.hovered() {
        p.bg_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(rect, CHIP_RADIUS, fill, Stroke::NONE, egui::StrokeKind::Inside);
    ui.painter().galley(egui::pos2(rect.left() + 10.0, rect.center().y - g.size().y / 2.0), g, p.text);
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// A context-menu entry: icon, label, optional shortcut on the right.
/// Closes the menu when clicked.
pub fn menu_item(ui: &mut Ui, glyph: &str, label: &str, p: Palette) -> bool {
    menu_entry(ui, glyph, label, "", true, false, p)
}

/// A destructive entry (shown in the error colour).
pub fn menu_danger(ui: &mut Ui, glyph: &str, label: &str, p: Palette) -> bool {
    menu_entry(ui, glyph, label, "", true, true, p)
}

pub fn menu_entry(ui: &mut Ui, glyph: &str, label: &str, keys: &str, enabled: bool, danger: bool, p: Palette) -> bool {
    let need = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), FontId::proportional(UI), p.text).size().x + if keys.is_empty() { 0.0 } else { f.layout_no_wrap(keys.to_string(), FontId::proportional(UI_SMALL), p.faint).size().x + 24.0 }) + 52.0;
    let w = need.max(220.0).max(ui.min_rect().width());
    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, MENU_H), if enabled { Sense::click() } else { Sense::hover() });
    let rect = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right().max(ui.min_rect().right()), rect.bottom()));
    if enabled {
        if r.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, 6.0, p.bg_active);
        } else if r.hovered() {
            ui.painter().rect_filled(rect, 6.0, p.bg_hover);
        }
        if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    let fg = if !enabled { p.faint } else if danger { p.error } else { p.text };
    let cy = rect.center().y;
    if !glyph.is_empty() {
        ui.painter().text(egui::pos2(rect.left() + 15.0, cy), Align2::CENTER_CENTER, glyph, icon_font(14.0), if danger && enabled { p.error } else if enabled { p.muted } else { p.faint });
    }
    ui.painter().text(egui::pos2(rect.left() + 32.0, cy), Align2::LEFT_CENTER, label, FontId::proportional(UI), fg);
    if !keys.is_empty() {
        ui.painter().text(egui::pos2(rect.right() - 10.0, cy), Align2::RIGHT_CENTER, keys, FontId::proportional(UI_SMALL), p.faint);
    }
    let clicked = enabled && r.clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// A context-menu entry with a check mark when on.
pub fn menu_check(ui: &mut Ui, on: bool, label: &str, p: Palette) -> bool {
    menu_entry(ui, if on { icons::CHECK } else { "" }, label, "", true, false, p)
}

/// A thin line between groups of a menu.
pub fn menu_sep(ui: &mut Ui, p: Palette) {
    ui.add_space(3.0);
    let w = ui.min_rect().width().max(220.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), Sense::hover());
    ui.painter().hline(rect.x_range().shrink(6.0), rect.center().y, Stroke::new(1.0_f32, p.border));
    ui.add_space(3.0);
}

/// Ctrl/Cmd+Enter this frame, even when a text field already used the Enter.
pub fn cmd_enter(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.raw.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. } if modifiers.command)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ratio(a: Color32, b: Color32) -> f32 {
        let (x, y) = (srgb_luminance(a), srgb_luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn clamp_fraction_stays_in_range() {
        assert_eq!(clamp_fraction(-0.5), 0.0);
        assert_eq!(clamp_fraction(0.0), 0.0);
        assert_eq!(clamp_fraction(0.5), 0.5);
        assert_eq!(clamp_fraction(1.0), 1.0);
        assert_eq!(clamp_fraction(1.5), 1.0);
        assert_eq!(clamp_fraction(f32::NAN), 0.0);
        assert_eq!(clamp_fraction(f32::INFINITY), 1.0);
        assert_eq!(clamp_fraction(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn contrast_text_reads_on_light_and_dark_error() {
        let light_error = Color32::from_rgb(0xd9, 0x3f, 0x3f);
        let dark_error = Color32::from_rgb(0xf2, 0x6d, 0x6d);
        assert_eq!(contrast_text(light_error), Color32::WHITE);
        let on_dark = contrast_text(dark_error);
        assert_ne!(on_dark, Color32::WHITE);
        assert!(ratio(light_error, Color32::WHITE) >= 4.4);
        assert!(ratio(dark_error, on_dark) >= 4.5);
        let ink = Color32::from_rgb(0x12, 0x12, 0x12);
        for bg in [Color32::WHITE, Color32::BLACK, Color32::from_rgb(0x80, 0x80, 0x80)] {
            let fg = contrast_text(bg);
            assert!(ratio(bg, fg) >= ratio(bg, Color32::WHITE));
            assert!(ratio(bg, fg) >= ratio(bg, ink));
        }
    }

    #[test]
    fn targets_respect_the_floor() {
        assert!(HIT >= 32.0);
        assert!(HIT_MIN >= 28.0 && HIT >= HIT_MIN);
        assert!(BTN_H >= HIT);
        assert!(ROW_H >= HIT);
        assert!(MENU_H >= HIT);
        assert!(TAB_H >= HIT);
        assert!(CHIP_H >= HIT_MIN);
        assert!(SEG_H >= HIT_MIN);
    }

    #[test]
    fn tokens_de_forma_batem_com_o_contrato() {
        assert_eq!(BTN_RADIUS, 7.0);
        assert_eq!(BTN_ICON, 14.0);
        assert_eq!(BTN_FONT, UI);
        assert_eq!(CHIP_RADIUS, 7.0);
        assert!(CHIP_RADIUS * 2.0 < CHIP_H, "chip é retângulo arredondado, nunca pílula");
        assert_eq!(ICON_BTN, HIT);
        assert!(BTN_H >= HIT && CHIP_H >= HIT_MIN);
    }

    #[test]
    fn primitives_allocate_at_least_the_floor() {
        let p = crate::theme::Palette::new(&crate::config::Appearance::default());
        egui::__run_test_ui(|ui| {
            let r = icon_button(ui, "x", "fechar", false, p);
            assert!(r.rect.width() >= HIT && r.rect.height() >= HIT);
            let r = icon_button_sized(ui, "x", "", false, p, 18.0, 11.0);
            assert!(r.rect.width() >= HIT_MIN && r.rect.height() >= HIT_MIN);
            let mut on = false;
            let t = toggle(ui, &mut on, p);
            assert!(t.rect.width() >= 40.0 && t.rect.height() >= HIT_MIN);
            let c = chip(ui, None, "chip", false, p);
            assert!(c.rect.height() >= CHIP_H);
            let row = Row::new("linha").show(ui, p);
            assert!(row.rect.height() >= ROW_H);
        });
    }
}
