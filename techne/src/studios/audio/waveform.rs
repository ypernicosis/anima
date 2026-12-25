//! Waveform and colour helpers for the timeline and the mixer.

use eframe::egui::{self, Color32, Rect, Stroke};
use techne_core::daw::Peaks;

pub(super) fn color(hex: &str) -> Color32 {
    let h = hex.trim().trim_start_matches('#');
    if h.len() >= 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    Color32::from_rgb(0x9B, 0xD3, 0xEA)
}

pub(super) fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Draw the min/max envelope of source time `t0..t1` into `rect`.
pub(super) fn draw(
    painter: &egui::Painter,
    rect: Rect,
    peaks: &Peaks,
    t0: f64,
    t1: f64,
    color: Color32,
) {
    if rect.width() < 1.0 || rect.height() < 2.0 || t1 <= t0 {
        return;
    }
    let mid = rect.center().y;
    let half = rect.height() * 0.44;
    let w = rect.width();
    let step = if w > 1800.0 { 2.0 } else { 1.0 };
    let mut x = 0.0f32;
    let stroke = Stroke::new(1.0, color);
    while x < w {
        let a = t0 + (t1 - t0) * (x / w) as f64;
        let b = t0 + (t1 - t0) * (((x + step) / w) as f64);
        let (lo, hi) = peaks.envelope(a, b);
        let y0 = mid - hi.clamp(-1.5, 1.5) * half;
        let y1 = mid - lo.clamp(-1.5, 1.5) * half;
        painter.vline(rect.left() + x, y0..=y1.max(y0 + 0.6), stroke);
        x += step;
    }
}

/// The whole source with a highlighted window (the clip inspector).
pub(super) fn draw_source(
    painter: &egui::Painter,
    rect: Rect,
    peaks: &Peaks,
    color: Color32,
    region: Option<(f64, f64)>,
) {
    if rect.width() < 1.0 || rect.height() < 2.0 {
        return;
    }
    let dur = peaks.duration().max(0.001);
    if let Some((a, b)) = region {
        let x0 = rect.left() + (a / dur).clamp(0.0, 1.0) as f32 * rect.width();
        let x1 = rect.left() + (b / dur).clamp(0.0, 1.0) as f32 * rect.width();
        painter.rect_filled(
            egui::Rect::from_x_y_ranges(x0.min(x1)..=x1.max(x0), rect.y_range()),
            0.0,
            alpha(color, 0.13),
        );
    }
    draw(painter, rect, peaks, 0.0, dur, color);
}

pub(super) fn level_bar(painter: &egui::Painter, rect: Rect, v: f32, color: Color32, bg: Color32) {
    painter.rect_filled(rect, 2.0, bg);
    let w = (rect.width() * v.clamp(0.0, 1.0)).max(0.0);
    if w > 0.5 {
        painter.rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height())),
            2.0,
            color,
        );
    }
}
