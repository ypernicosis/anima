//! Peças visuais do modo Filme: tipografia editorial, chips, estrelas, barras
//! e campos. Usa só a paleta do Ateliet e os ícones Lucide embutidos.

use crate::film_mode::FilmOut;
use crate::icons;
use crate::kit;
use crate::theme::{mix, veil, Palette};
use ateliet_core::film::hex_rgb;
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Response, RichText, Sense, Stroke, Ui,
};

/// Gradiente linear desenhado como malha de vértices coloridos.
/// `stops` são pares (posição 0..1, cor) em ordem; `horizontal` escolhe o eixo.
pub fn gradient(ui: &Ui, rect: egui::Rect, stops: &[(f32, Color32)], horizontal: bool) {
    if stops.len() < 2 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for (t, color) in stops {
        let t = t.clamp(0.0, 1.0);
        let (a, b) = if horizontal {
            (
                egui::pos2(rect.left() + rect.width() * t, rect.top()),
                egui::pos2(rect.left() + rect.width() * t, rect.bottom()),
            )
        } else {
            (
                egui::pos2(rect.left(), rect.top() + rect.height() * t),
                egui::pos2(rect.right(), rect.top() + rect.height() * t),
            )
        };
        mesh.vertices.push(egui::epaint::Vertex {
            pos: a,
            uv: egui::epaint::WHITE_UV,
            color: *color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: b,
            uv: egui::epaint::WHITE_UV,
            color: *color,
        });
    }
    for i in 0..stops.len() - 1 {
        let k = (i * 2) as u32;
        mesh.indices
            .extend_from_slice(&[k, k + 2, k + 1, k + 2, k + 3, k + 1]);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Véu do cabeçalho do modo Filme: quase opaco no topo, abre um pouco para o
/// wallpaper na base.
pub fn header_backdrop(ui: &Ui, p: Palette) {
    if !p.wallpaper {
        return;
    }
    let rect = ui.clip_rect();
    gradient(
        ui,
        rect,
        &[
            (0.0, veil(p.bg_secondary, 0.95)),
            (1.0, veil(p.bg_secondary, 0.89)),
        ],
        false,
    );
}

/// Véu do rail esquerdo: quase opaco junto à borda externa/texto e mais aberto
/// para o lado do wallpaper (à direita).
pub fn rail_backdrop(ui: &Ui, p: Palette) {
    if !p.wallpaper {
        return;
    }
    let rect = ui.clip_rect();
    gradient(
        ui,
        rect,
        &[
            (0.0, veil(p.bg_secondary, 0.96)),
            (0.65, veil(p.bg_secondary, 0.93)),
            (1.0, veil(p.bg, 0.90)),
        ],
        true,
    );
}

/// Véu do inspetor direito: mais aberto do lado do wallpaper (esquerda) e
/// quase opaco junto à borda externa.
pub fn inspector_backdrop(ui: &Ui, p: Palette) {
    if !p.wallpaper {
        return;
    }
    let rect = ui.clip_rect();
    gradient(
        ui,
        rect,
        &[
            (0.0, veil(p.bg, 0.90)),
            (0.35, veil(p.bg_secondary, 0.93)),
            (1.0, veil(p.bg_secondary, 0.96)),
        ],
        true,
    );
}

/// Véu da área central: base discreta sobre o wallpaper e faixa de gradiente
/// mais forte atrás do cabeçalho/títulos para leitura segura.
pub fn page_backdrop(ui: &Ui, p: Palette) {
    if !p.wallpaper {
        return;
    }
    let rect = ui.clip_rect();
    ui.painter().rect_filled(rect, 0.0, veil(p.bg, 0.84));
    let band = rect.height().min(260.0);
    if band > 1.0 {
        let top = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), band));
        gradient(
            ui,
            top,
            &[
                (0.0, veil(p.bg, 0.60)),
                (0.55, veil(p.bg, 0.22)),
                (1.0, veil(p.bg, 0.0)),
            ],
            false,
        );
    }
}

/// Quantas colunas o checklist de pré-produção usa: no máximo 2, para os
/// cartões nunca virarem tiras estreitas.
pub fn checklist_cols(avail: f32) -> usize {
    if avail >= 520.0 { 2 } else { 1 }
}

/// Quantas colunas a pasta de produção usa: 2 só quando há largura de sobra.
pub fn binder_cols(avail: f32) -> usize {
    if avail >= 560.0 { 2 } else { 1 }
}

/// Largura de uma célula de grade que caiba exatamente em `avail`, descontando
/// os espaçamentos `gap` entre colunas.
pub fn grid_cell_width(avail: f32, cols: usize, gap: f32) -> f32 {
    let cols = cols.max(1) as f32;
    ((avail - gap * (cols - 1.0)) / cols).max(0.0)
}

/// Largura útil dentro de um cartão com margem horizontal `margin_x` e fio de
/// 1 px em cada lado.
pub fn card_inner_width(card_w: f32, margin_x: f32) -> f32 {
    (card_w - margin_x * 2.0 - 2.0).max(0.0)
}

pub const FERRUGEM: Color32 = Color32::from_rgb(0xB4, 0x7C, 0x53);
pub const ARDOSIA: Color32 = Color32::from_rgb(0x57, 0x56, 0x6F);
pub const VERDE: Color32 = Color32::from_rgb(0x3C, 0x7F, 0x5E);
pub const AMEIXA: Color32 = Color32::from_rgb(0x79, 0x22, 0x4D);
pub const AZUL_SOMBRA: Color32 = Color32::from_rgb(0x4F, 0x5F, 0x8C);
pub const MANTEIGA: Color32 = Color32::from_rgb(0xFA, 0xE3, 0x9F);

pub fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("garamond-italic".into()))
}

pub fn tone(c: Color32, p: Palette, amount: f32) -> Color32 {
    mix(p.bg, c, amount.clamp(0.0, 1.0))
}

pub fn hex_color(hex: &str, fallback: Color32) -> Color32 {
    match hex_rgb(hex) {
        Some([r, g, b]) => Color32::from_rgb(r, g, b),
        None => fallback,
    }
}

pub fn micro(ui: &mut Ui, text: &str, p: Palette) {
    ui.label(RichText::new(text).font(kit::medium(10.5)).color(p.faint));
}

pub fn body(ui: &mut Ui, text: &str, p: Palette) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(FontId::proportional(13.0))
                .color(p.muted),
        )
        .wrap(),
    );
}

pub fn hairline(ui: &mut Ui, p: Palette) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, p.border));
}

/// Cabeçalho editorial de uma seção: sobretítulo, título em serifa itálica,
/// descrição curta e ação principal à direita (empilha em telas estreitas).
pub fn section_header(
    ui: &mut Ui,
    kicker: &str,
    title: &str,
    subtitle: &str,
    p: Palette,
    action: impl FnOnce(&mut Ui),
) {
    ui.add_space(2.0);
    micro(ui, kicker, p);
    ui.add_space(4.0);
    let width = ui.available_width();
    if width >= 600.0 {
        ui.horizontal(|ui| {
            let action_w = 190.0f32.min(width * 0.32);
            ui.vertical(|ui| {
                ui.set_max_width((width - action_w - 16.0).max(120.0));
                ui.add(
                    egui::Label::new(RichText::new(title).font(serif(38.0)).color(p.text)).wrap(),
                );
                ui.add_space(2.0);
                if !subtitle.is_empty() {
                    body(ui, subtitle, p);
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                action(ui);
            });
        });
    } else {
        ui.add(egui::Label::new(RichText::new(title).font(serif(32.0)).color(p.text)).wrap());
        ui.add_space(2.0);
        if !subtitle.is_empty() {
            body(ui, subtitle, p);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| action(ui));
    }
    ui.add_space(14.0);
}

/// Padrão de halftone discreto (6%) no canto de estados vazios.
pub fn halftone(ui: &mut Ui, rect: egui::Rect, p: Palette) {
    let painter = ui.painter_at(rect);
    let step = 9.0;
    let cols = 14;
    let rows = 7;
    let origin = egui::pos2(rect.right() - cols as f32 * step - 10.0, rect.top() + 12.0);
    for j in 0..rows {
        for i in 0..cols {
            let fade = 1.0 - (i as f32 / cols as f32) * 0.7 - (j as f32 / rows as f32) * 0.5;
            if fade > 0.05 {
                let a = 0.075 * fade.clamp(0.0, 1.0);
                let pos = origin + egui::vec2(i as f32 * step, j as f32 * step);
                painter.circle_filled(pos, 1.2, crate::theme::veil(p.text, a));
            }
        }
    }
}

/// Estado vazio: uma frase, um apoio e uma única ação.
pub fn empty_state(
    ui: &mut Ui,
    glyph: &str,
    title: &str,
    body_text: &str,
    p: Palette,
    action: impl FnOnce(&mut Ui),
) {
    let frame = egui::Frame::new()
        .fill(p.bg_secondary)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(24, 26));
    let resp = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        halftone(ui, ui.max_rect().expand2(egui::vec2(0.0, 0.0)), p);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 21.0, p.accent_soft);
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                glyph,
                kit::icon_font(19.0),
                p.accent_strong,
            );
            ui.add_space(8.0);
            ui.label(RichText::new(title).font(serif(26.0)).color(p.text));
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(body_text)
                        .font(FontId::proportional(13.0))
                        .color(p.muted),
                )
                .wrap(),
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let w = ui.available_width();
                ui.add_space((w / 2.0 - 70.0).max(0.0));
                action(ui);
            });
        });
    });
    let _ = resp;
}

/// Chip/badge informativo não interativo (sempre com texto, nunca só cor).
pub fn badge(ui: &mut Ui, text: &str, color: Color32, p: Palette) {
    let font = kit::medium(10.5);
    let g = ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), font.clone(), p.text));
    let w = g.size().x + if text.is_empty() { 10.0 } else { 22.0 };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 21.0), Sense::hover());
    let fill = tone(color, p, 0.14);
    ui.painter().rect_filled(rect, 6.0, fill);
    ui.painter()
        .circle_filled(egui::pos2(rect.left() + 9.0, rect.center().y), 2.6, color);
    ui.painter().galley(
        egui::pos2(rect.left() + 15.0, rect.center().y - g.size().y / 2.0),
        g,
        p.text,
    );
}

pub fn dot(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 3.0, color);
}

/// Estrelas 0..=5; devolve a nova nota quando clicadas.
pub fn stars(ui: &mut Ui, value: u8, interactive: bool, p: Palette) -> Option<u8> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        for i in 0..5u8 {
            let on = i < value;
            let color = if on { p.accent_strong } else { p.faint };
            let resp = if interactive {
                let (rect, r) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::click());
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    icons::STAR,
                    kit::icon_font(15.0),
                    if on || r.hovered() {
                        p.accent_strong
                    } else {
                        color
                    },
                );
                Some(r)
            } else {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 18.0), Sense::hover());
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    icons::STAR,
                    kit::icon_font(13.0),
                    color,
                );
                None
            };
            if let Some(r) = resp {
                if r.clicked() {
                    let next = i + 1;
                    out = Some(if value == next { 0 } else { next });
                }
            }
        }
    });
    out
}

pub fn bar(ui: &mut Ui, frac: f32, color: Color32, p: Palette, height: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, height), Sense::hover());
    ui.painter().rect_filled(rect, height / 2.0, p.bg_active);
    let f = if frac.is_finite() {
        frac.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if f > 0.001 {
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(w * f, height));
        ui.painter().rect_filled(fill, height / 2.0, color);
    }
}

pub fn field_label(ui: &mut Ui, text: &str, p: Palette) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).font(kit::medium(10.5)).color(p.faint));
    ui.add_space(2.0);
}

pub fn input(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(8, 5)),
    )
}

pub fn textarea(ui: &mut Ui, value: &mut String, hint: &str, rows: usize) -> Response {
    ui.add(
        egui::TextEdit::multiline(value)
            .hint_text(hint)
            .desired_rows(rows)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(8, 6)),
    )
}

/// Campo de texto com menu de sugestões (tipo de plano, movimento, locação…).
pub fn input_presets(
    ui: &mut Ui,
    id: &str,
    value: &mut String,
    hint: &str,
    presets: &[String],
    p: Palette,
) -> Response {
    let mut changed = false;
    let r = ui.horizontal(|ui| {
        let w = (ui.available_width() - 30.0).max(80.0);
        let resp = ui.add(
            egui::TextEdit::singleline(value)
                .hint_text(hint)
                .desired_width(w)
                .margin(egui::Margin::symmetric(8, 5)),
        );
        changed |= resp.changed();
        let menu = ui.add(
            egui::Button::new(kit::icon(icons::CHEVRON_DOWN, 12.0).color(p.muted))
                .frame(false)
                .min_size(egui::vec2(24.0, 28.0)),
        );
        egui::Popup::from_toggle_button_response(&menu)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                ui.set_min_width(180.0);
                if presets.is_empty() {
                    ui.label(
                        RichText::new("sem sugestões")
                            .font(FontId::proportional(11.5))
                            .color(p.faint),
                    );
                }
                for preset in presets {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(preset)
                                    .font(FontId::proportional(12.5))
                                    .color(if value == preset {
                                        p.accent_strong
                                    } else {
                                        p.text
                                    }),
                            )
                            .frame(false)
                            .min_size(egui::vec2(200.0, 26.0)),
                        )
                        .clicked()
                    {
                        *value = preset.clone();
                        changed = true;
                    }
                }
            });
        let _ = id;
        resp
    });
    let mut resp = r.inner;
    if changed {
        resp.mark_changed();
    }
    resp
}

pub fn status_color(s: ateliet_core::film::ShotStatus) -> Color32 {
    use ateliet_core::film::ShotStatus::*;
    match s {
        Pending => FERRUGEM,
        Ready => AZUL_SOMBRA,
        Filmed => VERDE,
        Cut => ARDOSIA,
    }
}

pub fn priority_color(pr: ateliet_core::film::Priority) -> Color32 {
    use ateliet_core::film::Priority::*;
    match pr {
        Low => ARDOSIA,
        Normal => AZUL_SOMBRA,
        High => AMEIXA,
    }
}

pub fn day_color(load: &ateliet_core::film::DayLoad) -> Color32 {
    if load.over_ten {
        Color32::from_rgb(0xD9, 0x3F, 0x3F)
    } else if load.over_eight {
        FERRUGEM
    } else {
        AZUL_SOMBRA
    }
}

/// Cartão de superfície (raio 10, fio hairline, sem sombra).
pub fn card<R>(ui: &mut Ui, p: Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(p.bg_secondary)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, add)
        .inner
}

/// Pequeno botão de texto/ação com ícone para linhas e cabeçalhos.
pub fn mini_action(ui: &mut Ui, glyph: &str, label: &str, tip: &str, p: Palette) -> Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        glyph,
        0.0,
        egui::TextFormat {
            font_id: kit::icon_font(12.5),
            color: p.muted,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    if !label.is_empty() {
        job.append(
            label,
            5.0,
            egui::TextFormat {
                font_id: kit::medium(11.5),
                color: p.muted,
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
    }
    let r = ui.add(
        egui::Button::new(job)
            .frame(false)
            .min_size(egui::vec2(0.0, 26.0)),
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if tip.is_empty() {
        r
    } else {
        r.on_hover_text(tip)
    }
}

/// Cabeçalho de painel/inspetor: rótulo micro, título e botão de fechar.
pub fn inspector_head(ui: &mut Ui, kicker: &str, title: &str, p: Palette, close: &mut bool) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            micro(ui, kicker, p);
            ui.add(
                egui::Label::new(RichText::new(title).font(kit::bold(15.0)).color(p.text)).wrap(),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
            if kit::icon_button_sized(ui, icons::X, "Fechar painel", false, p, 28.0, 13.0).clicked()
            {
                *close = true;
            }
        });
    });
    ui.add_space(6.0);
    hairline(ui, p);
    ui.add_space(8.0);
}

/// Endereço/URL só quando começa com http(s); devolve Some para abrir no navegador.
pub fn url_of(text: &str) -> Option<String> {
    let t = text.trim();
    if t.starts_with("http://") || t.starts_with("https://") {
        Some(t.to_string())
    } else {
        None
    }
}

/// Abre um link externo e avisa; também aceita caminho do cofre (não abre).
pub fn open_link_button(ui: &mut Ui, text: &str, p: Palette, out: &mut Vec<FilmOut>) {
    if let Some(url) = url_of(text) {
        if mini_action(ui, icons::EXTERNAL_LINK, "abrir", "abrir no navegador", p).clicked() {
            out.push(FilmOut::OpenUrl(url));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grids_stay_at_two_columns_and_fit_the_width() {
        assert_eq!(checklist_cols(519.0), 1);
        assert_eq!(checklist_cols(520.0), 2);
        assert_eq!(checklist_cols(1040.0), 2);
        assert_eq!(binder_cols(559.0), 1);
        assert_eq!(binder_cols(560.0), 2);
        assert_eq!(binder_cols(1040.0), 2);
        for avail in [280.0, 420.0, 500.0, 520.0, 560.0, 752.0, 1040.0] {
            for cols in [checklist_cols(avail), binder_cols(avail)] {
                assert!((1..=2).contains(&cols));
                let cell = grid_cell_width(avail, cols, 12.0);
                let total = cell * cols as f32 + 12.0 * (cols.saturating_sub(1)) as f32;
                assert!(cell > 0.0);
                assert!(total <= avail + 0.01, "grid overflow: {total} > {avail}");
            }
        }
    }

    #[test]
    fn card_inner_width_discounts_margins_and_stroke() {
        assert!((card_inner_width(352.0, 12.0) - 326.0).abs() < 0.01);
        assert_eq!(card_inner_width(10.0, 12.0), 0.0);
    }
}
