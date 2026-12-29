//! Visão e referências: direção visual, paleta de cores, cartões de moodboard
//! (filmes, ShotDeck, luz, cor, lente) e links.

use super::widgets as w;
use crate::film_mode::{ConfirmAction, FilmMode, FilmOut, Section};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette};
use crate::vault::Vault;
use ateliet_core::film::{self, FilmProject, LookCard};
use eframe::egui::{self, FontId, RichText, Sense, Stroke};

impl FilmMode {
    pub(super) fn lookbook_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let n_cards = proj.look.cards.len();
        let subtitle = if proj.look.cards.is_empty() && proj.look.direction.trim().is_empty() {
            "defina a direção visual antes de gravar: uma frase de intenção, as cores do filme e referências que a equipe entende de primeira.".to_string()
        } else {
            format!(
                "{} cartão(ões) · {} cor(es) na paleta · a mesma visão para toda a equipe",
                n_cards,
                proj.look.palette.len()
            )
        };
        w::section_header(
            ui,
            Section::Lookbook.kicker(),
            "referências",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "nova referência", p).clicked() {
                    let id = proj.add_card();
                    self.selected_card = Some(id);
                }
            },
        );

        // direção visual (sempre editável, como uma prancha de tratamento)
        egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(20, 16)).show(ui, |ui| {
            w::micro(ui, "direção visual", p);
            ui.add_space(4.0);
            let empty_dir = proj.look.direction.trim().is_empty();
            ui.add(egui::TextEdit::multiline(&mut proj.look.direction).hint_text("ex.: azul lavado e concreto; câmera na mão nos exteriores, planos fixos e simétricos nos interiores…").desired_rows(3).frame(egui::Frame::NONE).desired_width(f32::INFINITY).font(w::serif(18.0)).text_color(if empty_dir { p.faint } else { p.text }));
        });

        // paleta
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            w::micro(ui, &format!("paleta · {}", proj.look.palette.len()), p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button_sized(ui, icons::PLUS, "adicionar cor", false, p, 28.0, 14.0)
                    .clicked()
                {
                    self.add_swatch_from_input(proj);
                }
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.new_swatch)
                        .hint_text("#rrggbb")
                        .desired_width(94.0)
                        .margin(egui::Margin::symmetric(7, 4)),
                );
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.add_swatch_from_input(proj);
                }
                if let Some(c) = film::normalize_hex(&self.new_swatch) {
                    let col = w::hex_color(&c, p.accent);
                    let (r, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::hover());
                    ui.painter().rect_filled(r.shrink(2.0), 4.0, col);
                }
            });
        });
        ui.add_space(6.0);
        if proj.look.palette.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "nenhuma cor ainda — escreva um hex (ex.: #1c2a33) e tecle enter.",
                    )
                    .font(FontId::proportional(12.0))
                    .color(p.faint),
                )
                .wrap(),
            );
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                let mut remove: Option<usize> = None;
                for (i, hex) in proj.look.palette.iter().enumerate() {
                    let col = w::hex_color(hex, p.accent);
                    let sw = egui::Frame::new()
                        .fill(p.bg_secondary)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                let (r, resp) =
                                    ui.allocate_exact_size(egui::vec2(112.0, 54.0), Sense::click());
                                ui.painter().rect(
                                    r,
                                    5.0,
                                    col,
                                    Stroke::new(1.0_f32, mix(p.border, p.text, 0.12)),
                                    egui::StrokeKind::Inside,
                                );
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    // remove com confirmação leve via undo
                                    remove = Some(i);
                                }
                                resp.on_hover_text(format!("{hex} · clique para remover"));
                                ui.label(
                                    RichText::new(hex)
                                        .font(FontId::monospace(10.5))
                                        .size(10.5)
                                        .color(p.muted),
                                );
                            });
                        });
                    let _ = sw;
                }
                if let Some(i) = remove {
                    self.push_undo(proj, "remover cor");
                    proj.remove_swatch(i);
                }
            });
        }

        // cartões
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            w::micro(ui, &format!("moodboard · {}", proj.look.cards.len()), p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("clique num cartão para editar")
                        .font(FontId::proportional(10.5))
                        .color(p.faint),
                );
            });
        });
        ui.add_space(8.0);
        if proj.look.cards.is_empty() {
            w::empty_state(ui, icons::PALETTE, "nenhuma referência ainda.", "junte filmes, cenas do ShotDeck, luz, cor e textura em cartões com legenda e fonte — não prints soltos.", p, |ui| {
                if kit::primary_icon(ui, icons::PLUS, "nova referência", p).clicked() {
                    let id = proj.add_card();
                    self.selected_card = Some(id);
                }
            });
            let _ = (vault, out);
            return;
        }
        let cards: Vec<LookCard> = proj.look.cards.clone();
        let cols = if ui.available_width() >= 720.0 { 2 } else { 1 };
        let gap = 12.0;
        let card_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).max(180.0);
        let mut select: Option<String> = None;
        for row in cards.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for card in row {
                    let selected = self.selected_card.as_deref() == Some(card.id.as_str());
                    let resp = look_card(ui, card, card_w, selected, p);
                    if resp.clicked() {
                        select = Some(card.id.clone());
                    }
                }
            });
            ui.add_space(gap);
        }
        if let Some(id) = select {
            self.selected_card = Some(id);
        }
    }

    fn add_swatch_from_input(&mut self, proj: &mut FilmProject) {
        let input = self.new_swatch.trim().to_string();
        if input.is_empty() {
            return;
        }
        match proj.add_swatch(&input) {
            Some(_) => self.new_swatch.clear(),
            None => self.notify(format!("cor inválida ou repetida: {input} (use #rrggbb)")),
        }
    }

    pub(super) fn lookbook_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let Some(id) = self.selected_card.clone() else {
            let mut close = false;
            w::inspector_head(
                ui,
                "referências · inspetor",
                "nenhum cartão selecionado",
                p,
                &mut close,
            );
            if close {
                self.show_inspector = false;
            }
            w::body(ui, "clique num cartão do moodboard para editar legenda, categoria, fonte e imagem do cofre.", p);
            ui.add_space(12.0);
            if kit::primary_icon(ui, icons::PLUS, "nova referência", p).clicked() {
                let new_id = proj.add_card();
                self.selected_card = Some(new_id);
            }
            return;
        };
        let Some(idx) = proj.look.cards.iter().position(|c| c.id == id) else {
            self.selected_card = None;
            return;
        };
        let mut close = false;
        let heading = {
            let c = &proj.look.cards[idx];
            if c.caption.trim().is_empty() {
                "referência".to_string()
            } else {
                super::short(&c.caption, 30)
            }
        };
        w::inspector_head(ui, "referência · lookbook", &heading, p, &mut close);
        if close {
            self.show_inspector = false;
        }
        let mut ask_delete = false;
        let card = &mut proj.look.cards[idx];
        w::field_label(ui, "legenda", p);
        w::textarea(ui, &mut card.caption, "o que essa referência mostra", 2);
        w::field_label(ui, "categoria", p);
        let cats: Vec<String> = film::LOOK_CATEGORIES
            .iter()
            .map(|s| s.to_string())
            .collect();
        w::input_presets(
            ui,
            "look-cat",
            &mut card.category,
            "filme, luz, cor…",
            &cats,
            p,
        );
        w::field_label(ui, "fonte (URL, filme, referência)", p);
        w::input(
            ui,
            &mut card.source,
            "https://shotdeck.com/… ou nome do filme",
        );
        w::open_link_button(ui, &card.source, p, out);
        w::field_label(ui, "imagem do cofre (caminho)", p);
        w::input(ui, &mut card.image, "Referências/foto.jpg");
        w::field_label(ui, "nota", p);
        w::textarea(ui, &mut card.note, "por que importa, o que copiar", 3);
        ui.add_space(12.0);
        if kit::quiet(ui, Some(icons::TRASH_2), "excluir referência", p).clicked() {
            ask_delete = true;
        }
        if ask_delete {
            let name = if card.caption.trim().is_empty() {
                "esta referência".to_string()
            } else {
                format!("\"{}\"", super::short(&card.caption, 40))
            };
            self.ask_confirm(
                ConfirmAction::Card(id.clone()),
                format!("excluir {name}?"),
                "o cartão sai do lookbook. dá para desfazer com ctrl+z.",
            );
        }
    }
}

fn look_card(
    ui: &mut egui::Ui,
    card: &LookCard,
    width: f32,
    selected: bool,
    p: Palette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 152.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if selected {
        p.accent_soft
    } else if resp.hovered() {
        p.bg_hover
    } else {
        p.bg_secondary
    };
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        10.0,
        fill,
        Stroke::new(1.0_f32, if selected { p.accent_strong } else { p.border }),
        egui::StrokeKind::Inside,
    );
    // faixa de categoria (dado, não cromo)
    let cat = film::normalize_hex("000000")
        .map(|_| card.category.trim().to_lowercase())
        .unwrap_or_default();
    let accent = match cat.as_str() {
        "filme" => w::AZUL_SOMBRA,
        "shotdeck" => w::AMEIXA,
        "luz" => w::FERRUGEM,
        "cor" => w::VERDE,
        "lente" => w::ARDOSIA,
        _ => w::AZUL_SOMBRA,
    };
    let stripe = egui::Rect::from_min_size(rect.left_top(), egui::vec2(rect.width(), 3.0));
    painter.rect_filled(stripe, 1.0, mix(p.bg, accent, 0.75));
    let x = rect.left() + 16.0;
    let max_w = rect.width() - 32.0;
    let cat_text = if card.category.trim().is_empty() {
        "referência".to_string()
    } else {
        card.category.trim().to_lowercase()
    };
    painter.text(
        egui::pos2(x, rect.top() + 14.0),
        egui::Align2::LEFT_TOP,
        cat_text,
        kit::medium(10.0),
        p.faint,
    );
    let cap = if card.caption.trim().is_empty() {
        "sem legenda".to_string()
    } else {
        card.caption.trim().replace('\n', " ")
    };
    let cap_color = if card.caption.trim().is_empty() {
        p.faint
    } else {
        p.text
    };
    let mut job = egui::text::LayoutJob::single_section(
        cap,
        egui::TextFormat {
            font_id: w::serif(20.0),
            color: cap_color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    painter.galley(egui::pos2(x, rect.top() + 32.0), g, cap_color);
    // fonte
    let mut y = rect.top() + 76.0;
    if !card.image.trim().is_empty() {
        painter.text(
            egui::pos2(x, y),
            egui::Align2::LEFT_TOP,
            format!("{}  {}", icons::IMAGE, super::short(card.image.trim(), 34)),
            FontId::proportional(10.5),
            p.muted,
        );
        y += 18.0;
    }
    if !card.source.trim().is_empty() {
        let mut job = egui::text::LayoutJob::single_section(
            card.source.trim().to_string(),
            egui::TextFormat {
                font_id: FontId::monospace(10.5),
                color: p.accent_strong,
                ..Default::default()
            },
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
        let g = ui.fonts_mut(|f| f.layout_job(job));
        painter.galley(egui::pos2(x, y), g, p.accent_strong);
    }
    if !card.note.trim().is_empty() {
        let note = card.note.trim().replace('\n', " ");
        let mut job = egui::text::LayoutJob::single_section(
            note,
            egui::TextFormat {
                font_id: FontId::proportional(11.0),
                color: p.muted,
                ..Default::default()
            },
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
        let g = ui.fonts_mut(|f| f.layout_job(job));
        painter.galley(egui::pos2(x, rect.bottom() - 26.0), g, p.muted);
    }
    resp
}
