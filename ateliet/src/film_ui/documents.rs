//! Os doze documentos de produção do modo Filme: índice lateral, roteiro,
//! decupagem, orçamento, storyboard importado do Techne, call sheet,
//! equipamentos, elenco e equipe. A lista de planos, locações, referências e
//! cronograma continuam nos módulos próprios; aqui fica a escrita imersiva e
//! o fluxo entre documentos.

use super::widgets as w;
use crate::film_mode::{ConfirmAction, FilmMode, FilmOut, Section, SECTION_GROUPS};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette};
use crate::vault::Vault;
use ateliet_core::film::{
    self, DocKind, EquipmentItem, FilmProject, StoryboardFrame, BUDGET_CATEGORIES,
    EQUIPMENT_CATEGORIES,
};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, TextureHandle, Vec2};
use std::collections::HashMap;

/// Categorias de elementos da decupagem, na ordem em que aparecem na tela.
const BREAKDOWN_CATS: [&str; 10] = [
    "elenco",
    "objetos",
    "figurino",
    "maquiagem/cabelo",
    "extras",
    "stunts",
    "veículos",
    "animais",
    "som",
    "equipamento",
];

/// Tamanhos de plano oferecidos no storyboard (mistura os nomes do vídeo e os
/// do resto do filme; o campo continua sendo texto livre).
const STORYBOARD_SHOTS: [&str; 12] = [
    "wide shot",
    "plano geral",
    "plano americano",
    "plano médio",
    "medium shot",
    "close shot",
    "close-up",
    "close extremo",
    "detalhe",
    "two shot",
    "POV",
    "OTS",
];

/// Texto de apoio de cada documento: para que serve, quem cuida, quando e
/// como se conecta ao próximo. Vem da pesquisa dos documentos de produção.
struct DocGuide {
    purpose: &'static str,
    owner: &'static str,
    when: &'static str,
    flow: &'static str,
    next: &'static str,
}

fn guide(kind: DocKind) -> DocGuide {
    match kind {
        DocKind::Script => DocGuide {
            purpose: "A história em cenas: o que acontece, quem fala e em que ordem. É o documento-fonte: a decupagem, o orçamento e o cronograma saem dele.",
            owner: "direção e roteiro",
            when: "antes de tudo, até travar o roteiro (anote o rascunho/versão)",
            flow: "escreva as cenas com cabeçalho (INT/EXT, local, dia/noite), sinopse e corpo; estime páginas em oitavos.",
            next: "decupagem",
        },
        DocKind::Breakdown => DocGuide {
            purpose: "Transforma cada cena em necessidades: elenco, figurino, objetos, extras, stunts, veículos, animais, som e equipamento. É a ponte entre a história e o custo.",
            owner: "1º AD e produção, com os chefes de departamento",
            when: "logo depois do roteiro travado, antes de orçamento e cronograma",
            flow: "percorra cena a cena; preencha os elementos que a cena pede e marque a cena como concluída.",
            next: "orçamento e cronograma",
        },
        DocKind::Budget => DocGuide {
            purpose: "Top sheet e detalhe: cada linha é quantidade × dias × valor; grupos acima e abaixo da linha, pós e contingência. Compara previsto, gasto real e teto do projeto.",
            owner: "produção / line producer",
            when: "depois da decupagem e do cronograma; atualizado até a gravação",
            flow: "transforme necessidades e diárias em linhas, defina a contingência (10–15%) e acompanhe o gasto real.",
            next: "equipamentos",
        },
        DocKind::Lookbook => DocGuide {
            purpose: "Direção visual: intenção em uma frase, paleta e cartões de referência com fonte. Alinha direção, fotografia, arte e figurino antes de gravar.",
            owner: "direção, fotografia e arte",
            when: "desenvolvimento e pré-produção; revise no tech scout",
            flow: "escreva a direção visual, adicione cores em hex e cartões com legenda, fonte e nota.",
            next: "storyboard",
        },
        DocKind::Storyboard => DocGuide {
            purpose: "O que a câmera vê: quadros desenhados no Techne, com cena, tamanho do plano, descrição, diálogo, câmera e som. Aqui você escreve e organiza; o desenho continua no Techne.",
            owner: "direção e fotografia; desenho no Techne",
            when: "depois da decupagem e do lookbook, junto da lista de planos",
            flow: "desenhe no Techne → importe o .storyboard → escreva cena, tamanho e descrição → leve os quadros para a lista de planos.",
            next: "lista de planos",
        },
        DocKind::Shots => DocGuide {
            purpose: "Lista numerada (1A, 1B…) do que será rodado: cena, tamanho, lente, movimento, tempo, páginas, locação, prioridade e status. É o plano de cobertura da câmera e a base do cronograma.",
            owner: "direção, fotografia e 1º AD",
            when: "depois da decupagem e do storyboard; revisada no tech scout",
            flow: "cadastre os planos por cena, estime minutos e oitavos e distribua nos dias de filmagem.",
            next: "cronograma",
        },
        DocKind::Schedule => DocGuide {
            purpose: "Stripboard: agrupa planos em diárias por locação, dia/noite e elenco, com carga em horas e páginas. Minimiza trocas de locação e respeita a jornada (8 h / 10 h).",
            owner: "1º AD e produção",
            when: "depois de planos e locações; antes dos call sheets",
            flow: "crie diárias, distribua os planos nos dias e acompanhe a carga; cada diária vira um call sheet.",
            next: "call sheet",
        },
        DocKind::CallSheet => DocGuide {
            purpose: "Uma página por diária: chamadas, locação, contatos, clima, hospital/emergência, ordem dos planos, elenco e equipamento. É o documento que todos leem no dia.",
            owner: "2º AD / 1º AD / produção",
            when: "na véspera de cada diária, revisado e versionado",
            flow: "preencha chamadas, hospital, clima e contatos; confira elenco e planos do dia; exporte e envie.",
            next: "locações e acordos",
        },
        DocKind::Equipment => DocGuide {
            purpose: "Tudo que a produção precisa ter em cena: câmera, lentes, luz, som, arte e transporte, com quantidade, origem, custo, retirada/devolução, responsável e conferência.",
            owner: "fotografia, chefes de departamento e produção",
            when: "depois da lista de planos e do tech scout; confirmar antes da retirada",
            flow: "adicione itens por categoria, defina responsável e datas, e marque o que já foi conferido.",
            next: "locações e acordos",
        },
        DocKind::Locations => DocGuide {
            purpose: "Scouting e acordo de locação: endereço, contato, custo, luz, ruído, energia, estacionamento, alvarás e o acordo assinado (datas, áreas, seguro, restauração).",
            owner: "produção / location manager",
            when: "em paralelo à decupagem; acordo assinado antes de gravar",
            flow: "cadastre e avalie a locação; preencha o acordo com datas, áreas e restauração; marque como assinado.",
            next: "autorizações de imagem",
        },
        DocKind::Talent => DocGuide {
            purpose: "Elenco e autorização de imagem: quem interpreta cada personagem, contato, cachê, cenas e diárias, e o release assinado (com responsável legal se for menor).",
            owner: "produção e casting",
            when: "depois da decupagem e do orçamento; assinar antes da gravação",
            flow: "adicione o elenco, relacione personagem, cenas e diárias, preencha a autorização e marque como assinada.",
            next: "memorandos de equipe",
        },
        DocKind::Crew => DocGuide {
            purpose: "Equipe e memorando: função, contato, datas, cachê, atribuições, crédito, equipamento próprio e assinatura. Define direitos e deveres antes da gravação.",
            owner: "produção / line producer",
            when: "depois do orçamento e do cronograma; antes do primeiro dia",
            flow: "adicione cada membro, defina função, período e cachê e marque o memorando como assinado.",
            next: "call sheet",
        },
    }
}

fn doc_export_key(kind: DocKind) -> &'static str {
    match kind {
        DocKind::Script => "script-md",
        DocKind::Breakdown => "breakdown-md",
        DocKind::Budget => "budget-md",
        DocKind::Lookbook => "look-md",
        DocKind::Shots => "shots-md",
        DocKind::Storyboard => "storyboard-md",
        DocKind::Schedule => "schedule-md",
        DocKind::CallSheet => "call-md",
        DocKind::Equipment => "equipment-md",
        DocKind::Locations => "location-agreements-md",
        DocKind::Talent => "talent-md",
        DocKind::Crew => "crew-md",
    }
}

/// Rótulo de botão com ícone na fonte de ícones, texto e seta opcional.
pub(super) fn nav_button_job(
    glyph: &str,
    label: &str,
    tail: &str,
    p: Palette,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        glyph,
        0.0,
        egui::TextFormat {
            font_id: kit::icon_font(13.0),
            color: p.text,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    job.append(
        label,
        7.0,
        egui::TextFormat {
            font_id: kit::medium(12.0),
            color: p.text,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    if !tail.is_empty() {
        job.append(
            tail,
            7.0,
            egui::TextFormat {
                font_id: kit::icon_font(11.0),
                color: p.muted,
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
    }
    job
}

/// Linha do índice lateral / seletor de seção.
fn nav_row(
    ui: &mut egui::Ui,
    glyph: &str,
    label: &str,
    selected: bool,
    p: Palette,
    state: Option<(bool, bool)>,
) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        glyph,
        0.0,
        egui::TextFormat {
            font_id: kit::icon_font(13.5),
            color: if selected {
                p.accent_strong
            } else {
                p.muted
            },
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    job.append(
        label,
        7.0,
        egui::TextFormat {
            font_id: if selected {
                kit::medium(12.5)
            } else {
                FontId::proportional(12.5)
            },
            color: if selected { p.text } else { p.muted },
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let width = ui.available_width().clamp(96.0, 264.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 29.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 7.0, p.bg_active);
    } else if r.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 7.0, p.bg_active);
    } else if r.hovered() {
        ui.painter().rect_filled(rect, 7.0, p.bg_hover);
    }
    ui.painter().galley(
        egui::pos2(rect.left() + 8.0, rect.center().y - g.size().y / 2.0),
        g,
        p.text,
    );
    if let Some((started, ready)) = state {
        let color = if ready {
            p.accent_strong
        } else if started {
            w::FERRUGEM
        } else {
            p.border_strong
        };
        let pos = egui::pos2(rect.right() - 11.0, rect.center().y);
        if ready {
            ui.painter().circle_filled(pos, 3.2, color);
        } else if started {
            ui.painter().circle_stroke(pos, 3.0, Stroke::new(1.5_f32, color));
        } else {
            ui.painter().circle_filled(pos, 1.8, color);
        }
    }
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// Lista de seções agrupadas, usada pelo seletor da barra superior quando o
/// índice lateral está escondido.
pub(super) fn section_menu(
    ui: &mut egui::Ui,
    current: Section,
    project: Option<&FilmProject>,
    p: Palette,
) -> Option<Section> {
    let mut clicked = None;
    for (i, (group, sections)) in SECTION_GROUPS.iter().enumerate() {
        if i > 0 {
            ui.add_space(6.0);
        }
        ui.label(RichText::new(*group).font(kit::medium(10.0)).color(p.faint));
        ui.add_space(2.0);
        for sec in sections.iter() {
            let prog = project.and_then(|pr| sec.doc_kind().map(|k| pr.doc_progress(k)));
            let state = prog.as_ref().map(|d| (d.filled > 0, d.ready));
            let resp = nav_row(ui, sec.icon(), sec.label(), current == *sec, p, state);
            let resp = if let Some(d) = &prog {
                resp.on_hover_text(d.detail.clone())
            } else {
                resp
            };
            if resp.clicked() {
                clicked = Some(*sec);
            }
        }
    }
    clicked
}

impl FilmMode {
    /// Índice lateral de documentos (agrupado por fase, com o estado de cada
    /// documento derivado dos dados reais).
    pub(super) fn rail_ui(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(2.0);
                w::micro(ui, "pasta de produção", p);
                for (i, (group, sections)) in SECTION_GROUPS.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(7.0);
                    }
                    ui.label(
                        RichText::new(format!("{}", group))
                            .font(kit::medium(10.0))
                            .color(p.faint),
                    );
                    ui.add_space(2.0);
                    for sec in *sections {
                        let prog = self
                            .project
                            .as_ref()
                            .and_then(|pr| sec.doc_kind().map(|k| pr.doc_progress(k)));
                        let state = prog.as_ref().map(|d| (d.filled > 0, d.ready));
                        let resp = nav_row(ui, sec.icon(), sec.label(), self.section == *sec, p, state);
                        let resp = if let Some(d) = &prog {
                            resp.on_hover_text(format!(
                                "{}\n{}",
                                doc_guide_title(*sec, sec.doc_kind()),
                                d.detail
                            ))
                        } else {
                            resp
                        };
                        if resp.clicked() {
                            clicked = Some(*sec);
                        }
                    }
                }
            });
        if let Some(sec) = clicked {
            if self.section != sec {
                self.section = sec;
                self.select_defaults();
            }
        }
    }

    /// Cartão de orientação do documento no inspetor (o estudo aplicado).
    pub(super) fn doc_help_ui(
        &mut self,
        ui: &mut egui::Ui,
        kind: DocKind,
        vault: &Vault,
        p: Palette,
        out: &mut Vec<FilmOut>,
    ) {
        let g = guide(kind);
        w::micro(ui, "para que serve", p);
        ui.add_space(3.0);
        w::body(ui, g.purpose, p);
        ui.add_space(8.0);
        w::micro(ui, "quem cuida", p);
        ui.add_space(2.0);
        w::body(ui, g.owner, p);
        ui.add_space(8.0);
        ui.label(RichText::new("quando").font(kit::medium(10.5)).color(p.faint));
        ui.add_space(2.0);
        w::body(ui, g.when, p);
        ui.add_space(8.0);
        ui.label(RichText::new("fluxo").font(kit::medium(10.5)).color(p.faint));
        ui.add_space(2.0);
        w::body(ui, g.flow, p);
        ui.add_space(8.0);
        w::micro(ui, &format!("próximo documento → {}", g.next), p);
        ui.add_space(12.0);
        w::hairline(ui, p);
        ui.add_space(8.0);
        if kit::quiet(ui, Some(icons::DOWNLOAD), "exportar em markdown", p).clicked() {
            let key = doc_export_key(kind);
            self.run_export(vault, key, out);
        }
    }

    pub(super) fn binder_overview_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &FilmProject,
        p: Palette,
    ) {
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            w::micro(ui, "pasta de produção · 12 documentos", p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ready = DocKind::ALL
                    .iter()
                    .filter(|k| proj.doc_progress(**k).ready)
                    .count();
                ui.label(
                    RichText::new(format!("{ready} de 12 prontos"))
                        .font(kit::medium(11.0))
                        .color(p.accent_strong),
                );
            });
        });
        ui.add_space(6.0);
        let gap = 12.0;
        let avail = ui.available_width();
        let cols = w::binder_cols(avail);
        let cell_w = w::grid_cell_width(avail, cols, gap);
        let inner_w = w::card_inner_width(cell_w, 12.0);
        let mut jump: Option<Section> = None;
        for (row_idx, row) in DocKind::ALL.chunks(cols).enumerate() {
            if row_idx > 0 {
                ui.add_space(gap);
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for kind in row {
                    let prog = proj.doc_progress(*kind);
                    let sec = Section::from_doc(*kind);
                    let card = ui.allocate_ui_with_layout(
                        egui::vec2(cell_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(cell_w);
                            egui::Frame::new()
                                .fill(if sec == self.section {
                                    p.accent_soft
                                } else {
                                    p.bg_secondary
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if sec == self.section {
                                        p.accent_strong
                                    } else {
                                        p.border
                                    },
                                ))
                                .corner_radius(9)
                                .inner_margin(egui::Margin::symmetric(12, 9))
                                .show(ui, |ui| {
                                    ui.set_width(inner_w);
                                    ui.set_min_height(50.0);
                                    ui.horizontal(|ui| {
                                        let (glyph, col) = if prog.ready {
                                            (icons::CHECK, p.accent_strong)
                                        } else if prog.filled > 0 {
                                            (icons::CIRCLE_DOT, w::FERRUGEM)
                                        } else {
                                            (icons::CIRCLE, p.faint)
                                        };
                                        ui.label(kit::icon(glyph, 12.0).color(col));
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{}  {}",
                                                    kind.phase(),
                                                    kind.label()
                                                ))
                                                .font(kit::medium(11.0))
                                                .color(p.text),
                                            )
                                            .wrap(),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    kit::icon(icons::CHEVRON_RIGHT, 11.0)
                                                        .color(p.faint),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(3.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&prog.detail)
                                                .font(FontId::proportional(11.0))
                                                .color(p.muted),
                                        )
                                        .wrap(),
                                    );
                                });
                        },
                    );
                    let hit = ui.interact(
                        card.response.rect,
                        ui.make_persistent_id(("doc-card", kind.label())),
                        Sense::click(),
                    );
                    if hit.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if hit.clicked() {
                        jump = Some(sec);
                    }
                }
            });
        }
        if let Some(sec) = jump {
            self.section = sec;
            self.select_defaults();
        }
    }

    // ── roteiro ────────────────────────────────────────────────────────────

    pub(super) fn script_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        _out: &mut Vec<FilmOut>,
    ) {
        let scenes = proj.script.scenes.len();
        let pages: f32 = proj.script.scenes.iter().map(|s| s.pages).sum();
        let subtitle = if scenes == 0 {
            "a história em cenas. escreva primeiro; a decupagem, o orçamento e o cronograma saem daqui.".to_string()
        } else {
            format!(
                "{} cena(s) · {} · rascunho {}",
                scenes,
                film::pages_label(pages),
                if proj.script.draft.trim().is_empty() {
                    "sem versão"
                } else {
                    proj.script.draft.trim()
                }
            )
        };
        let mut add = false;
        w::section_header(
            ui,
            Section::Script.kicker(),
            "roteiro",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "nova cena", p).clicked() {
                    add = true;
                }
            },
        );
        if add {
            let id = proj.add_scene();
            self.selected_scene = Some(id);
        }

        // ficha do roteiro
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(18, 14))
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    w::field_label(&mut cols[0], "rascunho / versão", p);
                    w::input(&mut cols[0], &mut proj.script.draft, "ex.: 1º rascunho · 12 mar");
                    w::field_label(&mut cols[1], "autoria", p);
                    w::input(&mut cols[1], &mut proj.script.author, "quem escreveu");
                });
                ui.add_space(4.0);
                w::field_label(ui, "roteiro em texto livre (opcional)", p);
                w::textarea(
                    ui,
                    &mut proj.script.text,
                    "cole aqui o roteiro inteiro se quiser guardar o texto corrido; as cenas estruturadas ficam abaixo",
                    5,
                );
            });

        ui.add_space(16.0);
        if proj.script.scenes.is_empty() {
            w::empty_state(
                ui,
                icons::BOOK_OPEN_TEXT,
                "nenhuma cena escrita ainda.",
                "comece pela primeira cena: cabeçalho (INT/EXT, local, dia/noite), sinopse e o texto. a numeração e a decupagem vêm depois.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::PLUS, "primeira cena", p).clicked() {
                        add = true;
                    }
                },
            );
            if add {
                let id = proj.add_scene();
                self.selected_scene = Some(id);
            }
            return;
        }

        let location_names: Vec<String> = proj.locations.iter().map(|l| l.name.clone()).collect();
        let mut select: Option<String> = None;
        let mut delete: Option<(String, String)> = None;
        let count = proj.script.scenes.len();
        for i in 0..count {
            let scene_id = proj.script.scenes[i].id.clone();
            let selected = self.selected_scene.as_deref() == Some(scene_id.as_str());
            ui.push_id(("script-scene", scene_id.as_str()), |ui| {
                let frame = egui::Frame::new()
                    .fill(if selected { p.accent_soft } else { p.bg_secondary })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if selected { p.accent_strong } else { p.border },
                    ))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::symmetric(18, 14));
                frame.show(ui, |ui| {
                    let scene = &mut proj.script.scenes[i];
                    ui.horizontal(|ui| {
                        let badge = ui.add(
                            egui::Label::new(
                                RichText::new(format!("cena {}", scene.number))
                                    .font(kit::bold(12.0))
                                    .color(p.accent_strong),
                            )
                            .sense(Sense::click()),
                        );
                        if badge.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if badge.clicked() {
                            select = Some(scene.id.clone());
                        }
                        let field_w = (ui.available_width() - 36.0).max(90.0);
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut scene.heading)
                                .hint_text("INT. COZINHA - NOITE")
                                .desired_width(field_w)
                                .margin(egui::Margin::symmetric(8, 5)),
                        );
                        if r.changed() {
                            select = Some(scene.id.clone());
                        }
                        if kit::icon_button_sized(
                            ui,
                            icons::TRASH_2,
                            "excluir cena",
                            false,
                            p,
                            26.0,
                            12.0,
                        )
                        .clicked()
                        {
                            delete = Some((scene.id.clone(), format!("cena {}", scene.number)));
                        }
                    });
                    ui.add_space(6.0);
                    ui.columns(2, |cols| {
                        w::field_label(&mut cols[0], "número", p);
                        if cols[0]
                            .add(
                                egui::DragValue::new(&mut scene.number)
                                    .range(1..=9999)
                                    .speed(0.1),
                            )
                            .changed()
                        {
                            select = Some(scene.id.clone());
                        }
                        w::field_label(&mut cols[1], "páginas (oitavos)", p);
                        cols[1].horizontal(|ui| {
                            if ui
                                .add(
                                    egui::DragValue::new(&mut scene.pages)
                                        .range(0.0..=50.0)
                                        .speed(0.02)
                                        .max_decimals(3),
                                )
                                .changed()
                            {
                                select = Some(scene.id.clone());
                            }
                            ui.label(
                                RichText::new(film::pages_label(scene.pages))
                                    .font(FontId::monospace(10.5))
                                    .size(11.0)
                                    .color(p.muted),
                            );
                        });
                    });
                    w::field_label(ui, "INT/EXT", p);
                    if let Some(k) = kit::segmented(
                        ui,
                        &[(icons::HOUSE, "INT"), (icons::SUN, "EXT"), (icons::LAYERS, "INT/EXT")],
                        film::IntExt::ALL
                            .iter()
                            .position(|x| *x == scene.int_ext)
                            .unwrap_or(0),
                        p,
                    ) {
                        scene.int_ext = film::IntExt::ALL[k];
                        select = Some(scene.id.clone());
                    }
                    w::field_label(ui, "DIA/NOITE", p);
                    if let Some(k) = kit::segmented(
                        ui,
                        &[(icons::SUN, "DIA"), (icons::MOON, "NOITE")],
                        film::DayNight::ALL
                            .iter()
                            .position(|x| *x == scene.day_night)
                            .unwrap_or(0),
                        p,
                    ) {
                        scene.day_night = film::DayNight::ALL[k];
                        select = Some(scene.id.clone());
                    }
                    w::field_label(ui, "local", p);
                    w::input_presets(
                        ui,
                        &format!("script-loc-{}", scene.id),
                        &mut scene.location,
                        "cozinha, rua, estúdio…",
                        &location_names,
                        p,
                    );
                    w::field_label(ui, "sinopse", p);
                    w::input(ui, &mut scene.synopsis, "o que acontece nesta cena em uma frase");
                    w::field_label(ui, "texto da cena", p);
                    w::textarea(
                        ui,
                        &mut scene.body,
                        "ação e diálogo como você escreveria no roteiro…",
                        6,
                    );
                    w::field_label(ui, "notas", p);
                    w::input(ui, &mut scene.notes, "revisão, continuidade, referência");
                });
            });
            ui.add_space(10.0);
        }
        if let Some(id) = select {
            self.selected_scene = Some(id);
        }
        if let Some((id, label)) = delete {
            self.ask_confirm(
                ConfirmAction::Scene(id),
                format!("excluir {label}?"),
                "a cena sai do roteiro e da decupagem. dá para desfazer com ctrl+z.",
            );
        }
    }

    pub(super) fn script_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let mut close = false;
        let heading = proj
            .script
            .scenes
            .iter()
            .find(|s| Some(s.id.as_str()) == self.selected_scene.as_deref())
            .map(|s| {
                if s.heading.trim().is_empty() {
                    format!("cena {}", s.number)
                } else {
                    super::short(&s.heading, 26)
                }
            });
        w::inspector_head(
            ui,
            "roteiro · inspetor",
            &heading.unwrap_or_else(|| "roteiro".into()),
            p,
            &mut close,
        );
        if close {
            self.show_inspector = false;
        }
        let scenes = proj.script.scenes.len();
        let written = proj
            .script
            .scenes
            .iter()
            .filter(|s| !s.heading.trim().is_empty() || !s.body.trim().is_empty())
            .count();
        let pages: f32 = proj.script.scenes.iter().map(|s| s.pages).sum();
        ui.label(
            RichText::new(format!(
                "{written}/{scenes} cena(s) · {}",
                film::pages_label(pages)
            ))
            .font(kit::medium(12.0))
            .color(p.text),
        );
        ui.add_space(8.0);
        if let Some(id) = self.selected_scene.clone() {
            ui.horizontal_wrapped(|ui| {
                if kit::quiet(ui, Some(icons::SCISSORS), "decupar esta cena", p).clicked() {
                    self.section = Section::Breakdown;
                    self.selected_scene = Some(id.clone());
                    self.select_defaults();
                }
                if kit::quiet(ui, Some(icons::PLUS), "nova cena", p).clicked() {
                    let nid = proj.add_scene();
                    self.selected_scene = Some(nid);
                }
            });
            ui.add_space(8.0);
            w::hairline(ui, p);
            ui.add_space(8.0);
        }
        self.doc_help_ui(ui, DocKind::Script, vault, p, out);
    }

    // ── decupagem ──────────────────────────────────────────────────────────

    pub(super) fn breakdown_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        _out: &mut Vec<FilmOut>,
    ) {
        let total = proj.script.scenes.len();
        let done = proj.script.scenes.iter().filter(|s| s.breakdown.done).count();
        let started = proj
            .script
            .scenes
            .iter()
            .filter(|s| s.breakdown.has_content())
            .count();
        let subtitle = if total == 0 {
            "cada cena vira uma lista de necessidades: elenco, figurino, objetos, extras, stunts, veículos, animais, som e equipamento.".to_string()
        } else {
            format!("{started} de {total} cena(s) iniciadas · {done} concluída(s)")
        };
        w::section_header(
            ui,
            Section::Breakdown.kicker(),
            "decupagem",
            &subtitle,
            p,
            |ui| {
                if kit::quiet(ui, Some(icons::BOOK_OPEN_TEXT), "abrir roteiro", p).clicked() {
                    self.section = Section::Script;
                    self.select_defaults();
                }
            },
        );
        if total == 0 {
            w::empty_state(
                ui,
                icons::SCISSORS,
                "ainda não há cenas para decupar.",
                "escreva as cenas no roteiro primeiro; depois volte aqui e liste o que cada uma precisa.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::BOOK_OPEN_TEXT, "ir para o roteiro", p).clicked() {
                        self.section = Section::Script;
                        self.select_defaults();
                    }
                },
            );
            return;
        }

        // seletor de cenas
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            let mut clicked: Option<String> = None;
            for scene in &proj.script.scenes {
                let on = self.selected_scene.as_deref() == Some(scene.id.as_str());
                let label = if scene.heading.trim().is_empty() {
                    format!("cena {}", scene.number)
                } else {
                    format!("cena {} · {}", scene.number, super::short(&scene.heading, 24))
                };
                let glyph = if scene.breakdown.done {
                    icons::CHECK
                } else if scene.breakdown.has_content() {
                    icons::CIRCLE_DOT
                } else {
                    icons::CIRCLE
                };
                if kit::chip(ui, Some(glyph), &label, on, p).clicked() {
                    clicked = Some(scene.id.clone());
                }
            }
            if let Some(id) = clicked {
                self.selected_scene = Some(id);
            }
            if kit::quiet(ui, Some(icons::PLUS), "nova cena", p).clicked() {
                let id = proj.add_scene();
                self.selected_scene = Some(id);
            }
        });
        ui.add_space(12.0);

        let Some(scene_id) = self.selected_scene.clone() else {
            return;
        };
        let Some(idx) = proj.script.scenes.iter().position(|s| s.id == scene_id) else {
            return;
        };
        let heading = {
            let s = &proj.script.scenes[idx];
            if s.heading.trim().is_empty() {
                format!("Cena {}", s.number)
            } else {
                format!("Cena {} — {}", s.number, s.heading.trim())
            }
        };
        let scene_number = proj.script.scenes[idx].number;
        let state = {
            let s = &proj.script.scenes[idx];
            format!(
                "{} · {} · {}",
                s.int_ext.label(),
                s.day_night.label(),
                if s.pages > 0.0 {
                    film::pages_label(s.pages)
                } else {
                    "páginas a definir".into()
                }
            )
        };

        ui.push_id(("breakdown-scene", scene_id.as_str()), |ui| {
            egui::Frame::new()
                .fill(p.bg_secondary)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            w::micro(ui, &format!("cena {} · {}", scene_number, state), p);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&heading).font(w::serif(28.0)).color(p.text),
                                )
                                .wrap(),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::quiet(ui, Some(icons::PEN_LINE), "editar no roteiro", p).clicked()
                            {
                                self.section = Section::Script;
                                self.selected_scene = Some(scene_id.clone());
                                self.select_defaults();
                            }
                        });
                    });
                    let scene = &mut proj.script.scenes[idx];
                    if !scene.synopsis.trim().is_empty() {
                        ui.add_space(6.0);
                        w::body(ui, scene.synopsis.trim(), p);
                    }
                    ui.add_space(10.0);
                    w::hairline(ui, p);
                    ui.add_space(8.0);
                    let b = &mut scene.breakdown;
                    ui.checkbox(
                        &mut b.done,
                        RichText::new("decupagem desta cena concluída")
                            .font(kit::medium(12.5))
                            .color(p.text),
                    );
                    ui.add_space(6.0);

                    let mut remove: Vec<(&str, usize)> = Vec::new();
                    macro_rules! breakdown_field {
                        ($label:expr, $field:expr, $cat:expr) => {{
                            if let Some(i) = breakdown_list_ui(ui, $label, &$field, p) {
                                remove.push(($cat, i));
                            }
                        }};
                    }
                    breakdown_field!("elenco", b.cast, "cast");
                    breakdown_field!("objetos de cena", b.props, "props");
                    breakdown_field!("figurino", b.wardrobe, "wardrobe");
                    breakdown_field!("maquiagem / cabelo", b.makeup, "makeup");
                    breakdown_field!("extras", b.extras, "extras");
                    breakdown_field!("stunts", b.stunts, "stunts");
                    breakdown_field!("veículos", b.vehicles, "vehicles");
                    breakdown_field!("animais", b.animals, "animals");
                    breakdown_field!("som", b.sound, "sound");
                    breakdown_field!("equipamento extra", b.equipment, "equipment");
                    for (kind, i) in remove {
                        match kind {
                            "cast" => {
                                b.cast.remove(i);
                            }
                            "props" => {
                                b.props.remove(i);
                            }
                            "wardrobe" => {
                                b.wardrobe.remove(i);
                            }
                            "makeup" => {
                                b.makeup.remove(i);
                            }
                            "extras" => {
                                b.extras.remove(i);
                            }
                            "stunts" => {
                                b.stunts.remove(i);
                            }
                            "vehicles" => {
                                b.vehicles.remove(i);
                            }
                            "animals" => {
                                b.animals.remove(i);
                            }
                            "sound" => {
                                b.sound.remove(i);
                            }
                            "equipment" => {
                                b.equipment.remove(i);
                            }
                            _ => {}
                        }
                    }
                    ui.add_space(8.0);
                    w::field_label(ui, "adicionar elemento", p);
                    ui.horizontal(|ui| {
                        let cat = BREAKDOWN_CATS
                            .get(self.breakdown_cat)
                            .copied()
                            .unwrap_or(BREAKDOWN_CATS[0]);
                        egui::ComboBox::from_id_salt("breakdown-cat")
                            .selected_text(RichText::new(cat).color(p.text))
                            .width(140.0)
                            .show_ui(ui, |ui| {
                                for (i, c) in BREAKDOWN_CATS.iter().enumerate() {
                                    ui.selectable_value(&mut self.breakdown_cat, i, *c);
                                }
                            });
                        let field_w = (ui.available_width() - 36.0).max(80.0);
                        let input = ui.add(
                            egui::TextEdit::singleline(&mut self.new_breakdown_item)
                                .hint_text("ex.: faca, vestido azul, luz de janela…")
                                .desired_width(field_w)
                                .margin(egui::Margin::symmetric(8, 5)),
                        );
                        let enter = input.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if kit::icon_button_sized(ui, icons::PLUS, "adicionar", false, p, 28.0, 14.0)
                            .clicked()
                            || enter
                        {
                            let val = self.new_breakdown_item.trim().to_string();
                            if !val.is_empty() {
                                push_breakdown(b, self.breakdown_cat, &val);
                                self.new_breakdown_item.clear();
                            }
                        }
                    });
                    ui.add_space(6.0);
                    w::field_label(ui, "notas da cena", p);
                    w::textarea(
                        ui,
                        &mut b.notes,
                        "observações para departamentos, continuidade, segurança…",
                        3,
                    );
                });
        });
        ui.add_space(8.0);
        ui.label(
            RichText::new("os elementos listados aqui são a matéria-prima do orçamento e da lista de equipamentos.")
                .font(FontId::proportional(11.0))
                .color(p.faint),
        );
    }

    pub(super) fn breakdown_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let mut close = false;
        let selected_label = proj
            .script
            .scenes
            .iter()
            .find(|s| Some(s.id.as_str()) == self.selected_scene.as_deref())
            .map(|s| format!("cena {}", s.number));
        w::inspector_head(
            ui,
            "decupagem · inspetor",
            &selected_label.unwrap_or_else(|| "decupagem".into()),
            p,
            &mut close,
        );
        if close {
            self.show_inspector = false;
        }
        let total = proj.script.scenes.len();
        let done = proj.script.scenes.iter().filter(|s| s.breakdown.done).count();
        let elements: usize = proj
            .script
            .scenes
            .iter()
            .map(|s| {
                let b = &s.breakdown;
                b.cast.len()
                    + b.props.len()
                    + b.wardrobe.len()
                    + b.makeup.len()
                    + b.extras.len()
                    + b.stunts.len()
                    + b.vehicles.len()
                    + b.animals.len()
                    + b.sound.len()
                    + b.equipment.len()
            })
            .sum();
        ui.label(
            RichText::new(format!(
                "{elements} elemento(s) · {done}/{total} concluída(s)"
            ))
            .font(kit::medium(12.0))
            .color(p.text),
        );
        if total == 0 {
            ui.add_space(8.0);
            if kit::primary_icon(ui, icons::BOOK_OPEN_TEXT, "escrever o roteiro", p).clicked() {
                self.section = Section::Script;
                self.select_defaults();
            }
        } else if let Some(scene) = proj
            .script
            .scenes
            .iter()
            .find(|s| Some(s.id.as_str()) == self.selected_scene.as_deref())
        {
            ui.add_space(6.0);
            let b = &scene.breakdown;
            let counts = [
                ("elenco", b.cast.len()),
                ("objetos", b.props.len()),
                ("figurino", b.wardrobe.len()),
                ("maquiagem", b.makeup.len()),
                ("extras", b.extras.len()),
                ("stunts", b.stunts.len()),
                ("veículos", b.vehicles.len()),
                ("animais", b.animals.len()),
                ("som", b.sound.len()),
                ("equipamento", b.equipment.len()),
            ];
            for (label, n) in counts {
                if n > 0 {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{n}"))
                                .font(FontId::monospace(10.5))
                                .color(p.accent_strong),
                        );
                        ui.label(
                            RichText::new(label)
                                .font(FontId::proportional(11.5))
                                .color(p.muted),
                        );
                    });
                }
            }
        }
        ui.add_space(12.0);
        w::hairline(ui, p);
        ui.add_space(10.0);
        self.doc_help_ui(ui, DocKind::Breakdown, vault, p, out);
    }

    // ── orçamento ──────────────────────────────────────────────────────────

    pub(super) fn budget_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        _out: &mut Vec<FilmOut>,
    ) {
        let cur = proj.budget_doc.currency.trim().to_string();
        let planned = proj.budget_doc.total_planned();
        let contingency = proj.budget_doc.contingency();
        let grand = proj.budget_doc.grand_total();
        let actual = proj.budget_doc.total_actual();
        let subtitle = if proj.budget_doc.items.is_empty() {
            "top sheet e detalhe: quantidade × dias × valor. cada linha vira um custo; o teto do projeto fica na visão geral.".to_string()
        } else {
            format!(
                "{} linha(s) · previsto {} · contingência {} · total {} · real {}",
                proj.budget_doc.items.len(),
                film::money_label(&cur, planned),
                film::money_label(&cur, contingency),
                film::money_label(&cur, grand),
                film::money_label(&cur, actual)
            )
        };
        let mut add = false;
        w::section_header(
            ui,
            Section::Budget.kicker(),
            "orçamento",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "nova linha", p).clicked() {
                    add = true;
                }
            },
        );
        if add {
            let id = proj.add_budget_item();
            self.selected_budget_item = Some(id);
        }

        // top sheet
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(18, 14))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(18.0, 8.0);
                    summary_stat(ui, "previsto", &film::money_label(&cur, planned), p, p.text);
                    summary_stat(
                        ui,
                        &format!("contingência ({:.0}%)", proj.budget_doc.contingency_pct),
                        &film::money_label(&cur, contingency),
                        p,
                        p.text,
                    );
                    summary_stat(ui, "total previsto", &film::money_label(&cur, grand), p, p.text);
                    summary_stat(ui, "gasto real", &film::money_label(&cur, actual), p, p.text);
                    if proj.budget > 0.0 {
                        let left = proj.budget - grand;
                        summary_stat(
                            ui,
                            "saldo vs. teto",
                            &film::money_label(&cur, left),
                            p,
                            if left < 0.0 { p.error } else { w::VERDE },
                        );
                    }
                });
                ui.add_space(6.0);
                let frac = if grand > 0.0 { actual / grand } else { 0.0 };
                w::bar(
                    ui,
                    frac as f32,
                    if frac > 1.0 { p.error } else { p.accent_strong },
                    p,
                    5.0,
                );
                ui.label(
                    RichText::new(if proj.budget > 0.0 {
                        "a barra mostra o gasto real sobre o total previsto; o teto do projeto é editável na visão geral."
                    } else {
                        "defina o teto do projeto na visão geral para comparar com o orçamento detalhado."
                    })
                    .font(FontId::proportional(11.0))
                    .color(p.faint),
                );
            });

        ui.add_space(16.0);
        if proj.budget_doc.items.is_empty() {
            w::empty_state(
                ui,
                icons::TABLE,
                "nenhuma linha de orçamento ainda.",
                "comece pelos grupos acima da linha, produção e pós; cada linha é quantidade × dias × valor.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::PLUS, "primeira linha", p).clicked() {
                        add = true;
                    }
                },
            );
            if add {
                let id = proj.add_budget_item();
                self.selected_budget_item = Some(id);
            }
            return;
        }

        // grupos na ordem de aparição
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, item) in proj.budget_doc.items.iter().enumerate() {
            let cat = if item.category.trim().is_empty() {
                "sem grupo".to_string()
            } else {
                item.category.trim().to_string()
            };
            if let Some(g) = groups.iter_mut().find(|(c, _)| *c == cat) {
                g.1.push(i);
            } else {
                groups.push((cat, vec![i]));
            }
        }
        for (cat, indices) in groups {
            let group_planned: f64 = indices
                .iter()
                .map(|i| proj.budget_doc.items[*i].planned())
                .sum();
            let group_actual: f64 = indices
                .iter()
                .map(|i| proj.budget_doc.items[*i].actual)
                .sum();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&cat)
                        .font(kit::bold(13.0))
                        .color(p.text),
                );
                w::badge(ui, &film::money_label(&cur, group_planned), w::AZUL_SOMBRA, p);
                if group_actual > 0.0 {
                    w::badge(ui, &format!("real {}", film::money_label(&cur, group_actual)), w::VERDE, p);
                }
            });
            ui.add_space(5.0);
            for idx in indices {
                let id = proj.budget_doc.items[idx].id.clone();
                let selected = self.selected_budget_item.as_deref() == Some(id.as_str());
                let item = &proj.budget_doc.items[idx];
                let desc = if item.description.trim().is_empty() {
                    "(nova linha sem descrição)"
                } else {
                    item.description.trim()
                };
                let planned_item = film::money_label(&cur, item.planned());
                let detail = format!(
                    "{} × {} × {}",
                    fmt_num(item.qty),
                    fmt_num(item.days),
                    film::money_label(&cur, item.rate)
                );
                let mut clicked = false;
                egui::Frame::new()
                    .fill(if selected { p.accent_soft } else { p.bg_secondary })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if selected { p.accent_strong } else { p.border },
                    ))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let title = ui.add(
                                egui::Label::new(
                                    RichText::new(desc)
                                        .font(kit::medium(12.5))
                                        .color(if item.description.trim().is_empty() {
                                            p.faint
                                        } else {
                                            p.text
                                        }),
                                )
                                .sense(Sense::click()),
                            );
                            if title.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if title.clicked() {
                                clicked = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if kit::icon_button_sized(
                                    ui,
                                    icons::PEN_LINE,
                                    "editar linha",
                                    selected,
                                    p,
                                    26.0,
                                    12.0,
                                )
                                .clicked()
                                {
                                    clicked = true;
                                }
                                ui.label(
                                    RichText::new(planned_item)
                                        .font(FontId::monospace(10.5))
                                        .color(p.text),
                                );
                                if item.paid {
                                    w::badge(ui, "pago", w::VERDE, p);
                                }
                            });
                        });
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{detail}{}",
                                    if item.actual > 0.0 {
                                        format!(" · real {}", film::money_label(&cur, item.actual))
                                    } else {
                                        String::new()
                                    }
                                ))
                                .font(FontId::proportional(11.0))
                                .color(p.muted),
                            )
                            .wrap(),
                        );
                    });
                if clicked {
                    self.selected_budget_item = Some(id);
                }
                ui.add_space(5.0);
            }
            ui.add_space(10.0);
        }
    }

    pub(super) fn budget_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let mut close = false;
        let heading = self
            .selected_budget_item
            .as_ref()
            .and_then(|id| proj.budget_doc.items.iter().find(|i| &i.id == id))
            .map(|i| {
                if i.description.trim().is_empty() {
                    "nova linha".to_string()
                } else {
                    super::short(&i.description, 26)
                }
            })
            .unwrap_or_else(|| "orçamento".into());
        w::inspector_head(ui, "orçamento · inspetor", &heading, p, &mut close);
        if close {
            self.show_inspector = false;
        }
        w::field_label(ui, "moeda", p);
        w::input(ui, &mut proj.budget_doc.currency, "R$");
        w::field_label(ui, "contingência (%)", p);
        ui.add(
            egui::DragValue::new(&mut proj.budget_doc.contingency_pct)
                .range(0.0..=100.0)
                .speed(0.5)
                .suffix(" %"),
        );
        ui.add_space(8.0);
        w::hairline(ui, p);
        ui.add_space(8.0);

        let selected = self
            .selected_budget_item
            .clone()
            .filter(|id| proj.budget_doc.items.iter().any(|i| &i.id == id));
        if let Some(id) = selected {
            let cur = proj.budget_doc.currency.trim().to_string();
            let Some(item) = proj.budget_item_mut(&id) else {
                return;
            };
            w::field_label(ui, "grupo", p);
            let cats: Vec<String> = BUDGET_CATEGORIES.iter().map(|s| s.to_string()).collect();
            w::input_presets(ui, "budget-cat", &mut item.category, "acima da linha, produção…", &cats, p);
            w::field_label(ui, "descrição", p);
            w::input(ui, &mut item.description, "ex.: diária de câmera");
            ui.columns(2, |cols| {
                w::field_label(&mut cols[0], "quantidade", p);
                cols[0].add(
                    egui::DragValue::new(&mut item.qty)
                        .range(0.0..=1_000_000.0)
                        .speed(0.25),
                );
                w::field_label(&mut cols[1], "unidade", p);
                w::input(&mut cols[1], &mut item.unit, "dia, semana, un…");
                w::field_label(&mut cols[0], "dias", p);
                cols[0].add(
                    egui::DragValue::new(&mut item.days)
                        .range(0.0..=3650.0)
                        .speed(0.25),
                );
                w::field_label(&mut cols[1], "valor unitário", p);
                cols[1].add(
                    egui::DragValue::new(&mut item.rate)
                        .range(0.0..=1_000_000_000.0)
                        .speed(10.0)
                        .custom_formatter(|n, _| film::money_label(&cur, n)),
                );
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "previsto: {}",
                    film::money_label(&cur, item.planned())
                ))
                .font(kit::medium(12.0))
                .color(p.accent_strong),
            );
            w::field_label(ui, "gasto real", p);
            ui.add(
                egui::DragValue::new(&mut item.actual)
                    .range(0.0..=1_000_000_000.0)
                    .speed(10.0)
                    .custom_formatter(|n, _| film::money_label(&cur, n)),
            );
            if ui
                .checkbox(&mut item.paid, RichText::new("já pago").color(p.muted))
                .changed()
            {
            }
            w::field_label(ui, "notas", p);
            w::textarea(ui, &mut item.notes, "fornecedor, condição, observação", 2);
            ui.add_space(12.0);
            if kit::quiet(ui, Some(icons::TRASH_2), "excluir linha", p).clicked() {
                let label = if item.description.trim().is_empty() {
                    "esta linha".to_string()
                } else {
                    format!("\"{}\"", super::short(&item.description, 40))
                };
                self.ask_confirm(
                    ConfirmAction::BudgetItem(id),
                    format!("excluir {label}?"),
                    "a linha sai do orçamento. dá para desfazer com ctrl+z.",
                );
            }
        } else if kit::primary_icon(ui, icons::PLUS, "nova linha", p).clicked() {
            let id = proj.add_budget_item();
            self.selected_budget_item = Some(id);
        }
        ui.add_space(14.0);
        w::hairline(ui, p);
        ui.add_space(10.0);
        self.doc_help_ui(ui, DocKind::Budget, vault, p, out);
    }

    // ── storyboard (importado do Techne) ───────────────────────────────────

    pub(super) fn storyboard_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let frames = proj.storyboard.frames.len();
        let written = proj
            .storyboard
            .frames
            .iter()
            .filter(|f| !f.description.trim().is_empty() || !f.shot_size.trim().is_empty())
            .count();
        let source = proj.storyboard.source.clone();
        let subtitle = if frames == 0 {
            "desenhe no Techne e importe os quadros aqui; no filme você escreve cena, tamanho do plano, descrição e diálogo, sem desenhar.".to_string()
        } else {
            format!(
                "{frames} quadro(s) · {written} com texto{}",
                if source.is_empty() {
                    String::new()
                } else {
                    format!(" · fonte {}", short_path(&source, 38))
                }
            )
        };
        w::section_header(
            ui,
            Section::Storyboard.kicker(),
            "storyboard",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::UPLOAD, "importar do Techne", p).clicked() {
                    self.storyboard_picker = !self.storyboard_picker;
                }
            },
        );

        // seletor de .storyboard do cofre
        if self.storyboard_picker {
            self.storyboard_picker_ui(ui, proj, vault, p, out);
        }

        // nome do projeto + fonte
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    w::field_label(&mut cols[0], "nome do projeto", p);
                    let hint = proj.title.clone();
                    w::input(&mut cols[0], &mut proj.storyboard.project_name, &hint);
                    w::field_label(&mut cols[1], "fonte", p);
                    if proj.storyboard.source.trim().is_empty() {
                        cols[1].label(
                            RichText::new("nenhum .storyboard importado ainda")
                                .font(FontId::proportional(11.5))
                                .color(p.faint),
                        );
                    } else {
                        let full = proj.storyboard.source.trim().to_string();
                        cols[1]
                            .add(
                                egui::Label::new(
                                    RichText::new(full.clone())
                                        .font(FontId::monospace(10.5))
                                        .color(p.muted),
                                )
                                .truncate(),
                            )
                            .on_hover_text(full);
                    }
                });
                let mut sync = false;
                let mut refresh = false;
                ui.horizontal_wrapped(|ui| {
                    if let Some(up) = proj
                        .storyboard
                        .updated
                        .strip_prefix("")
                        .filter(|s| !s.trim().is_empty())
                    {
                        w::micro(ui, &format!("atualizado em {}", up.trim()), p);
                    }
                    if !source.trim().is_empty() {
                        if kit::quiet(ui, Some(icons::REFRESH_CW), "atualizar do Techne", p)
                            .on_hover_text("reimporta os desenhos e só preenche campos vazios")
                            .clicked()
                        {
                            refresh = true;
                        }
                    }
                    if !proj.storyboard.frames.is_empty() {
                        if kit::quiet(ui, Some(icons::ARROW_RIGHT), "levar para a lista de planos", p)
                            .clicked()
                        {
                            sync = true;
                        }
                    }
                });
                if refresh {
                    self.import_storyboard_now(proj, vault, &source, out);
                }
                if sync {
                    self.push_undo(proj, "atualizar planos pelo storyboard");
                    let (created, updated) = proj.sync_storyboard_to_shots();
                    self.notify(format!(
                        "{created} plano(s) criado(s) e {updated} atualizado(s) pelo storyboard."
                    ));
                    let _ = out;
                }
            });

        ui.add_space(14.0);
        if frames == 0 {
            w::empty_state(
                ui,
                icons::IMAGES,
                "nenhum quadro no filme ainda.",
                "abra um .storyboard criado no Techne (estúdio visual) e importe; cada quadro vem com imagem e notas, prontos para você escrever.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::UPLOAD, "importar do Techne", p).clicked() {
                        self.storyboard_picker = true;
                    }
                },
            );
            return;
        }

        let shots: Vec<(String, String)> = proj
            .ordered_shots()
            .into_iter()
            .map(|s| (s.id.clone(), proj.shot_label(&s.id)))
            .collect();
        let count = proj.storyboard.frames.len();
        let mut select: Option<String> = None;
        let mut ask_delete: Option<(String, u32)> = None;
        for i in 0..count {
            let frame_id = proj.storyboard.frames[i].id.clone();
            let selected = self.selected_frame.as_deref() == Some(frame_id.as_str());
            ui.push_id(("sb-frame", frame_id.as_str()), |ui| {
                egui::Frame::new()
                    .fill(if selected { p.accent_soft } else { p.bg_secondary })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if selected { p.accent_strong } else { p.border },
                    ))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        let frame = &mut proj.storyboard.frames[i];
                        let frame_id2 = frame.id.clone();
                        let wide = ui.available_width() >= 560.0;
                        let image_w = if wide {
                            (ui.available_width() * 0.36).clamp(210.0, 300.0)
                        } else {
                            ui.available_width().min(420.0)
                        };
                        if wide {
                            ui.horizontal_top(|ui| {
                                frame_image_ui(
                                    ui,
                                    vault,
                                    &frame.image,
                                    image_w,
                                    &mut self.story_tex,
                                    &mut select,
                                    &frame_id2,
                                    p,
                                );
                                ui.add_space(12.0);
                                ui.vertical(|ui| {
                                    let field_w = ui.available_width().max(120.0);
                                    ui.set_width(field_w);
                                    frame_fields_ui(
                                        ui,
                                        frame,
                                        &shots,
                                        &mut select,
                                        &mut ask_delete,
                                        p,
                                    );
                                });
                            });
                        } else {
                            frame_image_ui(
                                ui,
                                vault,
                                &frame.image,
                                image_w,
                                &mut self.story_tex,
                                &mut select,
                                &frame_id2,
                                p,
                            );
                            ui.add_space(10.0);
                            frame_fields_ui(
                                ui,
                                frame,
                                &shots,
                                &mut select,
                                &mut ask_delete,
                                p,
                            );
                        }
                    });
            });
            ui.add_space(10.0);
        }
        if let Some(id) = select {
            self.selected_frame = Some(id);
        }
        if let Some((id, number)) = ask_delete {
            self.ask_confirm(
                ConfirmAction::Frame(id),
                format!("excluir o quadro {number} do storyboard?"),
                "o quadro sai da prancha do filme; o arquivo original do Techne não muda.",
            );
        }
    }

    fn storyboard_picker_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        vault: &Vault,
        p: Palette,
        out: &mut Vec<FilmOut>,
    ) {
        let mut files: Vec<(String, u64)> = vault
            .files
            .iter()
            .filter(|e| !e.folder && e.path.to_lowercase().ends_with(".storyboard"))
            .map(|e| (e.path.clone(), e.mtime))
            .collect();
        files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border_strong))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    w::micro(ui, &format!("storyboards do Techne no cofre · {}", files.len()), p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::icon_button_sized(ui, icons::X, "fechar", false, p, 26.0, 12.0)
                            .clicked()
                        {
                            self.storyboard_picker = false;
                        }
                    });
                });
                ui.add_space(4.0);
                if files.is_empty() {
                    w::body(
                        ui,
                        "nenhum .storyboard no cofre ainda. crie e desenhe no Techne (estúdio visual), salve no mesmo cofre e volte para importar.",
                        p,
                    );
                    return;
                }
                let mut chosen: Option<String> = None;
                let mut close = false;
                egui::ScrollArea::vertical()
                    .id_salt("film-storyboard-picker")
                    .max_height(240.0)
                    .show(ui, |ui| {
                        for (path, _mtime) in &files {
                            let name = path.rsplit('/').next().unwrap_or(path);
                            let resp = ui.add(
                                egui::Button::new(nav_button_job(icons::IMAGES, name, "", p))
                                    .fill(p.bg)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .corner_radius(7.0)
                                    .min_size(egui::vec2(ui.available_width(), 30.0)),
                            );
                            let resp = resp.on_hover_text(path.clone());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                chosen = Some(path.clone());
                                close = true;
                            }
                            if path != path.rsplit('/').next().unwrap_or(path) {
                                ui.label(
                                    RichText::new(path)
                                        .font(FontId::monospace(10.0))
                                        .color(p.faint),
                                );
                            }
                            ui.add_space(3.0);
                        }
                    });
                if let Some(path) = chosen {
                    if close {
                        self.storyboard_picker = false;
                    }
                    self.import_storyboard_now(proj, vault, &path, out);
                }
            });
        ui.add_space(12.0);
    }

    fn import_storyboard_now(
        &mut self,
        proj: &mut FilmProject,
        vault: &Vault,
        path: &str,
        out: &mut Vec<FilmOut>,
    ) {
        let snapshot = proj.clone();
        match proj.import_storyboard(&vault.root, path) {
            Ok(info) => {
                self.undo.push(crate::film_mode::UndoEntry {
                    label: "importar storyboard do Techne".into(),
                    json: snapshot.to_json(),
                });
                if self.undo.len() > 24 {
                    self.undo.remove(0);
                }
                self.selected_frame = proj.storyboard.frames.first().map(|f| f.id.clone());
                self.story_tex.clear();
                self.storyboard_picker = false;
                self.notify(format!(
                    "storyboard importado: {} quadro(s), {} imagem(ns) em {}.",
                    info.frames, info.images, info.folder
                ));
                out.push(FilmOut::Rescan);
            }
            Err(e) => self.notify(format!("não foi possível importar o storyboard: {e}")),
        }
    }

    pub(super) fn storyboard_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let mut close = false;
        let heading = self
            .selected_frame
            .as_ref()
            .and_then(|id| proj.storyboard.frames.iter().find(|f| &f.id == id))
            .map(|f| {
                if f.name.trim().is_empty() {
                    format!("quadro {}", f.number)
                } else {
                    super::short(&f.name, 24)
                }
            })
            .unwrap_or_else(|| "storyboard".into());
        w::inspector_head(ui, "storyboard · inspetor", &heading, p, &mut close);
        if close {
            self.show_inspector = false;
        }
        let prog = proj.doc_progress(DocKind::Storyboard);
        ui.label(
            RichText::new(&prog.detail)
                .font(kit::medium(12.0))
                .color(p.text),
        );
        ui.add_space(6.0);
        if !proj.storyboard.frames.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if kit::quiet(ui, Some(icons::UPLOAD), "importar", p).clicked() {
                    self.storyboard_picker = !self.storyboard_picker;
                }
                if kit::quiet(ui, Some(icons::ARROW_RIGHT), "levar para planos", p).clicked() {
                    self.push_undo(proj, "atualizar planos pelo storyboard");
                    let (created, updated) = proj.sync_storyboard_to_shots();
                    self.notify(format!(
                        "{created} plano(s) criado(s) e {updated} atualizado(s) pelo storyboard."
                    ));
                }
            });
        }
        ui.add_space(12.0);
        w::hairline(ui, p);
        ui.add_space(10.0);
        self.doc_help_ui(ui, DocKind::Storyboard, vault, p, out);
    }

    // ── call sheet ─────────────────────────────────────────────────────────

    pub(super) fn call_sheet_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let days = proj.days.len();
        let ready = proj.days_ready();
        let subtitle = if days == 0 {
            "uma página por diária: chamadas, locação, clima, hospital, planos, elenco e equipamento. é o que todos leem no dia.".to_string()
        } else {
            format!(
                "{days} diária(s) · {ready} pronta(s) · exporta em markdown para enviar à equipe"
            )
        };
        let mut add = false;
        w::section_header(
            ui,
            Section::CallSheet.kicker(),
            "call sheet",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "nova diária", p).clicked() {
                    add = true;
                }
            },
        );
        if add {
            let id = proj.add_day();
            self.selected_day = Some(id);
        }
        if days == 0 {
            w::empty_state(
                ui,
                icons::CLIPBOARD,
                "nenhuma diária para chamar ainda.",
                "crie uma diária aqui ou no cronograma; depois preencha chamadas, hospital e contatos e exporte o call sheet.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::PLUS, "criar a primeira diária", p).clicked() {
                        add = true;
                    }
                },
            );
            if add {
                let id = proj.add_day();
                self.selected_day = Some(id);
            }
            return;
        }

        // seletor de diárias
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            let mut clicked: Option<String> = None;
            for day in &proj.days {
                let on = self.selected_day.as_deref() == Some(day.id.as_str());
                let label = if day.date.trim().is_empty() {
                    day.label.clone()
                } else {
                    format!("{} · {}", day.label, super::short(day.date.trim(), 10))
                };
                if kit::chip(ui, Some(icons::CALENDAR), &label, on, p).clicked() {
                    clicked = Some(day.id.clone());
                }
            }
            if let Some(id) = clicked {
                self.selected_day = Some(id);
            }
        });
        ui.add_space(10.0);
        let Some(day_id) = self
            .selected_day
            .clone()
            .filter(|id| proj.days.iter().any(|d| &d.id == id))
            .or_else(|| proj.days.first().map(|d| d.id.clone()))
        else {
            return;
        };
        self.selected_day = Some(day_id.clone());
        let load = proj.day_load(&day_id);
        let strips: Vec<(String, String, String)> = proj
            .day_strips(&day_id)
            .iter()
            .filter_map(|st| {
                let shot = proj.shot(&st.shot_id)?;
                Some((
                    proj.shot_label(&shot.id),
                    shot.description.clone(),
                    shot.location.clone(),
                ))
            })
            .collect();
        let day_scenes: std::collections::BTreeSet<u32> = proj
            .day_strips(&day_id)
            .iter()
            .filter_map(|st| proj.shot(&st.shot_id))
            .map(|s| s.scene)
            .collect();
        let called_cast: Vec<(String, String, String, bool)> = proj
            .cast
            .iter()
            .filter(|c| {
                c.days.iter().any(|d| d == &day_id)
                    || c.scenes.iter().any(|n| day_scenes.contains(n))
            })
            .map(|c| {
                (
                    c.character.clone(),
                    c.name.clone(),
                    c.contact.clone(),
                    c.release_signed,
                )
            })
            .collect();
        let crew_names: Vec<String> = proj
            .day(&day_id)
            .map(|d| d.crew.clone())
            .unwrap_or_default();
        let loc_names: Vec<String> = proj.locations.iter().map(|l| l.name.clone()).collect();
        let day_index = proj.days.iter().position(|d| d.id == day_id).unwrap_or(0);
        let days_len = proj.days.len();
        let mut export_now = false;
        let mut gotos: Vec<Section> = Vec::new();

        ui.push_id(("call-day", day_id.as_str()), |ui| {
            let Some(day) = proj.day_mut(&day_id) else {
                return;
            };
            egui::Frame::new()
                .fill(p.bg_secondary)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        w::micro(
                            ui,
                            &format!("diária {} de {} · call sheet", day_index + 1, days_len),
                            p,
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::primary_icon(ui, icons::DOWNLOAD, "exportar call sheet", p)
                                .clicked()
                            {
                                export_now = true;
                            }
                        });
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut day.label)
                            .hint_text("Dia 1")
                            .desired_width(300.0)
                            .font(kit::bold(17.0))
                            .margin(egui::Margin::symmetric(8, 5)),
                    );
                    ui.add_space(6.0);
                    ui.columns(2, |cols| {
                        w::field_label(&mut cols[0], "data", p);
                        w::input(&mut cols[0], &mut day.date, "AAAA-MM-DD");
                        w::field_label(&mut cols[1], "versão", p);
                        w::input(&mut cols[1], &mut day.call_info.version, "v1");
                    });
                    ui.columns(2, |cols| {
                        w::field_label(&mut cols[0], "chamada geral", p);
                        w::input(&mut cols[0], &mut day.call, "07:00");
                        w::field_label(&mut cols[1], "chamada de filmagem", p);
                        w::input(&mut cols[1], &mut day.call_info.shooting_call, "08:00");
                        w::field_label(&mut cols[0], "almoço", p);
                        w::input(&mut cols[0], &mut day.call_info.lunch, "12:30");
                        w::field_label(&mut cols[1], "encerramento previsto", p);
                        w::input(&mut cols[1], &mut day.call_info.wrap, "18:00");
                    });
                    w::field_label(ui, "locação", p);
                    w::input_presets(
                        ui,
                        "call-loc",
                        &mut day.location,
                        "nome da locação",
                        &loc_names,
                        p,
                    );

                    ui.add_space(8.0);
                    w::hairline(ui, p);
                    ui.add_space(6.0);
                    w::micro(ui, "logística e contatos", p);
                    ui.columns(2, |cols| {
                        w::field_label(&mut cols[0], "base / holding", p);
                        w::input(&mut cols[0], &mut day.call_info.basecamp, "onde a equipe fica");
                        w::field_label(&mut cols[1], "estacionamento", p);
                        w::input(&mut cols[1], &mut day.call_info.parking, "onde estacionar");
                        w::field_label(&mut cols[0], "clima", p);
                        w::input(&mut cols[0], &mut day.call_info.weather, "sol, 24° / 16°");
                        w::field_label(&mut cols[1], "nascer / pôr do sol", p);
                        cols[1].horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut day.call_info.sunrise)
                                    .hint_text("06:12")
                                    .desired_width(58.0),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut day.call_info.sunset)
                                    .hint_text("18:40")
                                    .desired_width(58.0),
                            );
                        });
                    });
                    w::field_label(ui, "contatos-chave", p);
                    w::textarea(
                        ui,
                        &mut day.call_info.contacts,
                        "direção, produção, 1º AD — nome e telefone",
                        2,
                    );

                    ui.add_space(8.0);
                    w::hairline(ui, p);
                    ui.add_space(6.0);
                    w::micro(ui, "segurança", p);
                    w::field_label(ui, "hospital mais próximo", p);
                    w::input(ui, &mut day.call_info.hospital_name, "nome do hospital com pronto-socorro");
                    ui.columns(2, |cols| {
                        w::field_label(&mut cols[0], "endereço do hospital", p);
                        w::input(&mut cols[0], &mut day.call_info.hospital_address, "rua, número, cidade");
                        w::field_label(&mut cols[1], "telefone", p);
                        w::input(&mut cols[1], &mut day.call_info.hospital_phone, "(00) 0000-0000");
                    });
                    ui.columns(2, |cols| {
                        w::field_label(&mut cols[0], "emergência", p);
                        w::input(&mut cols[0], &mut day.call_info.emergency, "190 / 192 / contato do set");
                        w::field_label(&mut cols[1], "cuidados do dia", p);
                        w::input(&mut cols[1], &mut day.call_info.safety, "fogo, água, altura, trânsito…");
                    });
                    w::field_label(ui, "notas do call sheet", p);
                    w::textarea(ui, &mut day.call_info.notes, "avisos para a equipe", 2);
                    w::field_label(ui, "notas da diária", p);
                    w::textarea(ui, &mut day.notes, "o que não pode esquecer", 2);
                });

            // resumo derivado (leitura)
            ui.add_space(12.0);
            egui::Frame::new()
                .fill(p.bg_secondary)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    w::micro(ui, "resumo do dia", p);
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 5.0);
                        w::badge(
                            ui,
                            &format!("{} plano(s)", load.shots),
                            if load.over_ten {
                                p.error
                            } else if load.over_eight {
                                w::FERRUGEM
                            } else {
                                w::AZUL_SOMBRA
                            },
                            p,
                        );
                        w::badge(ui, &film::minutes_label(load.minutes), w::AZUL_SOMBRA, p);
                        w::badge(ui, &film::pages_label(load.pages), w::AZUL_SOMBRA, p);
                        if load.over_ten {
                            w::badge(ui, "acima de 10 h", p.error, p);
                        } else if load.over_eight {
                            w::badge(ui, "jornada longa", w::FERRUGEM, p);
                        }
                    });
                    if !strips.is_empty() {
                        ui.add_space(8.0);
                        w::micro(ui, "planos do dia (ordem do stripboard)", p);
                        ui.add_space(4.0);
                        for (label, desc, loc) in &strips {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(label)
                                        .font(kit::medium(11.0))
                                        .color(p.accent_strong),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{}{}",
                                            if desc.trim().is_empty() {
                                                "(sem descrição)"
                                            } else {
                                                desc.trim()
                                            },
                                            if loc.trim().is_empty() {
                                                String::new()
                                            } else {
                                                format!(" · {}", loc.trim())
                                            }
                                        ))
                                        .font(FontId::proportional(11.5))
                                        .color(p.muted),
                                    )
                                    .truncate(),
                                );
                            });
                        }
                    }
                    ui.add_space(8.0);
                    w::micro(ui, &format!("elenco convocado · {}", called_cast.len()), p);
                    if called_cast.is_empty() {
                        ui.label(
                            RichText::new("nenhum personagem relacionado a este dia ou às cenas dos planos.")
                                .font(FontId::proportional(11.0))
                                .color(p.faint),
                        );
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for (character, name, _contact, signed) in &called_cast {
                                let label = if character.trim().is_empty() {
                                    if name.trim().is_empty() {
                                        "(sem nome)"
                                    } else {
                                        name.trim()
                                    }
                                } else if name.trim().is_empty() {
                                    character.trim()
                                } else {
                                    ""
                                };
                                let text = if label.is_empty() {
                                    format!("{} — {}", character.trim(), name.trim())
                                } else {
                                    label.to_string()
                                };
                                w::badge(
                                    ui,
                                    &format!(
                                        "{}{}",
                                        text,
                                        if *signed { "" } else { " · release pendente" }
                                    ),
                                    if *signed { w::VERDE } else { w::FERRUGEM },
                                    p,
                                );
                            }
                        });
                    }
                    ui.add_space(6.0);
                    w::micro(ui, &format!("equipe convocada · {}", crew_names.len()), p);
                    if crew_names.is_empty() {
                        ui.label(
                            RichText::new("convoque a equipe no cronograma ou no inspetor.")
                                .font(FontId::proportional(11.0))
                                .color(p.faint),
                        );
                    } else {
                        ui.add(
                            egui::Label::new(
                                RichText::new(crew_names.join(" · "))
                                    .font(FontId::proportional(11.5))
                                    .color(p.muted),
                            )
                            .wrap(),
                        );
                    }
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        if kit::quiet(ui, Some(icons::CALENDAR_RANGE), "editar planos e convocados", p)
                            .clicked()
                        {
                            gotos.push(Section::Schedule);
                        }
                        if kit::quiet(ui, Some(icons::USERS), "elenco e releases", p).clicked() {
                            gotos.push(Section::Talent);
                        }
                        if kit::quiet(ui, Some(icons::LAYERS), "equipamentos", p).clicked() {
                            gotos.push(Section::Equipment);
                        }
                    });
                });
        });
        if let Some(sec) = gotos.first().copied() {
            self.section = sec;
            self.select_defaults();
        }
        if export_now {
            self.run_export(vault, "call-md", out);
        }
    }

    pub(super) fn call_sheet_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let mut close = false;
        let title = self
            .selected_day
            .as_ref()
            .and_then(|id| proj.day(id))
            .map(|d| d.label.clone())
            .unwrap_or_else(|| "call sheet".into());
        w::inspector_head(ui, "call sheet · inspetor", &title, p, &mut close);
        if close {
            self.show_inspector = false;
        }
        let prog = proj.doc_progress(DocKind::CallSheet);
        ui.label(
            RichText::new(&prog.detail)
                .font(kit::medium(12.0))
                .color(p.text),
        );
        ui.add_space(8.0);
        if let Some(day) = self
            .selected_day
            .as_ref()
            .and_then(|id| proj.day(id))
        {
            let checks = [
                ("data marcada", !day.date.trim().is_empty()),
                ("locação preenchida", !day.location.trim().is_empty()),
                ("chamada geral", !day.call.trim().is_empty()),
                ("hospital de emergência", !day.call_info.hospital_name.trim().is_empty()),
                ("contato de emergência", !day.call_info.emergency.trim().is_empty()),
                ("equipe convocada", !day.crew.is_empty()),
                ("planos no dia", proj.day_load(&day.id).shots > 0),
            ];
            for (label, ok) in checks {
                ui.horizontal(|ui| {
                    ui.label(
                        kit::icon(if ok { icons::CHECK } else { icons::CIRCLE }, 13.0)
                            .color(if ok { p.accent_strong } else { p.faint }),
                    );
                    ui.label(
                        RichText::new(label)
                            .font(FontId::proportional(11.5))
                            .color(if ok { p.muted } else { p.faint }),
                    );
                });
                ui.add_space(2.0);
            }
            ui.add_space(10.0);
            w::hairline(ui, p);
            ui.add_space(8.0);
        }
        self.doc_help_ui(ui, DocKind::CallSheet, vault, p, out);
    }

    // ── equipamentos ───────────────────────────────────────────────────────

    pub(super) fn equipment_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        _out: &mut Vec<FilmOut>,
    ) {
        let cur = proj.budget_doc.currency.trim().to_string();
        let items = proj.equipment.items.len();
        let packed = proj.equipment.items.iter().filter(|i| i.packed).count();
        let cost: f64 = proj.equipment.items.iter().map(EquipmentItem::cost).sum();
        let subtitle = if items == 0 {
            "tudo que precisa estar em cena: câmera, lentes, luz, som, arte, transporte — com quantidade, origem, custo, retirada, devolução e responsável.".to_string()
        } else {
            format!(
                "{items} item(ns) · {packed} conferido(s) · custo estimado {}",
                film::money_label(&cur, cost)
            )
        };
        let mut add = false;
        w::section_header(
            ui,
            Section::Equipment.kicker(),
            "equipamentos",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "novo item", p).clicked() {
                    add = true;
                }
            },
        );
        if add {
            let id = proj.add_equipment();
            self.selected_equipment = Some(id);
        }
        if items == 0 {
            w::empty_state(
                ui,
                icons::LAYERS,
                "nenhum equipamento na lista ainda.",
                "listas curtas e conferidas: o que é próprio, o que é alugado, quem pega, quando devolve e quanto custa.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::PLUS, "primeiro item", p).clicked() {
                        add = true;
                    }
                },
            );
            if add {
                let id = proj.add_equipment();
                self.selected_equipment = Some(id);
            }
            return;
        }
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, item) in proj.equipment.items.iter().enumerate() {
            let cat = if item.category.trim().is_empty() {
                "sem categoria".to_string()
            } else {
                item.category.trim().to_string()
            };
            if let Some(g) = groups.iter_mut().find(|(c, _)| *c == cat) {
                g.1.push(i);
            } else {
                groups.push((cat, vec![i]));
            }
        }
        for (cat, indices) in groups {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&cat).font(kit::bold(13.0)).color(p.text));
                ui.label(
                    RichText::new(format!("{} item(ns)", indices.len()))
                        .font(FontId::proportional(11.0))
                        .color(p.faint),
                );
            });
            ui.add_space(5.0);
            for idx in indices {
                let id = proj.equipment.items[idx].id.clone();
                let selected = self.selected_equipment.as_deref() == Some(id.as_str());
                let item = &mut proj.equipment.items[idx];
                let name = if item.name.trim().is_empty() {
                    "(novo item sem nome)"
                } else {
                    item.name.trim()
                };
                let cost_label = film::money_label(&cur, item.cost());
                let mut clicked = false;
                egui::Frame::new()
                    .fill(if selected { p.accent_soft } else { p.bg_secondary })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if selected { p.accent_strong } else { p.border },
                    ))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .checkbox(&mut item.packed, "")
                                .on_hover_text("conferido / separado")
                                .changed()
                            {
                                clicked = true;
                            }
                            let title = ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{}× {}", item.qty, name))
                                        .font(kit::medium(12.5))
                                        .color(if item.name.trim().is_empty() {
                                            p.faint
                                        } else {
                                            p.text
                                        }),
                                )
                                .sense(Sense::click()),
                            );
                            if title.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if title.clicked() {
                                clicked = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if kit::icon_button_sized(
                                    ui,
                                    icons::PEN_LINE,
                                    "editar item",
                                    selected,
                                    p,
                                    26.0,
                                    12.0,
                                )
                                .clicked()
                                {
                                    clicked = true;
                                }
                                if item.rate > 0.0 {
                                    ui.label(
                                        RichText::new(cost_label)
                                            .font(FontId::monospace(10.5))
                                            .color(p.muted),
                                    );
                                }
                            });
                        });
                        let mut meta: Vec<String> = Vec::new();
                        if !item.owner.trim().is_empty() {
                            meta.push(item.owner.trim().to_string());
                        }
                        if !item.responsible.trim().is_empty() {
                            meta.push(format!("resp. {}", item.responsible.trim()));
                        }
                        if !item.pickup.trim().is_empty() {
                            meta.push(format!("retirada {}", item.pickup.trim()));
                        }
                        if !item.return_date.trim().is_empty() {
                            meta.push(format!("devolução {}", item.return_date.trim()));
                        }
                        if !meta.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(meta.join(" · "))
                                        .font(FontId::proportional(11.0))
                                        .color(p.muted),
                                )
                                .wrap(),
                            );
                        }
                    });
                if clicked {
                    self.selected_equipment = Some(id);
                }
                ui.add_space(5.0);
            }
            ui.add_space(10.0);
        }
    }

    pub(super) fn equipment_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let mut close = false;
        let heading = self
            .selected_equipment
            .as_ref()
            .and_then(|id| proj.equipment.items.iter().find(|i| &i.id == id))
            .map(|i| {
                if i.name.trim().is_empty() {
                    "novo item".to_string()
                } else {
                    super::short(&i.name, 26)
                }
            })
            .unwrap_or_else(|| "equipamentos".into());
        w::inspector_head(ui, "equipamentos · inspetor", &heading, p, &mut close);
        if close {
            self.show_inspector = false;
        }
        let cur = proj.budget_doc.currency.trim().to_string();
        let selected = self
            .selected_equipment
            .clone()
            .filter(|id| proj.equipment.items.iter().any(|i| &i.id == id));
        if let Some(id) = selected {
            let Some(item) = proj.equipment_mut(&id) else {
                return;
            };
            w::field_label(ui, "nome", p);
            w::input(ui, &mut item.name, "ex.: câmera A, lente 35mm");
            w::field_label(ui, "categoria", p);
            let cats: Vec<String> = EQUIPMENT_CATEGORIES.iter().map(|s| s.to_string()).collect();
            w::input_presets(ui, "equip-cat", &mut item.category, "câmera, luz, som…", &cats, p);
            ui.columns(2, |cols| {
                w::field_label(&mut cols[0], "quantidade", p);
                cols[0].add(
                    egui::DragValue::new(&mut item.qty)
                        .range(0..=100_000)
                        .speed(0.25),
                );
                w::field_label(&mut cols[1], "origem", p);
                w::input(&mut cols[1], &mut item.owner, "próprio, alugado…");
                w::field_label(&mut cols[0], "valor unitário", p);
                cols[0].add(
                    egui::DragValue::new(&mut item.rate)
                        .range(0.0..=1_000_000_000.0)
                        .speed(10.0)
                        .custom_formatter(|n, _| film::money_label(&cur, n)),
                );
                w::field_label(&mut cols[1], "dias", p);
                cols[1].add(
                    egui::DragValue::new(&mut item.days)
                        .range(0.0..=3650.0)
                        .speed(0.25),
                );
            });
            ui.label(
                RichText::new(format!("custo: {}", film::money_label(&cur, item.cost())))
                    .font(kit::medium(12.0))
                    .color(p.accent_strong),
            );
            ui.columns(2, |cols| {
                w::field_label(&mut cols[0], "retirada", p);
                w::input(&mut cols[0], &mut item.pickup, "dia/hora");
                w::field_label(&mut cols[1], "devolução", p);
                w::input(&mut cols[1], &mut item.return_date, "dia/hora");
            });
            w::field_label(ui, "responsável", p);
            w::input(ui, &mut item.responsible, "quem pega e devolve");
            ui.add_space(4.0);
            ui.checkbox(&mut item.packed, RichText::new("conferido / separado").color(p.muted));
            w::field_label(ui, "notas", p);
            w::textarea(ui, &mut item.notes, "acessórios, seguro, condição", 3);
            ui.add_space(12.0);
            if kit::quiet(ui, Some(icons::TRASH_2), "excluir item", p).clicked() {
                let label = if item.name.trim().is_empty() {
                    "este equipamento".to_string()
                } else {
                    format!("\"{}\"", super::short(&item.name, 40))
                };
                self.ask_confirm(
                    ConfirmAction::Equipment(id),
                    format!("excluir {label}?"),
                    "o item sai da lista de equipamentos.",
                );
            }
        } else if kit::primary_icon(ui, icons::PLUS, "novo item", p).clicked() {
            let id = proj.add_equipment();
            self.selected_equipment = Some(id);
        }
        ui.add_space(14.0);
        w::hairline(ui, p);
        ui.add_space(10.0);
        self.doc_help_ui(ui, DocKind::Equipment, vault, p, out);
    }

    // ── elenco / autorizações de imagem ────────────────────────────────────

    pub(super) fn talent_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        _out: &mut Vec<FilmOut>,
    ) {
        let total = proj.cast.len();
        let signed = proj.cast.iter().filter(|c| c.release_signed).count();
        let subtitle = if total == 0 {
            "quem interpreta cada personagem e a autorização de imagem assinada — com responsável legal quando for menor.".to_string()
        } else {
            format!("{total} integrante(s) · {signed} autorização(ões) assinada(s)")
        };
        let mut add = false;
        w::section_header(
            ui,
            Section::Talent.kicker(),
            "autorizações de imagem",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "novo integrante", p).clicked() {
                    add = true;
                }
            },
        );
        if add {
            let id = proj.add_cast();
            self.selected_cast = Some(id);
        }
        if total == 0 {
            w::empty_state(
                ui,
                icons::USERS,
                "nenhum integrante do elenco ainda.",
                "adicione o elenco, relacione personagem, cenas e diárias e marque a autorização de imagem como assinada antes de gravar.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::PLUS, "primeiro integrante", p).clicked() {
                        add = true;
                    }
                },
            );
            if add {
                let id = proj.add_cast();
                self.selected_cast = Some(id);
            }
            return;
        }
        let days_len = proj.days.len();
        for i in 0..proj.cast.len() {
            let id = proj.cast[i].id.clone();
            let selected = self.selected_cast.as_deref() == Some(id.as_str());
            let member = &proj.cast[i];
            let name = if member.name.trim().is_empty() {
                "(sem nome)"
            } else {
                member.name.trim()
            };
            let mut clicked = false;
            egui::Frame::new()
                .fill(if selected { p.accent_soft } else { p.bg_secondary })
                .stroke(Stroke::new(
                    1.0_f32,
                    if selected { p.accent_strong } else { p.border },
                ))
                .corner_radius(9)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let title = ui.add(
                            egui::Label::new(
                                RichText::new(name)
                                    .font(kit::medium(13.0))
                                    .color(if member.name.trim().is_empty() {
                                        p.faint
                                    } else {
                                        p.text
                                    }),
                            )
                            .sense(Sense::click()),
                        );
                        if title.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if title.clicked() {
                            clicked = true;
                        }
                        if !member.character.trim().is_empty() {
                            ui.label(
                                RichText::new(format!("— {}", member.character.trim()))
                                    .font(FontId::proportional(12.0))
                                    .color(p.muted),
                            );
                        }
                        w::badge(
                            ui,
                            if member.release_signed {
                                "release assinado"
                            } else {
                                "release pendente"
                            },
                            if member.release_signed { w::VERDE } else { w::FERRUGEM },
                            p,
                        );
                        if member.minor {
                            w::badge(ui, "menor", w::AMEIXA, p);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::icon_button_sized(
                                ui,
                                icons::PEN_LINE,
                                "editar integrante",
                                selected,
                                p,
                                26.0,
                                12.0,
                            )
                            .clicked()
                            {
                                clicked = true;
                            }
                        });
                    });
                    let mut meta: Vec<String> = Vec::new();
                    if !member.scenes.is_empty() {
                        meta.push(format!("cenas {}", join_u32(&member.scenes)));
                    }
                    if !member.days.is_empty() {
                        meta.push(format!("{} diária(s)", member.days.len()));
                    }
                    if !member.contact.trim().is_empty() {
                        meta.push(member.contact.trim().to_string());
                    }
                    if days_len > 0 && member.days.is_empty() && !member.scenes.is_empty() {
                        meta.push("sem diária marcada".into());
                    }
                    if !meta.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(meta.join(" · "))
                                    .font(FontId::proportional(11.0))
                                    .color(p.muted),
                            )
                            .wrap(),
                        );
                    }
                });
            if clicked {
                self.selected_cast = Some(id);
            }
            ui.add_space(6.0);
        }
    }

    pub(super) fn talent_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let mut close = false;
        let heading = self
            .selected_cast
            .as_ref()
            .and_then(|id| proj.cast.iter().find(|c| &c.id == id))
            .map(|c| {
                if c.name.trim().is_empty() {
                    "novo integrante".to_string()
                } else {
                    super::short(&c.name, 26)
                }
            })
            .unwrap_or_else(|| "elenco".into());
        w::inspector_head(ui, "elenco · inspetor", &heading, p, &mut close);
        if close {
            self.show_inspector = false;
        }
        let selected = self
            .selected_cast
            .clone()
            .filter(|id| proj.cast.iter().any(|c| &c.id == id));
        if let Some(id) = selected {
            let scene_numbers: Vec<u32> = {
                let mut v: Vec<u32> = proj
                    .script
                    .scenes
                    .iter()
                    .map(|s| s.number)
                    .chain(proj.shots.iter().map(|s| s.scene))
                    .collect();
                v.sort_unstable();
                v.dedup();
                v
            };
            let days: Vec<(String, String)> = proj
                .days
                .iter()
                .map(|d| (d.id.clone(), d.label.clone()))
                .collect();
            let cur = proj.budget_doc.currency.trim().to_string();
            let Some(member) = proj.cast_mut(&id) else {
                return;
            };
            w::field_label(ui, "nome", p);
            w::input(ui, &mut member.name, "nome do intérprete");
            w::field_label(ui, "personagem", p);
            w::input(ui, &mut member.character, "personagem");
            w::field_label(ui, "contato", p);
            w::input(ui, &mut member.contact, "telefone, e-mail");
            w::field_label(ui, "agente / representante", p);
            w::input(ui, &mut member.agent, "opcional");
            ui.columns(2, |cols| {
                w::field_label(&mut cols[0], "cachê", p);
                cols[0].add(
                    egui::DragValue::new(&mut member.fee)
                        .range(0.0..=1_000_000_000.0)
                        .speed(10.0)
                        .custom_formatter(|n, _| film::money_label(&cur, n)),
                );
                w::field_label(&mut cols[1], "menor de idade", p);
                cols[1].checkbox(&mut member.minor, "sim");
            });
            if !scene_numbers.is_empty() {
                w::field_label(ui, "cenas em que aparece", p);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for n in &scene_numbers {
                        let on = member.scenes.contains(n);
                        if kit::chip(ui, None, &format!("cena {n}"), on, p).clicked() {
                            if on {
                                member.scenes.retain(|x| x != n);
                            } else {
                                member.scenes.push(*n);
                                member.scenes.sort_unstable();
                            }
                        }
                    }
                });
            }
            if !days.is_empty() {
                w::field_label(ui, "diárias convocadas", p);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for (did, label) in &days {
                        let on = member.days.contains(did);
                        if kit::chip(ui, None, label, on, p).clicked() {
                            if on {
                                member.days.retain(|x| x != did);
                            } else {
                                member.days.push(did.clone());
                            }
                        }
                    }
                });
            }
            ui.add_space(8.0);
            w::hairline(ui, p);
            ui.add_space(6.0);
            w::micro(ui, "autorização de imagem", p);
            ui.checkbox(
                &mut member.release_signed,
                RichText::new("autorização assinada").color(p.text),
            );
            w::field_label(ui, "data da assinatura", p);
            w::input(ui, &mut member.release_date, "AAAA-MM-DD");
            if member.minor || !member.guardian.trim().is_empty() {
                w::field_label(ui, "responsável legal", p);
                w::input(ui, &mut member.guardian, "nome do responsável");
            }
            w::field_label(ui, "termos especiais", p);
            w::textarea(
                ui,
                &mut member.terms,
                "vazio = texto padrão da autorização",
                3,
            );
            w::field_label(ui, "notas", p);
            w::textarea(ui, &mut member.notes, "restrições, disponibilidade", 2);
            ui.add_space(12.0);
            if kit::quiet(ui, Some(icons::TRASH_2), "excluir integrante", p).clicked() {
                let label = if member.name.trim().is_empty() {
                    "este integrante".to_string()
                } else {
                    format!("\"{}\"", super::short(&member.name, 40))
                };
                self.ask_confirm(
                    ConfirmAction::Cast(id),
                    format!("excluir {label}?"),
                    "o integrante sai do elenco e das autorizações.",
                );
            }
        } else if kit::primary_icon(ui, icons::PLUS, "novo integrante", p).clicked() {
            let id = proj.add_cast();
            self.selected_cast = Some(id);
        }
        ui.add_space(14.0);
        w::hairline(ui, p);
        ui.add_space(10.0);
        self.doc_help_ui(ui, DocKind::Talent, vault, p, out);
    }

    // ── equipe / memorandos ────────────────────────────────────────────────

    pub(super) fn crew_ui(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        _vault: &Vault,
        _out: &mut Vec<FilmOut>,
    ) {
        let total = proj.crew.len();
        let signed = proj.crew.iter().filter(|m| m.signed).count();
        let subtitle = if total == 0 {
            "quem faz cada função, por quantos dias e por quanto, com crédito, equipamento próprio e memorando assinado.".to_string()
        } else {
            format!("{total} membro(s) · {signed} memorando(s) assinado(s)")
        };
        let mut add = false;
        w::section_header(
            ui,
            Section::Crew.kicker(),
            "memorandos de equipe",
            &subtitle,
            p,
            |ui| {
                if kit::primary_icon(ui, icons::PLUS, "novo membro", p).clicked() {
                    add = true;
                }
            },
        );
        if add {
            let id = proj.add_crew();
            self.selected_crew = Some(id);
        }
        if total == 0 {
            w::empty_state(
                ui,
                icons::CONTACT,
                "nenhum membro da equipe ainda.",
                "adicione função, contato, datas, cachê e crédito; marque o memorando como assinado antes da gravação.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::PLUS, "primeiro membro", p).clicked() {
                        add = true;
                    }
                },
            );
            if add {
                let id = proj.add_crew();
                self.selected_crew = Some(id);
            }
            return;
        }
        let cur = proj.budget_doc.currency.trim().to_string();
        for i in 0..proj.crew.len() {
            let id = proj.crew[i].id.clone();
            let selected = self.selected_crew.as_deref() == Some(id.as_str());
            let member = &proj.crew[i];
            let name = if member.name.trim().is_empty() {
                "(sem nome)"
            } else {
                member.name.trim()
            };
            let mut clicked = false;
            egui::Frame::new()
                .fill(if selected { p.accent_soft } else { p.bg_secondary })
                .stroke(Stroke::new(
                    1.0_f32,
                    if selected { p.accent_strong } else { p.border },
                ))
                .corner_radius(9)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let title = ui.add(
                            egui::Label::new(
                                RichText::new(name)
                                    .font(kit::medium(13.0))
                                    .color(if member.name.trim().is_empty() {
                                        p.faint
                                    } else {
                                        p.text
                                    }),
                            )
                            .sense(Sense::click()),
                        );
                        if title.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if title.clicked() {
                            clicked = true;
                        }
                        if !member.role.trim().is_empty() {
                            ui.label(
                                RichText::new(format!("— {}", member.role.trim()))
                                    .font(FontId::proportional(12.0))
                                    .color(p.muted),
                            );
                        }
                        w::badge(
                            ui,
                            if member.signed {
                                "memorando assinado"
                            } else {
                                "memorando pendente"
                            },
                            if member.signed { w::VERDE } else { w::FERRUGEM },
                            p,
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::icon_button_sized(
                                ui,
                                icons::PEN_LINE,
                                "editar membro",
                                selected,
                                p,
                                26.0,
                                12.0,
                            )
                            .clicked()
                            {
                                clicked = true;
                            }
                        });
                    });
                    let mut meta: Vec<String> = Vec::new();
                    if member.days > 0 {
                        meta.push(format!("{} dia(s)", member.days));
                    }
                    if member.rate > 0.0 {
                        meta.push(film::money_label(&cur, member.rate));
                    }
                    if !member.contact.trim().is_empty() {
                        meta.push(member.contact.trim().to_string());
                    }
                    if !member.start_date.trim().is_empty() {
                        let end = if member.end_date.trim().is_empty() {
                            String::new()
                        } else {
                            format!(" → {}", member.end_date.trim())
                        };
                        meta.push(format!("{}{end}", member.start_date.trim()));
                    }
                    if !meta.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(meta.join(" · "))
                                    .font(FontId::proportional(11.0))
                                    .color(p.muted),
                            )
                            .wrap(),
                        );
                    }
                });
            if clicked {
                self.selected_crew = Some(id);
            }
            ui.add_space(6.0);
        }
    }

    pub(super) fn crew_inspector(
        &mut self,
        ui: &mut egui::Ui,
        proj: &mut FilmProject,
        p: Palette,
        vault: &Vault,
        out: &mut Vec<FilmOut>,
    ) {
        let mut close = false;
        let heading = self
            .selected_crew
            .as_ref()
            .and_then(|id| proj.crew.iter().find(|m| &m.id == id))
            .map(|m| {
                if m.name.trim().is_empty() {
                    "novo membro".to_string()
                } else {
                    super::short(&m.name, 26)
                }
            })
            .unwrap_or_else(|| "equipe".into());
        w::inspector_head(ui, "equipe · inspetor", &heading, p, &mut close);
        if close {
            self.show_inspector = false;
        }
        let selected = self
            .selected_crew
            .clone()
            .filter(|id| proj.crew.iter().any(|m| &m.id == id));
        if let Some(id) = selected {
            let cur = proj.budget_doc.currency.trim().to_string();
            let Some(member) = proj.crew_mut(&id) else {
                return;
            };
            w::field_label(ui, "nome", p);
            w::input(ui, &mut member.name, "nome");
            w::field_label(ui, "função", p);
            w::input(ui, &mut member.role, "direção de fotografia, som…");
            w::field_label(ui, "contato", p);
            w::input(ui, &mut member.contact, "telefone, e-mail");
            ui.columns(2, |cols| {
                w::field_label(&mut cols[0], "cachê", p);
                cols[0].add(
                    egui::DragValue::new(&mut member.rate)
                        .range(0.0..=1_000_000_000.0)
                        .speed(10.0)
                        .custom_formatter(|n, _| film::money_label(&cur, n)),
                );
                w::field_label(&mut cols[1], "dias", p);
                cols[1].add(
                    egui::DragValue::new(&mut member.days)
                        .range(0..=3650)
                        .speed(0.25),
                );
            });
            ui.columns(2, |cols| {
                w::field_label(&mut cols[0], "início", p);
                w::input(&mut cols[0], &mut member.start_date, "AAAA-MM-DD");
                w::field_label(&mut cols[1], "fim", p);
                w::input(&mut cols[1], &mut member.end_date, "AAAA-MM-DD");
            });
            w::field_label(ui, "atribuições", p);
            w::textarea(ui, &mut member.duties, "o que faz, a quem responde", 2);
            w::field_label(ui, "crédito", p);
            w::input(ui, &mut member.credit, "como aparece nos créditos");
            w::field_label(ui, "equipamento próprio", p);
            w::input(ui, &mut member.kit, "o que traz e quem cuida");
            w::field_label(ui, "notas", p);
            w::textarea(ui, &mut member.notes, "condições, disponibilidade", 2);
            ui.add_space(8.0);
            w::hairline(ui, p);
            ui.add_space(6.0);
            w::micro(ui, "memorando de equipe", p);
            ui.checkbox(
                &mut member.signed,
                RichText::new("memorando assinado").color(p.text),
            );
            w::field_label(ui, "data da assinatura", p);
            w::input(ui, &mut member.signed_date, "AAAA-MM-DD");
            ui.add_space(12.0);
            if kit::quiet(ui, Some(icons::TRASH_2), "excluir membro", p).clicked() {
                let label = if member.name.trim().is_empty() {
                    "este membro".to_string()
                } else {
                    format!("\"{}\"", super::short(&member.name, 40))
                };
                self.ask_confirm(
                    ConfirmAction::Crew(id),
                    format!("excluir {label}?"),
                    "o membro sai da equipe e dos memorandos.",
                );
            }
        } else if kit::primary_icon(ui, icons::PLUS, "novo membro", p).clicked() {
            let id = proj.add_crew();
            self.selected_crew = Some(id);
        }
        ui.add_space(14.0);
        w::hairline(ui, p);
        ui.add_space(10.0);
        self.doc_help_ui(ui, DocKind::Crew, vault, p, out);
    }
}

// ── auxiliares de tela e modelo ────────────────────────────────────────────

fn doc_guide_title(sec: Section, kind: Option<DocKind>) -> String {
    match kind {
        Some(k) => format!("{} · {}", sec.label(), guide(k).next),
        None => sec.label().to_string(),
    }
}

fn short_path(path: &str, max: usize) -> String {
    let p = path.trim();
    if p.chars().count() <= max {
        return p.to_string();
    }
    let tail: String = p.chars().rev().take(max.saturating_sub(1)).collect::<String>().chars().rev().collect();
    format!("…{tail}")
}

fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    if (v - v.round()).abs() < 0.0005 {
        format!("{}", v.round() as i64)
    } else {
        let mut s = format!("{v:.2}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

fn join_u32(v: &[u32]) -> String {
    v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")
}

fn summary_stat(ui: &mut egui::Ui, label: &str, value: &str, p: Palette, color: Color32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).font(kit::medium(10.0)).color(p.faint));
        ui.label(RichText::new(value).font(kit::bold(16.0)).color(color));
    });
}

/// Desenha uma categoria da decupagem com seus chips e devolve o índice a
/// remover, se o usuário clicou no x.
fn breakdown_list_ui(ui: &mut egui::Ui, label: &str, items: &[String], p: Palette) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    let mut remove = None;
    ui.add_space(4.0);
    ui.label(RichText::new(label).font(kit::medium(11.0)).color(p.faint));
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
        for (i, item) in items.iter().enumerate() {
            egui::Frame::new()
                .fill(p.bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(9, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(item)
                                .font(FontId::proportional(11.5))
                                .color(p.text),
                        );
                        if kit::icon_button_sized(ui, icons::X, "remover", false, p, 18.0, 9.0)
                            .clicked()
                        {
                            remove = Some(i);
                        }
                    });
                });
        }
    });
    remove
}

fn push_breakdown(b: &mut film::SceneBreakdown, cat: usize, value: &str) {
    let target = match cat {
        0 => &mut b.cast,
        1 => &mut b.props,
        2 => &mut b.wardrobe,
        3 => &mut b.makeup,
        4 => &mut b.extras,
        5 => &mut b.stunts,
        6 => &mut b.vehicles,
        7 => &mut b.animals,
        8 => &mut b.sound,
        _ => &mut b.equipment,
    };
    if !target.iter().any(|x| film::fold(x) == film::fold(value)) {
        target.push(value.to_string());
    }
}

fn frame_image_ui(
    ui: &mut egui::Ui,
    vault: &Vault,
    image_rel: &str,
    width: f32,
    cache: &mut HashMap<String, Option<(TextureHandle, Vec2)>>,
    select: &mut Option<String>,
    frame_id: &str,
    p: Palette,
) {
    let tex = load_frame_tex(ui.ctx(), vault, image_rel, cache);
    let resp = match tex {
        Some((tex, orig)) => {
            let w = width.max(120.0);
            let h = if orig.x > 0.0 {
                (w * orig.y / orig.x).clamp(60.0, 320.0)
            } else {
                w * 9.0 / 16.0
            };
            let size = egui::vec2(w, h);
            ui.add(
                egui::Image::new(egui::load::SizedTexture::new(tex.id(), size))
                    .corner_radius(7.0)
                    .sense(Sense::click()),
            )
        }
        None => {
            let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 140.0), Sense::click());
            ui.painter().rect(
                rect,
                7.0,
                mix(p.bg, p.text, 0.04),
                Stroke::new(1.0_f32, p.border),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "imagem indisponível",
                kit::medium(11.5),
                p.faint,
            );
            r
        }
    };
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *select = Some(frame_id.to_string());
    }
}

fn load_frame_tex(
    ctx: &egui::Context,
    vault: &Vault,
    image_rel: &str,
    cache: &mut HashMap<String, Option<(TextureHandle, Vec2)>>,
) -> Option<(TextureHandle, Vec2)> {
    if image_rel.trim().is_empty() {
        return None;
    }
    if let Some(hit) = cache.get(image_rel) {
        return hit.clone();
    }
    let loaded = image::open(vault.abs(image_rel)).ok().map(|img| {
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        let color = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw());
        let tex = ctx.load_texture(
            format!("film-storyboard:{image_rel}"),
            color,
            egui::TextureOptions::LINEAR,
        );
        (tex, Vec2::new(w as f32, h as f32))
    });
    cache.insert(image_rel.to_string(), loaded.clone());
    loaded
}

fn frame_fields_ui(
    ui: &mut egui::Ui,
    frame: &mut StoryboardFrame,
    shots: &[(String, String)],
    select: &mut Option<String>,
    ask_delete: &mut Option<(String, u32)>,
    p: Palette,
) {
    let fid = frame.id.clone();
    ui.horizontal(|ui| {
        w::badge(ui, &format!("quadro {}", frame.number), w::AZUL_SOMBRA, p);
        ui.label(RichText::new("cena").font(kit::medium(11.0)).color(p.faint));
        if ui
            .add(
                egui::DragValue::new(&mut frame.scene)
                    .range(1..=9999)
                    .speed(0.1),
            )
            .changed()
        {
            *select = Some(fid.clone());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::icon_button_sized(
                ui,
                icons::TRASH_2,
                "excluir quadro do storyboard",
                false,
                p,
                26.0,
                12.0,
            )
            .clicked()
            {
                *ask_delete = Some((fid.clone(), frame.number));
            }
        });
    });
    w::field_label(ui, "tamanho do plano", p);
    let presets: Vec<String> = STORYBOARD_SHOTS.iter().map(|s| s.to_string()).collect();
    let size_resp = w::input_presets(
        ui,
        &format!("sb-size-{fid}"),
        &mut frame.shot_size,
        "wide shot, close shot, close-up…",
        &presets,
        p,
    );
    if size_resp.changed() {
        *select = Some(fid.clone());
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for label in ["wide shot", "medium shot", "close shot", "close-up", "insert"] {
            let on = frame.shot_size.trim().eq_ignore_ascii_case(label);
            if kit::chip(ui, None, label, on, p).clicked() {
                frame.shot_size = if on { String::new() } else { label.to_string() };
                *select = Some(fid.clone());
            }
        }
    });
    w::field_label(ui, "rótulo do quadro (opcional)", p);
    let r = w::input(ui, &mut frame.name, "ex.: abertura, olhar, corredor");
    if r.changed() {
        *select = Some(fid.clone());
    }
    w::field_label(ui, "descrição / ação", p);
    let r = w::textarea(
        ui,
        &mut frame.description,
        "o que acontece no quadro — ação, enquadramento, movimento…",
        3,
    );
    if r.changed() {
        *select = Some(fid.clone());
    }
    w::field_label(ui, "diálogo", p);
    let r = w::textarea(ui, &mut frame.dialogue, "fala ou narração do plano", 1);
    if r.changed() {
        *select = Some(fid.clone());
    }
    ui.columns(2, |cols| {
        w::field_label(&mut cols[0], "câmera", p);
        if w::input(&mut cols[0], &mut frame.camera, "lente, movimento").changed() {
            *select = Some(fid.clone());
        }
        w::field_label(&mut cols[1], "som", p);
        if w::input(&mut cols[1], &mut frame.sound, "diálogo, ruído, música").changed() {
            *select = Some(fid.clone());
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("duração").font(kit::medium(11.0)).color(p.faint));
        ui.add(
            egui::DragValue::new(&mut frame.duration_sec)
                .range(0.0..=600.0)
                .speed(0.05)
                .suffix(" s"),
        );
        ui.add_space(8.0);
        ui.label(RichText::new("plano").font(kit::medium(11.0)).color(p.faint));
        let current = shots
            .iter()
            .find(|(id, _)| id == &frame.shot_id)
            .map(|(_, label)| format!("plano {label}"))
            .unwrap_or_else(|| "sem plano".into());
        egui::ComboBox::from_id_salt(format!("sb-shot-{fid}"))
            .selected_text(RichText::new(current).font(FontId::proportional(11.5)).color(p.text))
            .width(120.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut frame.shot_id, String::new(), "sem plano");
                for (id, label) in shots {
                    ui.selectable_value(
                        &mut frame.shot_id,
                        id.clone(),
                        format!("plano {label} · {}", super::short(label, 8)),
                    );
                }
            });
    });
    w::field_label(ui, "notas", p);
    let r = w::input(ui, &mut frame.notes, "continuidade, efeito, referência");
    if r.changed() {
        *select = Some(fid);
    }
}
