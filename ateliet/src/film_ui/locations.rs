//! Locações (location scouting): comparação por avaliação/custo, estado,
//! logística e referências.

use super::widgets as w;
use crate::film_mode::{ConfirmAction, FilmMode, FilmOut, Section};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette};
use crate::vault::Vault;
use ateliet_core::film::{self, FilmProject, LocationSort, LocationStatus};
use eframe::egui::{self, Align2, FontId, RichText, Sense, Stroke};

impl FilmMode {
    pub(super) fn locations_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let approved = proj
            .locations
            .iter()
            .filter(|l| l.status == LocationStatus::Approved)
            .count();
        let subtitle = if proj.locations.is_empty() {
            "compare candidatas por avaliação e custo, anote luz, ruído, energia, estacionamento e alvarás, e escolha o que grava.".to_string()
        } else {
            format!(
                "{} locação(ões) · {} aprovada(s) · ordenadas por {}",
                proj.locations.len(),
                approved,
                self.location_sort.label()
            )
        };
        w::section_header(
            ui,
            Section::Locations.kicker(),
            "locações",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "nova locação", p).clicked() {
                    let id = proj.add_location("Nova locação");
                    self.selected_location = Some(id);
                }
            },
        );
        if proj.locations.is_empty() {
            w::empty_state(ui, icons::MAP_PIN, "nenhuma locação no scouting.", "cadastre a primeira candidata: endereço, contato, custo, janela de luz e o que ela oferece de estrutura.", p, |ui| {
                if kit::primary_icon(ui, icons::PLUS, "nova locação", p).clicked() {
                    let id = proj.add_location("Nova locação");
                    self.selected_location = Some(id);
                }
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            w::micro(ui, "ordenar por", p);
            for sort in LocationSort::ALL {
                if kit::chip(ui, None, sort.label(), self.location_sort == sort, p).clicked() {
                    self.location_sort = sort;
                }
            }
        });
        ui.add_space(10.0);
        let ids: Vec<String> = proj
            .sorted_locations(self.location_sort)
            .into_iter()
            .map(|l| l.id.clone())
            .collect();
        for id in ids {
            let selected = self.selected_location.as_deref() == Some(id.as_str());
            let resp = location_row(ui, proj, &id, selected, p);
            if resp.clicked() {
                self.selected_location = Some(id);
            }
            ui.add_space(6.0);
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "clique numa locação para editar a ficha completa e as referências à direita",
            )
            .font(FontId::proportional(11.0))
            .color(p.faint),
        );
        let _ = out;
    }

    pub(super) fn locations_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let Some(id) = self.selected_location.clone() else {
            let mut close = false;
            w::inspector_head(
                ui,
                "locações · inspetor",
                "nenhuma locação selecionada",
                p,
                &mut close,
            );
            if close {
                self.show_inspector = false;
            }
            w::body(ui, "escolha uma locação na lista para editar contato, custo, alvarás, luz e avaliação.", p);
            ui.add_space(12.0);
            w::hairline(ui, p);
            ui.add_space(10.0);
            self.doc_help_ui(ui, ateliet_core::film::DocKind::Locations, vault, p, out);
            return;
        };
        let Some(idx) = proj.locations.iter().position(|l| l.id == id) else {
            self.selected_location = None;
            return;
        };
        let currency = proj.budget_doc.currency.trim().to_string();
        let mut close = false;
        let name = proj.locations[idx].name.clone();
        w::inspector_head(
            ui,
            "locação · scouting",
            if name.trim().is_empty() {
                "Nova locação"
            } else {
                &name
            },
            p,
            &mut close,
        );
        if close {
            self.show_inspector = false;
        }
        let mut ask_delete = false;
        let mut remove_ref: Option<usize> = None;
        let loc = &mut proj.locations[idx];
        w::field_label(ui, "nome", p);
        w::input(ui, &mut loc.name, "nome da locação");
        w::field_label(ui, "status", p);
        if let Some(i) = kit::segmented(
            ui,
            &[("", "candidata"), ("", "aprovada"), ("", "descartada")],
            LocationStatus::ALL
                .iter()
                .position(|x| *x == loc.status)
                .unwrap_or(0),
            p,
        ) {
            loc.status = LocationStatus::ALL[i];
        }
        w::field_label(ui, "avaliação", p);
        ui.horizontal(|ui| {
            if let Some(r) = w::stars(ui, loc.rating, true, p) {
                loc.rating = r.min(5);
            }
            ui.label(
                RichText::new(format!("{}/5", loc.rating.min(5)))
                    .font(FontId::monospace(10.5))
                    .size(11.0)
                    .color(p.muted),
            );
            if loc.rating > 0 && w::mini_action(ui, icons::X, "limpar", "", p).clicked() {
                loc.rating = 0;
            }
        });
        ui.columns(2, |cols| {
            w::field_label(&mut cols[0], "custo (R$)", p);
            cols[0].add(
                egui::DragValue::new(&mut loc.cost)
                    .range(0.0..=10_000_000.0)
                    .speed(50.0)
                    .custom_formatter(|n, _| format!("R$ {}", fmt_int(n.round() as i64))),
            );
            w::field_label(&mut cols[1], "coordenadas", p);
            w::input(&mut cols[1], &mut loc.coordinates, "-23.55, -46.63");
        });
        w::field_label(ui, "endereço", p);
        w::input(ui, &mut loc.address, "rua, número, bairro, cidade");
        w::field_label(ui, "contato", p);
        w::input(ui, &mut loc.contact, "nome, telefone, e-mail");
        ui.columns(2, |cols| {
            w::field_label(&mut cols[0], "permissões / alvarás", p);
            w::input(&mut cols[0], &mut loc.permits, "o que precisa");
            w::field_label(&mut cols[1], "estacionamento", p);
            w::input(&mut cols[1], &mut loc.parking, "vagas, distância");
            w::field_label(&mut cols[0], "energia", p);
            w::input(&mut cols[0], &mut loc.power, "tomadas, gerador");
            w::field_label(&mut cols[1], "janela de luz / sol", p);
            w::input(&mut cols[1], &mut loc.light_window, "7h–9h nascente");
        });
        w::field_label(ui, "ruído", p);
        w::input(ui, &mut loc.noise, "trânsito, vizinhos, hora de pico");
        w::field_label(ui, "acessibilidade", p);
        w::input(ui, &mut loc.accessibility, "rampa, escadas, banheiro");
        w::field_label(ui, "notas", p);
        w::textarea(
            ui,
            &mut loc.notes,
            "impressões do scouting, ideias de cena",
            3,
        );
        ui.add_space(10.0);
        w::hairline(ui, p);
        ui.add_space(8.0);
        w::micro(ui, &format!("referências · {}", loc.refs.len()), p);
        ui.add_space(4.0);
        for (i, rf) in loc.refs.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(rf)
                            .font(FontId::proportional(11.5))
                            .color(p.text),
                    )
                    .truncate(),
                );
                w::open_link_button(ui, rf, p, out);
                if kit::icon_button_sized(ui, icons::X, "remover referência", false, p, 26.0, 12.0)
                    .clicked()
                {
                    remove_ref = Some(i);
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add_space(0.0);
            let field_w = (ui.available_width() - 36.0).max(90.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.new_reference)
                    .hint_text("URL ou caminho no cofre")
                    .desired_width(field_w)
                    .margin(egui::Margin::symmetric(8, 5)),
            );
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if kit::icon_button_sized(
                ui,
                icons::PLUS,
                "adicionar referência",
                false,
                p,
                28.0,
                14.0,
            )
            .clicked()
                || enter
            {
                let r = self.new_reference.trim().to_string();
                if !r.is_empty() {
                    loc.refs.push(r);
                }
                self.new_reference.clear();
            }
        });
        if let Some(i) = remove_ref {
            if i < loc.refs.len() {
                loc.refs.remove(i);
            }
        }
        ui.add_space(10.0);
        w::hairline(ui, p);
        ui.add_space(8.0);
        w::micro(ui, "acordo de locação", p);
        ui.add_space(4.0);
        w::field_label(ui, "proprietário / responsável", p);
        w::input(ui, &mut loc.agreement.owner, "quem assina pelo imóvel");
        ui.columns(2, |cols| {
            w::field_label(&mut cols[0], "início do uso", p);
            w::input(&mut cols[0], &mut loc.agreement.start_date, "AAAA-MM-DD");
            w::field_label(&mut cols[1], "fim do uso", p);
            w::input(&mut cols[1], &mut loc.agreement.end_date, "AAAA-MM-DD");
            w::field_label(&mut cols[0], "horários", p);
            w::input(&mut cols[0], &mut loc.agreement.hours, "7h–19h, preparação inclusa");
            w::field_label(&mut cols[1], "valor", p);
            cols[1].add(
                egui::DragValue::new(&mut loc.agreement.fee)
                    .range(0.0..=1_000_000_000.0)
                    .speed(10.0)
                    .custom_formatter(|n, _| film::money_label(&currency, n)),
            );
            w::field_label(&mut cols[0], "caução", p);
            cols[0].add(
                egui::DragValue::new(&mut loc.agreement.deposit)
                    .range(0.0..=1_000_000_000.0)
                    .speed(10.0)
                    .custom_formatter(|n, _| film::money_label(&currency, n)),
            );
            w::field_label(&mut cols[1], "sinalização / nome no filme", p);
            w::input(&mut cols[1], &mut loc.agreement.signage, "pode aparecer?");
        });
        w::field_label(ui, "áreas permitidas", p);
        w::input(ui, &mut loc.agreement.areas, "cozinha, sala, jardim…");
        w::field_label(ui, "restrições", p);
        w::input(ui, &mut loc.agreement.restrictions, "quartos proibidos, horário de silêncio…");
        w::field_label(ui, "seguro", p);
        w::input(ui, &mut loc.agreement.insurance, "apólice / responsável");
        w::field_label(ui, "restauração / danos", p);
        w::input(ui, &mut loc.agreement.restoration, "como devolver o espaço");
        w::field_label(ui, "termos especiais", p);
        w::textarea(
            ui,
            &mut loc.agreement.terms,
            "vazio = texto padrão do acordo; escreva aqui exceções",
            3,
        );
        ui.add_space(4.0);
        ui.checkbox(
            &mut loc.agreement.signed,
            RichText::new("acordo assinado").color(p.text),
        );
        if loc.agreement.signed {
            w::field_label(ui, "data da assinatura", p);
            w::input(ui, &mut loc.agreement.signed_date, "AAAA-MM-DD");
        }
        ui.add_space(12.0);
        if kit::quiet(ui, Some(icons::TRASH_2), "excluir locação", p).clicked() {
            ask_delete = true;
        }
        if ask_delete {
            let name = loc.name.clone();
            self.ask_confirm(
                ConfirmAction::Location(id.clone()),
                format!("excluir a locação {}?", super::short(&name, 40)),
                "a locação sai do scouting; os planos que citam o nome continuam iguais.",
            );
        }
        ui.add_space(14.0);
        w::hairline(ui, p);
        ui.add_space(10.0);
        self.doc_help_ui(ui, ateliet_core::film::DocKind::Locations, vault, p, out);
    }
}

fn location_row(
    ui: &mut egui::Ui,
    proj: &FilmProject,
    id: &str,
    selected: bool,
    p: Palette,
) -> egui::Response {
    let Some(loc) = proj.location(id) else {
        return ui.allocate_response(egui::vec2(1.0, 1.0), Sense::hover());
    };
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 70.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if selected {
        p.accent_soft
    } else if resp.is_pointer_button_down_on() {
        p.bg_active
    } else if resp.hovered() {
        p.bg_hover
    } else {
        p.bg_secondary
    };
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        8.0,
        fill,
        Stroke::new(1.0_f32, if selected { p.accent_strong } else { p.border }),
        egui::StrokeKind::Inside,
    );
    // selo de status à esquerda
    let sc = match loc.status {
        LocationStatus::Candidate => w::AZUL_SOMBRA,
        LocationStatus::Approved => w::VERDE,
        LocationStatus::Rejected => w::ARDOSIA,
    };
    let stripe = egui::Rect::from_min_size(
        rect.left_top() + egui::vec2(0.0, 8.0),
        egui::vec2(3.0, rect.height() - 16.0),
    );
    painter.rect_filled(stripe, 2.0, mix(p.bg, sc, 0.8));
    let x = rect.left() + 16.0;
    let name = if loc.name.trim().is_empty() {
        "sem nome"
    } else {
        loc.name.trim()
    };
    let color = if loc.name.trim().is_empty() {
        p.faint
    } else {
        p.text
    };
    let text_w = (rect.width() - 190.0).max(80.0);
    let max_w = text_w;
    let mut job = egui::text::LayoutJob::single_section(
        name.to_string(),
        egui::TextFormat {
            font_id: kit::medium(14.0),
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    painter.galley(egui::pos2(x, rect.top() + 9.0), g, color);
    // segunda linha: endereço + status
    let mut sub: Vec<String> = vec![loc.status.label().to_string()];
    if !loc.address.trim().is_empty() {
        sub.push(loc.address.trim().to_string());
    }
    if !loc.light_window.trim().is_empty() {
        sub.push(format!("luz: {}", loc.light_window.trim()));
    }
    if !loc.noise.trim().is_empty() {
        sub.push(format!("ruído: {}", loc.noise.trim()));
    }
    let sub_text = sub.join("  ·  ");
    let mut job = egui::text::LayoutJob::single_section(
        sub_text,
        egui::TextFormat {
            font_id: FontId::proportional(11.5),
            color: p.muted,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    painter.galley(egui::pos2(x, rect.top() + 29.0), g, p.muted);
    // terceira linha: specs curtas
    let mut specs: Vec<String> = Vec::new();
    if !loc.permits.trim().is_empty() {
        specs.push(format!("alvará: {}", loc.permits.trim()));
    }
    if !loc.parking.trim().is_empty() {
        specs.push(format!("estacionamento: {}", loc.parking.trim()));
    }
    if !loc.power.trim().is_empty() {
        specs.push(format!("energia: {}", loc.power.trim()));
    }
    if !loc.accessibility.trim().is_empty() {
        specs.push(format!("acessibilidade: {}", loc.accessibility.trim()));
    }
    if loc.refs.len() > 0 {
        specs.push(format!("{} referência(s)", loc.refs.len()));
    }
    let specs_text = if specs.is_empty() {
        "sem logística anotada ainda".to_string()
    } else {
        specs.join("  ·  ")
    };
    let mut job = egui::text::LayoutJob::single_section(
        specs_text,
        egui::TextFormat {
            font_id: FontId::proportional(10.5),
            color: p.faint,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(text_w);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    painter.galley(egui::pos2(x, rect.top() + 47.0), g, p.faint);
    // direita: estrelas + custo
    let right = rect.right() - 14.0;
    let cost = if loc.cost > 0.0 {
        format!("R$ {}", fmt_int(loc.cost.round() as i64))
    } else {
        "sem custo".into()
    };
    painter.text(
        egui::pos2(right, rect.top() + 20.0),
        Align2::RIGHT_CENTER,
        cost,
        FontId::monospace(10.5),
        p.text,
    );
    for i in 0..5u8 {
        let on = i < loc.rating.min(5);
        let sx = right - 70.0 + i as f32 * 13.0;
        painter.text(
            egui::pos2(sx, rect.top() + 42.0),
            Align2::CENTER_CENTER,
            icons::STAR,
            kit::icon_font(11.5),
            if on { p.accent_strong } else { p.faint },
        );
    }
    resp
}

fn fmt_int(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}
