//! The colour picker and the palette grid, drawn in the app's own visual
//! language instead of egui's default widgets: a hue ring around a
//! saturation/value triangle, the hex value and the colours a storyboard keeps.

use crate::kit;
use crate::theme::{mix, Palette};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Vec2};
use egui::epaint::{Hsva, HsvaGamma, Mesh};

/// The width of the picker's body, shared by its sections.
pub const WIDTH: f32 = 286.0;
/// Palette columns; 36 colours fall in four neat rows.
const COLS: usize = 9;
const SWATCH: f32 = 26.0;
const GAP: f32 = 6.0;

pub fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

pub fn color(hex: &str) -> Color32 {
    let c = techne_core::board::tile::parse_color(hex);
    Color32::from_rgb(c[0], c[1], c[2])
}

/// A small label above a group in the popup.
fn label(ui: &mut egui::Ui, text: &str, p: Palette) {
    ui.label(RichText::new(text).font(kit::medium(10.0)).color(p.faint));
}

// ── the picker itself ─────────────────────────────────────────────────────

/// Header (preview + hex) and the wheel. Returns true when the colour
/// changed. `hsv` keeps the hue when the colour is grey, so the ring does not
/// jump while the triangle is dragged.
pub fn picker(ui: &mut egui::Ui, hsv: &mut Hsva, p: Palette) -> bool {
    // Edição em gama (o que se vê), estado em HSV linear (o que se guarda).
    let mut g = HsvaGamma::from(*hsv);
    let mut changed = false;
    let color = Color32::from(g);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 4.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        if ui.is_rect_visible(rect) {
            ui.painter().rect(rect, 8.0, color, Stroke::new(1.0_f32, Color32::from_black_alpha(30)), StrokeKind::Inside);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            label(ui, "HEX", p);
            changed |= hex_field(ui, &mut g, color, p);
        });
    });
    ui.add_space(10.0);
    changed |= wheel_field(ui, &mut g, p);
    if changed {
        *hsv = Hsva::from(g);
    }
    changed
}

/// The wheel: a hue ring around a triangle of white, the hue and black.
/// Clicking the ring picks the hue; inside the triangle picks saturation and
/// value. Dragging works on both.
fn wheel_field(ui: &mut egui::Ui, hsv: &mut HsvaGamma, p: Palette) -> bool {
    let side = ui.available_width().clamp(180.0, 300.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
    let center = rect.center();
    let r_out = side * 0.5 - 1.0;
    let ring = (side * 0.075).clamp(16.0, 23.0);
    let r_in = (r_out - ring).max(40.0);
    let r_tri = (r_in - 4.0).max(30.0);
    let white = egui::pos2(center.x - 0.90 * r_tri, center.y - 0.36 * r_tri);
    let hue_at = egui::pos2(center.x + 0.93 * r_tri, center.y - 0.17 * r_tri);
    let black = egui::pos2(center.x - 0.02 * r_tri, center.y + 0.98 * r_tri);
    let hue_color = Color32::from(HsvaGamma { h: hsv.h, s: 1.0, v: 1.0, a: 1.0 });
    let before = (hsv.h, hsv.s, hsv.v);

    // Which part of the wheel the pointer grabbed, kept while it is dragged
    // even if the pointer leaves the circle.
    let drag_id = resp.id.with("wheel-drag");
    let mut drag = ui.data(|d| d.get_temp::<u8>(drag_id)).unwrap_or(0);
    let pointer = ui.input(|i| i.pointer.interact_pos());
    if ui.input(|i| i.pointer.primary_pressed()) && resp.hovered() {
        drag = match pointer {
            Some(at) if inside_triangle(at, white, hue_at, black) => 2,
            Some(at) if in_ring(at, center, r_in, r_out) => 1,
            _ => 0,
        };
        ui.data_mut(|d| d.insert_temp(drag_id, drag));
    }
    if let Some(at) = pointer {
        if drag == 1 {
            let v = at - center;
            let mut t = (-v.y).atan2(v.x) / std::f32::consts::TAU;
            if t < 0.0 {
                t += 1.0;
            }
            hsv.h = t;
        } else if drag == 2 {
            let (mut a, mut b, mut c) = barycentric(at, white, hue_at, black);
            if a < 0.0 || b < 0.0 || c < 0.0 {
                a = a.max(0.0);
                b = b.max(0.0);
                c = c.max(0.0);
                let sum = a + b + c;
                if sum > 0.0 {
                    a /= sum;
                    b /= sum;
                    c /= sum;
                }
            }
            let mixed = triangle_color(a, b, c, hue_color);
            let mut g = HsvaGamma::from(mixed);
            g.h = hsv.h;
            *hsv = g;
        }
    }
    if ui.input(|i| i.pointer.any_released()) {
        ui.data_mut(|d| d.insert_temp(drag_id, 0u8));
    }
    if resp.hovered() {
        if let Some(at) = pointer {
            if inside_triangle(at, white, hue_at, black) || in_ring(at, center, r_in, r_out) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        // A warm plate inside the ring: the white corner of the triangle
        // would otherwise disappear into the white popup.
        let plate = if p.dark { mix(p.bg, Color32::from_rgb(0x3a, 0x38, 0x34), 0.55) } else { mix(p.bg, Color32::from_rgb(0xe2, 0xde, 0xd6), 0.75) };
        painter.circle_filled(center, r_in, plate);

        // Hue ring: a strip of small quads with a colour per angle.
        const SEG: usize = 360;
        let mut mesh = Mesh::default();
        for i in 0..=SEG {
            let t = i as f32 / SEG as f32;
            let ang = t * std::f32::consts::TAU;
            let dir = egui::vec2(ang.cos(), -ang.sin());
            let c = Color32::from(HsvaGamma { h: t % 1.0, s: 1.0, v: 1.0, a: 1.0 });
            mesh.colored_vertex(center + dir * r_in, c);
            mesh.colored_vertex(center + dir * r_out, c);
            if i < SEG {
                let i = (i * 2) as u32;
                mesh.add_triangle(i, i + 2, i + 1);
                mesh.add_triangle(i + 1, i + 2, i + 3);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
        painter.circle_stroke(center, r_out, Stroke::new(1.0_f32, p.border_strong));
        painter.circle_stroke(center, r_in, Stroke::new(1.0_f32, p.border_strong));

        // The colour triangle. Its three corners are the whole set of
        // colours for this hue: white, the hue itself, and black.
        let mut tri = Mesh::default();
        tri.colored_vertex(white, Color32::WHITE);
        tri.colored_vertex(hue_at, hue_color);
        tri.colored_vertex(black, Color32::BLACK);
        tri.add_triangle(0, 1, 2);
        painter.add(egui::Shape::mesh(tri));
        painter.add(egui::Shape::closed_line(vec![white, hue_at, black], Stroke::new(3.0_f32, Color32::from_black_alpha(10))));
        painter.add(egui::Shape::closed_line(vec![white, hue_at, black], Stroke::new(1.0_f32, Color32::from_black_alpha(45))));

        // The knobs: one on the hue ring, one inside the triangle.
        let ang = hsv.h * std::f32::consts::TAU;
        let knob = center + egui::vec2(ang.cos(), -ang.sin()) * ((r_in + r_out) * 0.5);
        painter.circle_filled(knob, 8.0, Color32::from_black_alpha(38));
        painter.circle(knob, 6.5, Color32::WHITE, Stroke::new(2.0_f32, Color32::from_black_alpha(170)));

        let a = hsv.v * (1.0 - hsv.s);
        let b = hsv.v * hsv.s;
        let c = 1.0 - hsv.v;
        let at = egui::pos2(a * white.x + b * hue_at.x + c * black.x, a * white.y + b * hue_at.y + c * black.y);
        let picked = Color32::from(*hsv);
        painter.circle_filled(at, 8.0, Color32::from_black_alpha(42));
        painter.circle_stroke(at, 7.0, Stroke::new(1.0_f32, Color32::from_black_alpha(150)));
        painter.circle(at, 5.5, picked, Stroke::new(2.0_f32, Color32::WHITE));
    }

    before != (hsv.h, hsv.s, hsv.v)
}

fn in_ring(at: egui::Pos2, center: egui::Pos2, r_in: f32, r_out: f32) -> bool {
    let d = at.distance(center);
    d >= r_in - 6.0 && d <= r_out + 6.0
}

fn inside_triangle(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> bool {
    let (x, y, z) = barycentric(p, a, b, c);
    x >= -0.002 && y >= -0.002 && z >= -0.002
}

fn barycentric(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> (f32, f32, f32) {
    let den = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if den.abs() < 0.0001 {
        return (0.0, 0.0, 1.0);
    }
    let x = ((b.y - c.y) * (p.x - c.x) + (c.x - b.x) * (p.y - c.y)) / den;
    let y = ((c.y - a.y) * (p.x - c.x) + (a.x - c.x) * (p.y - c.y)) / den;
    (x, y, 1.0 - x - y)
}

fn triangle_color(a: f32, b: f32, _c: f32, hue: Color32) -> Color32 {
    let white = 255.0 * a;
    let r = white + hue.r() as f32 * b;
    let g = white + hue.g() as f32 * b;
    let bl = white + hue.b() as f32 * b;
    Color32::from_rgb(r.round().clamp(0.0, 255.0) as u8, g.round().clamp(0.0, 255.0) as u8, bl.round().clamp(0.0, 255.0) as u8)
}

fn hex_field(ui: &mut egui::Ui, hsv: &mut HsvaGamma, color: Color32, p: Palette) -> bool {
    let id = ui.scope_id().with("hex-field");
    let current = hex(color);
    let focused = ui.memory(|m| m.has_focus(id));
    let mut buf = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| current.clone());
    if !focused {
        buf = current.clone();
    }
    let resp = ui.add(
        egui::TextEdit::singleline(&mut buf)
            .id(id)
            .font(egui::FontId::monospace(12.5))
            .desired_width(ui.available_width())
            .char_limit(7)
            .margin(egui::Margin::symmetric(8, 5))
            .background_color(p.bg_secondary)
            .text_color(p.text),
    );
    let mut changed = false;
    if resp.changed() {
        if let Some([r, g, b]) = techne_core::moodboard::parse_hex(buf.trim()) {
            *hsv = HsvaGamma::from(Color32::from_rgb(r, g, b));
            changed = true;
        }
    }
    ui.data_mut(|d| d.insert_temp(id, buf));
    changed
}

// ── recent colours and the board's palette ────────────────────────────────

fn dot(ui: &mut egui::Ui, hex: &str, current: Color32, p: Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let c = color(hex);
    if ui.is_rect_visible(rect) {
        let at = rect.center();
        ui.painter().circle(at, 8.0, c, Stroke::new(1.0_f32, Color32::from_black_alpha(30)));
        if c == current {
            ui.painter().circle_stroke(at, 10.5, Stroke::new(1.5_f32, p.text));
        } else if resp.hovered() {
            ui.painter().circle_stroke(at, 10.0, Stroke::new(1.0_f32, p.border_strong));
        }
    }
    resp
}

/// The last colours used, newest first. Returns the one clicked.
pub fn recent(ui: &mut egui::Ui, colors: &[String], current: Color32, p: Palette) -> Option<String> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
        for h in colors.iter().take(10) {
            let r = dot(ui, h, current, p);
            if r.clicked() {
                picked = Some(h.clone());
            }
            r.on_hover_text(h);
        }
    });
    picked
}

pub struct GridReply {
    pub picked: Option<String>,
    pub removed: Option<String>,
}

/// All the colours of the storyboard. A click picks one, the right button
/// takes it out of the palette.
pub fn palette_grid(ui: &mut egui::Ui, colors: &[String], current: Color32, p: Palette) -> GridReply {
    let mut out = GridReply { picked: None, removed: None };
    for chunk in colors.chunks(COLS) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            for h in chunk {
                let c = color(h);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
                if ui.is_rect_visible(rect) {
                    ui.painter().rect_filled(rect, 6.0, c);
                    ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.0_f32, Color32::from_black_alpha(26)), StrokeKind::Inside);
                    if c == current {
                        ui.painter().rect_stroke(rect.expand(1.0), 7.0, Stroke::new(1.5_f32, p.text), StrokeKind::Inside);
                    } else if resp.hovered() {
                        ui.painter().rect_stroke(rect.expand(1.0), 7.0, Stroke::new(1.0_f32, p.border_strong), StrokeKind::Inside);
                    }
                }
                if resp.clicked() {
                    out.picked = Some(h.clone());
                } else if resp.secondary_clicked() {
                    out.removed = Some(h.clone());
                }
                resp.on_hover_text(format!("{h}  ·  botão direito remove"));
            }
        });
    }
    out
}

/// The "Paleta · 36" heading with the add and restore buttons on the right.
pub fn palette_header(ui: &mut egui::Ui, count: usize, p: Palette) -> (bool, bool) {
    let mut add = false;
    let mut reset = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Paleta  ·  {count}")).font(kit::medium(10.0)).color(p.faint));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::icon_button_sized(ui, crate::icons::ROTATE_CCW, "Restaurar as 36 cores originais", false, p, 22.0, 12.0).clicked() {
                reset = true;
            }
            if kit::icon_button_sized(ui, crate::icons::PLUS, "Guardar a cor atual na paleta", false, p, 22.0, 12.0).clicked() {
                add = true;
            }
        });
    });
    (add, reset)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> egui::Pos2 {
        egui::pos2(x, y)
    }

    #[test]
    fn barycentric_coordinates_hit_each_vertex() {
        let (a, b, c) = (at(10.0, 20.0), at(90.0, 10.0), at(40.0, 90.0));
        let (wa, wb, wc) = barycentric(a, a, b, c);
        assert!((wa - 1.0).abs() < 0.0001 && wb.abs() < 0.0001 && wc.abs() < 0.0001);
        let (wa, wb, wc) = barycentric(b, a, b, c);
        assert!(wa.abs() < 0.0001 && (wb - 1.0).abs() < 0.0001 && wc.abs() < 0.0001);
        let (wa, wb, wc) = barycentric(c, a, b, c);
        assert!(wa.abs() < 0.0001 && wb.abs() < 0.0001 && (wc - 1.0).abs() < 0.0001);
    }

    #[test]
    fn the_triangle_has_an_inside_and_an_outside() {
        let (a, b, c) = (at(0.0, 0.0), at(100.0, 0.0), at(0.0, 100.0));
        assert!(inside_triangle(at(10.0, 10.0), a, b, c));
        assert!(!inside_triangle(at(80.0, 80.0), a, b, c));
    }

    #[test]
    fn the_triangle_corners_are_white_hue_and_black() {
        let hue = Color32::from_rgb(0xc0, 0x39, 0x2b);
        assert_eq!(triangle_color(1.0, 0.0, 0.0, hue), Color32::WHITE);
        assert_eq!(triangle_color(0.0, 1.0, 0.0, hue), hue);
        assert_eq!(triangle_color(0.0, 0.0, 1.0, hue), Color32::BLACK);
    }
}
