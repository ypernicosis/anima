//! The tracker's small drawing language: rings, heatmaps, chips and the
//! date labels. Icons come from the app's Lucide subset; no emoji.

use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette, UI, UI_SMALL};
use ateliet_core::datefmt::{self, Locale};
use ateliet_core::tracker::model::{fmt_number, week_start};
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, RichText, Sense, Stroke, Ui};

/// Habits choose an icon by a stable name (`livro`, `agua`…) so the note is
/// readable and the UI can change its icon set without breaking the data.
pub const HABIT_ICONS: &[(&str, &str, &str)] = &[
    ("alvo", "Alvo", icons::TARGET),
    ("livro", "Leitura", icons::BOOK_OPEN),
    ("agua", "Água", icons::DROPLET),
    ("caminhada", "Caminhada", icons::ROUTE),
    ("corrida", "Corrida", icons::ZAP),
    ("meditacao", "Meditação", icons::SPROUT),
    ("estudo", "Estudo", icons::GRADUATION_CAP),
    ("escrita", "Escrita", icons::PEN_LINE),
    ("musica", "Música", icons::MUSIC),
    ("sono", "Sono", icons::MOON),
    ("forca", "Força", icons::SHIELD),
    ("saude", "Saúde", icons::HEART),
    ("alimentacao", "Alimentação", icons::WHEAT),
    ("foco", "Foco", icons::FOCUS),
    ("tempo", "Tempo", icons::CLOCK),
    ("casa", "Casa", icons::HOUSE),
    ("social", "Pessoas", icons::USERS),
    ("mente", "Mente", icons::LIGHTBULB),
    ("natureza", "Natureza", icons::TREES),
    ("arte", "Arte", icons::PALETTE),
];

pub fn habit_icon(key: &str) -> &'static str {
    let key = ateliet_core::tracker::model::normalize(key);
    HABIT_ICONS.iter().find(|(k, _, _)| *k == key).map(|(_, _, g)| *g).unwrap_or(icons::CIRCLE_DOT)
}

/// The icons a project can wear. The note stores the semantic key, so the
/// glyph set can change without touching the vault.
pub const PROJECT_ICONS: &[(&str, &str, &str)] = &[
    ("musica", "Música", icons::MUSIC),
    ("jogo", "Jogo", icons::PUZZLE),
    ("eletronica", "Eletrônica", icons::COMPONENT),
    ("escrita", "Escrita", icons::PEN_LINE),
    ("software", "Software", icons::CODE),
    ("pesquisa", "Pesquisa", icons::SEARCH),
    ("arte", "Arte", icons::PALETTE),
    ("video", "Vídeo", icons::FILM),
    ("curso", "Curso", icons::GRADUATION_CAP),
    ("negocio", "Negócio", icons::LANDMARK),
    ("casa", "Pessoal", icons::HOUSE),
    ("alvo", "Outro", icons::TARGET),
];

pub fn project_icon(key: &str) -> &'static str {
    let key = ateliet_core::tracker::model::normalize(key);
    PROJECT_ICONS.iter().find(|(k, _, _)| *k == key).map(|(_, _, g)| *g).unwrap_or(icons::TARGET)
}

pub fn color(hex: &str, fallback: Color32) -> Color32 {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (u8::from_str_radix(&h[0..2], 16), u8::from_str_radix(&h[2..4], 16), u8::from_str_radix(&h[4..6], 16)) {
            return Color32::from_rgb(r, g, b);
        }
    }
    fallback
}

pub fn tone(c: Color32, p: Palette, amount: f32) -> Color32 {
    mix(p.bg, c, amount.clamp(0.0, 1.0))
}

pub fn date_long(d: NaiveDate, locale: &Locale) -> String {
    let wd = locale.weekdays[d.weekday().num_days_from_sunday() as usize];
    format!("{}, {} de {} de {}", wd, d.day(), locale.months[d.month0() as usize], d.year())
}

pub fn date_medium(d: NaiveDate, locale: &Locale) -> String {
    format!("{} de {}", d.day(), locale.months[d.month0() as usize])
}

pub fn date_short(d: NaiveDate) -> String {
    d.format("%d/%m").to_string()
}

pub fn relative(d: NaiveDate, today: NaiveDate) -> String {
    match (d - today).num_days() {
        0 => "hoje".into(),
        1 => "amanhã".into(),
        -1 => "ontem".into(),
        n if n > 1 && n <= 7 => format!("em {n} dias"),
        n if n < -1 && n >= -30 => format!("há {} dias", -n),
        _ => date_short(d),
    }
}

pub fn weekday_name(w: Weekday, locale: &Locale) -> &'static str {
    locale.weekdays_short[w.num_days_from_sunday() as usize]
}

/// A progress ring. `frac` is 0…1; the label sits in the middle.
pub fn ring(ui: &mut Ui, size: f32, frac: f32, thickness: f32, c: Color32, track: Color32, label: &str, sub: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    let r = size / 2.0 - thickness;
    painter.circle_stroke(rect.center(), r, Stroke::new(thickness, track));
    let frac = frac.clamp(0.0, 1.0);
    if frac > 0.001 {
        if frac >= 0.999 {
            painter.circle_stroke(rect.center(), r, Stroke::new(thickness, c));
        } else {
            let steps = (48.0 * frac).max(8.0) as usize;
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * (i as f32 / steps as f32);
                pts.push(rect.center() + egui::vec2(a.cos(), a.sin()) * r);
            }
            painter.add(egui::Shape::line(pts, Stroke::new(thickness, c)));
        }
    }
    if !label.is_empty() {
        painter.text(rect.center() + egui::vec2(0.0, -if sub.is_empty() { 0.0 } else { size * 0.07 }), Align2::CENTER_CENTER, label, kit::bold(size * 0.28), c);
    }
    if !sub.is_empty() {
        painter.text(rect.center() + egui::vec2(0.0, size * 0.16), Align2::CENTER_CENTER, sub, FontId::proportional((size * 0.085).max(9.0)), ui.visuals().weak_text_color());
    }
}

pub fn chip(ui: &mut Ui, text: &str, selected: bool, p: Palette) -> egui::Response {
    let fill = if selected { p.accent_soft } else { p.bg_secondary };
    let border = if selected { p.accent_strong } else { p.border };
    let text_color = if selected { p.text } else { p.muted };
    ui.add(
        egui::Button::new(RichText::new(text).font(kit::medium(UI_SMALL)).color(text_color))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, border))
            .corner_radius(20.0)
            .min_size(egui::vec2(0.0, 24.0)),
    )
}

pub fn icon_chip(ui: &mut Ui, glyph: &str, text: &str, selected: bool, p: Palette) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(glyph, 0.0, egui::TextFormat { font_id: kit::icon_font(13.0), color: if selected { p.text } else { p.muted }, valign: egui::Align::Center, ..Default::default() });
    job.append(text, 6.0, egui::TextFormat { font_id: kit::medium(UI_SMALL), color: if selected { p.text } else { p.muted }, valign: egui::Align::Center, ..Default::default() });
    let fill = if selected { p.accent_soft } else { p.bg_secondary };
    let border = if selected { p.accent_strong } else { p.border };
    ui.add(egui::Button::new(job).fill(fill).stroke(Stroke::new(1.0_f32, border)).corner_radius(20.0).min_size(egui::vec2(0.0, 27.0)))
}

pub fn tab(ui: &mut Ui, glyph: &str, label: &str, selected: bool, p: Palette) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(glyph, 0.0, egui::TextFormat { font_id: kit::icon_font(14.0), color: if selected { p.text } else { p.muted }, valign: egui::Align::Center, ..Default::default() });
    job.append(label, 7.0, egui::TextFormat { font_id: kit::medium(UI), color: if selected { p.text } else { p.muted }, valign: egui::Align::Center, ..Default::default() });
    let fill = if selected { p.bg_active } else { Color32::TRANSPARENT };
    ui.add(egui::Button::new(job).fill(fill).stroke(Stroke::NONE).min_size(egui::vec2(0.0, 32.0)).corner_radius(7.0))
}

pub fn stat_tile(ui: &mut Ui, glyph: &str, value: &str, label: &str, p: Palette) {
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).inner_margin(egui::Margin::symmetric(14, 12)).show(ui, |ui| {
        ui.set_min_width(132.0);
        ui.horizontal(|ui| {
            ui.label(kit::icon(glyph, 15.0).color(p.accent_strong));
            ui.add_space(2.0);
            ui.label(RichText::new(value).font(kit::bold(20.0)).color(p.text));
        });
        ui.add_space(2.0);
        ui.label(RichText::new(label).font(kit::medium(UI_SMALL)).color(p.muted));
    });
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Heat {
    pub scheduled: bool,
    pub done: bool,
    pub skip: bool,
    pub progress: f32,
    pub future: bool,
}

/// A year-style heatmap of `weeks` columns, Monday first. Returns the clicked
/// day. Hovering a cell shows its date and state.
pub fn heatmap(ui: &mut Ui, end: NaiveDate, weeks: usize, cell: f32, gap: f32, c: Color32, p: Palette, state: impl Fn(NaiveDate) -> Heat, tip: impl Fn(NaiveDate, Heat) -> String) -> Option<NaiveDate> {
    let weeks = weeks.max(1);
    let last_monday = week_start(end);
    let first = last_monday - Duration::days((weeks as i64 - 1) * 7);
    let last = last_monday + Duration::days(6);
    let width = weeks as f32 * (cell + gap) - gap;
    let height = 7.0 * (cell + gap) - gap + 18.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width + 30.0, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let origin = egui::pos2(rect.left() + 30.0, rect.top() + 16.0);
    let label_font = FontId::proportional(9.0);
    // weekday labels on the left
    for (i, name) in ["S", "T", "Q", "Q", "S", "S", "D"].iter().enumerate() {
        if i == 0 || i == 2 || i == 4 {
            painter.text(egui::pos2(rect.left() + 4.0, origin.y + i as f32 * (cell + gap) + cell / 2.0), Align2::LEFT_CENTER, *name, label_font.clone(), p.faint);
        }
    }
    let mut clicked = None;
    for w in 0..weeks {
        // month label when the month changes in this column
        let month_day = first + Duration::days(w as i64 * 7);
        let prev_month_day = month_day - Duration::days(7);
        if w == 0 || month_day.month() != prev_month_day.month() {
            let names = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
            painter.text(egui::pos2(origin.x + w as f32 * (cell + gap), rect.top() + 1.0), Align2::LEFT_TOP, names[month_day.month0() as usize], label_font.clone(), p.faint);
        }
        for row in 0..7 {
            let d = month_day + Duration::days(row as i64);
            let r = egui::Rect::from_min_size(origin + egui::vec2(w as f32 * (cell + gap), row as f32 * (cell + gap)), egui::vec2(cell, cell));
            let st = state(d);
            let fill = if st.future {
                Color32::TRANSPARENT
            } else if st.skip {
                mix(p.bg, c, 0.10)
            } else if st.done {
                c
            } else if st.progress > 0.0 {
                mix(p.bg, c, 0.18 + 0.55 * st.progress)
            } else if st.scheduled {
                p.bg_active
            } else {
                mix(p.bg, p.border, 0.35)
            };
            painter.rect_filled(r, CornerRadius::same(2), fill);
            if st.skip {
                painter.circle_filled(r.center(), 1.5, mix(c, p.muted, 0.5));
            }
            let resp = ui.interact(r.expand(1.0), ui.scope_id().with(("heat", d.num_days_from_ce(), c.to_array())), Sense::click());
            if resp.hovered() {
                painter.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0_f32, p.text), egui::StrokeKind::Inside);
                resp.clone().on_hover_text(tip(d, st));
            }
            if resp.clicked() && !st.future {
                clicked = Some(d);
            }
        }
    }
    let _ = last;
    clicked
}

/// The tiny seven-day strip: one bar per day, filled by the day's progress.
/// Returns the clicked day.
pub fn week_strip(ui: &mut Ui, end: NaiveDate, today: NaiveDate, color: Color32, p: Palette, value: impl Fn(NaiveDate) -> (bool, bool, f32)) -> Option<NaiveDate> {
    let start = week_start(end);
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for i in 0..7 {
            let d = start + Duration::days(i);
            let (done, has, prog) = value(d);
            let (r, resp) = ui.allocate_exact_size(egui::vec2(24.0, 34.0), Sense::click());
            let bg = if d == today { p.bg_active } else if resp.hovered() { p.bg_hover } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(r, 5.0, bg);
            let name = weekday_name(d.weekday(), datefmt::locale("pt"));
            ui.painter().text(egui::pos2(r.center().x, r.top() + 6.0), Align2::CENTER_TOP, name, FontId::proportional(8.5), p.faint);
            let cy = r.top() + 20.0;
            ui.painter().circle_stroke(egui::pos2(r.center().x, cy), 6.0, Stroke::new(1.0_f32, p.border_strong));
            if done {
                ui.painter().circle_filled(egui::pos2(r.center().x, cy), 5.0, color);
            } else if has || prog > 0.0 {
                let frac = prog.clamp(0.0, 1.0);
                let mut pts = Vec::new();
                let steps = (24.0 * frac).max(4.0) as usize;
                for k in 0..=steps {
                    let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * (k as f32 / steps as f32);
                    pts.push(egui::pos2(r.center().x, cy) + egui::vec2(a.cos(), a.sin()) * 5.0);
                }
                if pts.len() > 1 {
                    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.5_f32, color)));
                }
            }
            if resp.clicked() {
                clicked = Some(d);
            }
            let label = format!("{} · {}", d.format("%d/%m"), relative(d, today));
            resp.on_hover_text(label);
        }
    });
    clicked
}

pub fn week_label(d: NaiveDate, locale: &Locale) -> String {
    let start = week_start(d);
    let end = start + Duration::days(6);
    format!("{} – {}", date_medium(start, locale), date_medium(end, locale))
}

pub fn value_label(value: f32, target: f32, unit: &str) -> String {
    let unit = unit.trim();
    if target <= 1.0 && unit.is_empty() {
        return if value >= 1.0 { "feito".into() } else { "pendente".into() };
    }
    let unit = if unit.is_empty() { "" } else { unit };
    format!("{} / {} {}", fmt_number(value), fmt_number(target), unit).trim_end().to_string()
}

pub fn duration_label(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_names_are_stable() {
        assert_eq!(habit_icon("livro"), icons::BOOK_OPEN);
        assert_eq!(habit_icon("Leitura"), icons::CIRCLE_DOT);
        assert_eq!(habit_icon("desconhecido"), icons::CIRCLE_DOT);
    }

    #[test]
    fn colors_parse_and_fall_back() {
        assert_eq!(color("#ff8000", Color32::BLACK), Color32::from_rgb(255, 128, 0));
        assert_eq!(color("nada", Color32::BLACK), Color32::BLACK);
    }

    #[test]
    fn relative_days() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(relative(today, today), "hoje");
        assert_eq!(relative(today + Duration::days(1), today), "amanhã");
        assert_eq!(relative(today - Duration::days(2), today), "há 2 dias");
    }

    #[test]
    fn value_label_is_readable() {
        assert_eq!(value_label(1.0, 1.0, ""), "feito");
        assert_eq!(value_label(0.0, 1.0, ""), "pendente");
        assert_eq!(value_label(12.0, 20.0, "páginas"), "12 / 20 páginas");
        assert_eq!(value_label(0.5, 2.0, "L"), "0.5 / 2 L");
    }
}
