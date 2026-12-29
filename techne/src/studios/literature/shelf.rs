//! The native shelf of the letter studio: one editorial landing with the
//! selected book up close, the cast, the last fourteen days of writing, the
//! shelf itself grouped by series and the native creation/import actions.

use super::style;
use super::{BookTool, Dialog, NewBookForm, NewChapterForm, NewCharacterForm};
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Rect, RichText, Sense, Stroke};
use techne_core::scriptorium::book;
use techne_core::scriptorium::fmt_n;

#[derive(Default)]
pub struct ShelfState {
    pub query: String,
}

enum Act {
    Select(String),
    Open(String, BookTool, bool),
    NewBook,
    NewChapter(String),
    NewCharacter(String),
    Import,
    ExportText(String),
    ExportBook(String),
}

struct CastPreview {
    name: String,
    role: String,
    color: String,
}

impl App {
    pub(super) fn shelf_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let rows = self.letter_books();
        let (streak, today_words, days, last_book) = match self.sc.as_ref() {
            Some(sc) => (
                sc.settings.streak(),
                sc.settings.today_words(None),
                sc.settings.last_days(14),
                sc.settings.str("ultimoLivro", ""),
            ),
            None => (0, 0, Vec::new(), String::new()),
        };
        if rows.is_empty() {
            st.literature.library.selected = None;
            let act = self.shelf_empty_ui(st, ui, p);
            self.shelf_apply(st, act);
            return;
        }
        let current = st.literature.library.selected.clone();
        let sel = if current
            .as_ref()
            .is_some_and(|s| rows.iter().any(|(b, _)| &b.path == s))
        {
            current.unwrap()
        } else if !last_book.is_empty() && rows.iter().any(|(b, _)| b.path == last_book) {
            last_book
        } else {
            rows[0].0.path.clone()
        };
        if st.literature.library.selected.as_deref() != Some(sel.as_str()) {
            self.letter_select(st, &sel);
        }

        let mut act: Option<Act> = None;
        let mut clear_query = false;
        let mut enter_continue = false;

        {
            let Some(vault) = self.vault.as_ref() else {
                return;
            };
            let caches = &mut self.caches;
            let query = &mut st.literature.shelf.query;
            egui::ScrollArea::vertical()
                .id_salt("letter-shelf")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail = ui.available_width();
                    let w = (avail - 48.0).clamp(260.0, 1080.0).min(avail);
                    let pad = ((avail - w) / 2.0).max(0.0);
                    ui.add_space(24.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(pad);
                        ui.vertical(|ui| {
                            ui.set_width(w);

                            // ── masthead ────────────────────────────────────
                            ui.horizontal(|ui| {
                                let compact = w < 900.0;
                                let search_w = if compact { 170.0 } else { 210.0 };
                                let right_reserved = search_w + 300.0;
                                let left_w = (ui.available_width() - right_reserved).max(150.0);
                                ui.vertical(|ui| {
                                    ui.set_width(left_w);
                                    ui.spacing_mut().item_spacing.y = 4.0;
                                    kit::eyebrow(ui, "letter studio", p);
                                    ui.label(
                                        RichText::new("Estante")
                                            .font(kit::serif(34.0))
                                            .color(p.text),
                                    );
                                    let total: usize = rows.iter().map(|(_, s)| s.words).sum();
                                    let sub = format!(
                                        "{} {} · {} palavras · {} hoje · {} {} seguidos",
                                        rows.len(),
                                        if rows.len() == 1 { "livro" } else { "livros" },
                                        fmt_n(total as i64),
                                        fmt_n(today_words),
                                        streak,
                                        if streak == 1 { "dia" } else { "dias" }
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(sub).size(12.5).color(p.muted),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        if kit::button(ui, Some(icons::PLUS), "Novo livro", p)
                                            .clicked()
                                        {
                                            act = Some(Act::NewBook);
                                        }
                                        let more = kit::icon_button(
                                            ui,
                                            icons::ELLIPSIS,
                                            "Exportar pacotes .ttext / .tbook",
                                            false,
                                            p,
                                        );
                                        egui::Popup::from_toggle_button_response(&more)
                                            .close_behavior(
                                                egui::PopupCloseBehavior::CloseOnClick,
                                            )
                                            .show(|ui| {
                                                ui.set_min_width(200.0);
                                                if kit::menu_item(
                                                    ui,
                                                    icons::FILE_TEXT,
                                                    "Exportar .ttext",
                                                    p,
                                                ) {
                                                    act = Some(Act::ExportText(sel.clone()));
                                                }
                                                if kit::menu_item(
                                                    ui,
                                                    icons::BOOK,
                                                    "Exportar .tbook",
                                                    p,
                                                ) {
                                                    act = Some(Act::ExportBook(sel.clone()));
                                                }
                                                kit::menu_sep(ui, p);
                                                if kit::menu_item(
                                                    ui,
                                                    icons::FOLDER_OPEN,
                                                    "Importar texto…",
                                                    p,
                                                ) {
                                                    act = Some(Act::Import);
                                                }
                                            });
                                        if kit::quiet(ui, Some(icons::FOLDER_OPEN), "Importar", p)
                                            .on_hover_text(
                                                "Importar .ttext, .tbook, .docx, .odt, .txt, .md ou .html",
                                            )
                                            .clicked()
                                        {
                                            act = Some(Act::Import);
                                        }
                                        ui.allocate_ui(vec2(search_w, 32.0), |ui| {
                                            kit::search_field(
                                                ui,
                                                query,
                                                "Buscar livro, autor, série…",
                                                p,
                                            );
                                        });
                                    },
                                );
                            });
                            ui.add_space(16.0);
                            kit::hairline(ui, p);
                            ui.add_space(24.0);

                            // ── spotlight of the selected book ─────────────
                            if let Some((b, stats)) = rows.iter().find(|(b, _)| b.path == sel) {
                                let cast: Vec<CastPreview> = {
                                    let mut out = Vec::new();
                                    if let Ok(ix) = vault.index.read() {
                                        for path in book::characters(&ix, b) {
                                            let name = path
                                                .rsplit('/')
                                                .next()
                                                .unwrap_or(&path)
                                                .trim_end_matches(".md")
                                                .to_string();
                                            let pg = ix.page(&path);
                                            let role = pg
                                                .and_then(|p| p.yaml.get("papel"))
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("")
                                                .to_string();
                                            let color = pg
                                                .and_then(|p| p.yaml.get("cor"))
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("")
                                                .to_string();
                                            out.push(CastPreview { name, role, color });
                                        }
                                    }
                                    out
                                };

                                let mut cover_click = false;
                                ui.horizontal_top(|ui| {
                                    let r = style::cover_art(
                                        ui,
                                        vault,
                                        caches,
                                        b,
                                        vec2(156.0, 234.0),
                                        true,
                                        p,
                                    );
                                    cover_click = r.clicked();
                                    let _ = r.on_hover_text("Abrir o livro");
                                    ui.add_space(24.0);
                                    ui.vertical(|ui| {
                                        let right_w = (ui.available_width() - 4.0).max(240.0);
                                        ui.set_width(right_w);
                                        ui.spacing_mut().item_spacing.y = 4.0;

                                        let serie = if b.serie.trim().is_empty() {
                                            String::new()
                                        } else {
                                            format!(
                                                "{}{}",
                                                b.serie.trim(),
                                                if b.volume.trim().is_empty() {
                                                    String::new()
                                                } else {
                                                    format!(" · volume {}", b.volume.trim())
                                                }
                                            )
                                        };
                                        if !serie.is_empty() {
                                            kit::eyebrow(ui, &serie, p);
                                            ui.add_space(2.0);
                                        }
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(if b.title.is_empty() {
                                                    "Sem título"
                                                } else {
                                                    &b.title
                                                })
                                                .font(kit::serif(30.0))
                                                .color(p.text),
                                            )
                                            .wrap(),
                                        );
                                        let genre = b
                                            .fm
                                            .get("genero")
                                            .and_then(|g| g.as_str())
                                            .unwrap_or("");
                                        let mut by: Vec<String> = [
                                            b.author.as_str().to_string(),
                                            genre.to_string(),
                                        ]
                                        .into_iter()
                                        .filter(|s| !s.is_empty())
                                        .collect();
                                        by.push(format!(
                                            "editado em {}",
                                            crate::sc::fmt_date(b.modified)
                                        ));
                                        ui.label(
                                            RichText::new(by.join(" · ")).size(12.5).color(p.muted),
                                        );
                                        ui.add_space(12.0);

                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 28.0;
                                            for (n, l) in [
                                                (stats.words, "palavras"),
                                                (stats.chapters, "capítulos"),
                                                (stats.scenes, "cenas"),
                                                (stats.characters, "personagens"),
                                            ] {
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing.y = 0.0;
                                                    ui.label(
                                                        RichText::new(fmt_n(n as i64))
                                                            .font(FontId::monospace(19.0))
                                                            .color(p.text),
                                                    );
                                                    ui.label(
                                                        RichText::new(l).size(11.0).color(p.faint),
                                                    );
                                                });
                                            }
                                        });
                                        if b.goal > 0 {
                                            ui.add_space(12.0);
                                            let frac =
                                                stats.words as f32 / b.goal.max(1) as f32;
                                            let pw =
                                                (right_w - 8.0).clamp(120.0, 380.0);
                                            progress(ui, frac, pw, p);
                                            ui.add_space(4.0);
                                            let mut extra = String::new();
                                            if let Ok(d) = chrono::NaiveDate::parse_from_str(
                                                b.deadline.get(..10).unwrap_or(""),
                                                "%Y-%m-%d",
                                            ) {
                                                let days_left = (d
                                                    - chrono::Local::now().date_naive())
                                                .num_days();
                                                if days_left > 0 {
                                                    extra = format!(
                                                        " · faltam {days_left} dias, {} palavras por dia",
                                                        fmt_n((b.goal - stats.words as i64)
                                                            .max(0)
                                                            / days_left)
                                                    );
                                                } else {
                                                    extra = " · prazo vencido".into();
                                                }
                                            }
                                            ui.label(
                                                RichText::new(format!(
                                                    "{:.0}% de {} palavras{extra}",
                                                    (frac * 100.0).min(100.0),
                                                    fmt_n(b.goal)
                                                ))
                                                .size(11.0)
                                                .color(p.faint),
                                            );
                                        }
                                        ui.add_space(12.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                                            if kit::primary_icon(
                                                ui,
                                                icons::FEATHER,
                                                "Continuar escrevendo",
                                                p,
                                            )
                                            .on_hover_text("Abre o último capítulo editado")
                                            .clicked()
                                            {
                                                act = Some(Act::Open(
                                                    b.path.clone(),
                                                    BookTool::Manuscript,
                                                    true,
                                                ));
                                            }
                                            if kit::button(
                                                ui,
                                                Some(icons::FILE_PLUS),
                                                "Capítulo",
                                                p,
                                            )
                                            .clicked()
                                            {
                                                act = Some(Act::NewChapter(b.path.clone()));
                                            }
                                            if kit::button(ui, Some(icons::USERS), "Elenco", p)
                                                .on_hover_text("Abrir o elenco do livro")
                                                .clicked()
                                            {
                                                act = Some(Act::Open(
                                                    b.path.clone(),
                                                    BookTool::Cast,
                                                    false,
                                                ));
                                            }
                                            if kit::button(
                                                ui,
                                                Some(icons::USER_PLUS),
                                                "Personagem",
                                                p,
                                            )
                                            .clicked()
                                            {
                                                act = Some(Act::NewCharacter(b.path.clone()));
                                            }
                                        });
                                        ui.add_space(12.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                            ui.label(
                                                RichText::new("abrir em")
                                                    .size(11.0)
                                                    .color(p.faint),
                                            );
                                            for (tool, glyph, label) in BookTool::ALL {
                                                if tool == BookTool::Manuscript {
                                                    continue;
                                                }
                                                if kit::chip(ui, Some(glyph), label, false, p)
                                                    .clicked()
                                                {
                                                    act = Some(Act::Open(
                                                        b.path.clone(),
                                                        tool,
                                                        false,
                                                    ));
                                                }
                                            }
                                        });
                                    });
                                });
                                if cover_click {
                                    act = Some(Act::Open(
                                        b.path.clone(),
                                        BookTool::Manuscript,
                                        false,
                                    ));
                                }

                                // ── cast + last fourteen days ────────────
                                ui.add_space(24.0);
                                kit::hairline(ui, p);
                                ui.add_space(24.0);
                                let band_w = ui.available_width();
                                if band_w >= 760.0 {
                                    let gap = 32.0;
                                    let left_w = ((band_w - gap) * 0.56).floor();
                                    let right_w = band_w - gap - left_w;
                                    ui.horizontal_top(|ui| {
                                        ui.allocate_ui_with_layout(
                                            vec2(left_w, 0.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.set_width(left_w);
                                                cast_section(
                                                    ui,
                                                    &b.path,
                                                    &cast,
                                                    left_w,
                                                    p,
                                                    &mut act,
                                                );
                                            },
                                        );
                                        ui.add_space(gap);
                                        ui.allocate_ui_with_layout(
                                            vec2(right_w, 0.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.set_width(right_w);
                                                days_section(ui, &days, right_w, p);
                                            },
                                        );
                                    });
                                } else {
                                    cast_section(ui, &b.path, &cast, band_w, p, &mut act);
                                    ui.add_space(24.0);
                                    days_section(ui, &days, band_w, p);
                                }
                            } else {
                                ui.label(
                                    RichText::new("Selecione um livro na estante.")
                                        .color(p.muted),
                                );
                            }

                            // ── the shelf grid ──────────────────────────────
                            let needle = query.trim().to_lowercase();
                            let shown: Vec<&(
                                techne_core::scriptorium::book::Book,
                                std::sync::Arc<crate::sc::BookStats>,
                            )> = rows
                                .iter()
                                .filter(|(b, _)| {
                                    if needle.is_empty() {
                                        return true;
                                    }
                                    let hay = format!(
                                        "{} {} {} {}",
                                        b.title,
                                        b.author,
                                        b.serie,
                                        b.fm.get("genero")
                                            .and_then(|g| g.as_str())
                                            .unwrap_or("")
                                    )
                                    .to_lowercase();
                                    hay.contains(&needle)
                                })
                                .collect();
                            ui.add_space(24.0);
                            kit::hairline(ui, p);
                            ui.add_space(24.0);
                            style::section_head(
                                ui,
                                "estante",
                                &format!(
                                    "{} {}",
                                    rows.len(),
                                    if rows.len() == 1 { "livro" } else { "livros" }
                                ),
                                p,
                            );
                            if shown.is_empty() {
                                ui.add_space(12.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "Nenhum livro com “{}”.",
                                            query.trim()
                                        ))
                                        .color(p.muted),
                                    );
                                    if kit::quiet(ui, None, "limpar busca", p).clicked() {
                                        clear_query = true;
                                    }
                                });
                            } else {
                                let mut groups: Vec<(
                                    String,
                                    Vec<
                                        &(
                                            techne_core::scriptorium::book::Book,
                                            std::sync::Arc<crate::sc::BookStats>,
                                        ),
                                    >,
                                )> = Vec::new();
                                for row in &shown {
                                    let k = row.0.serie.trim().to_string();
                                    match groups.iter_mut().find(|g| g.0 == k) {
                                        Some(g) => g.1.push(*row),
                                        None => groups.push((k, vec![*row])),
                                    }
                                }
                                let many = groups.len() > 1;
                                for (k, bs) in groups {
                                    if many || !k.is_empty() {
                                        ui.add_space(16.0);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(if k.is_empty() {
                                                    "Livros avulsos".to_string()
                                                } else {
                                                    k.clone()
                                                })
                                                .font(kit::medium(13.5))
                                                .color(p.text),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} {}",
                                                    bs.len(),
                                                    if bs.len() == 1 {
                                                        "livro"
                                                    } else {
                                                        "livros"
                                                    }
                                                ))
                                                .size(11.0)
                                                .color(p.faint),
                                            );
                                        });
                                    }
                                    ui.add_space(12.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(24.0, 24.0);
                                        for (b, s) in bs {
                                            let selected = b.path == sel;
                                            let mut select_now = false;
                                            let mut open_now = false;
                                            ui.allocate_ui_with_layout(
                                                vec2(128.0, 0.0),
                                                egui::Layout::top_down(egui::Align::Min),
                                                |ui| {
                                                    ui.set_width(128.0);
                                                    let c = style::cover_art(
                                                        ui,
                                                        vault,
                                                        caches,
                                                        b,
                                                        vec2(128.0, 192.0),
                                                        selected,
                                                        p,
                                                    );
                                                    if c.clicked() {
                                                        select_now = true;
                                                    }
                                                    if c.double_clicked() {
                                                        open_now = true;
                                                    }
                                                    ui.add_space(8.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(if b.title.is_empty() {
                                                                "Sem título"
                                                            } else {
                                                                &b.title
                                                            })
                                                            .font(kit::medium(12.5))
                                                            .color(p.text),
                                                        )
                                                        .truncate(),
                                                    );
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!(
                                                                "{} palavras · {} cap.",
                                                                fmt_n(s.words as i64),
                                                                s.chapters
                                                            ))
                                                            .size(11.0)
                                                            .color(p.faint),
                                                        )
                                                        .truncate(),
                                                    );
                                                    if b.goal > 0 {
                                                        ui.add_space(4.0);
                                                        progress(
                                                            ui,
                                                            s.words as f32
                                                                / b.goal.max(1) as f32,
                                                            128.0,
                                                            p,
                                                        );
                                                    }
                                                },
                                            );
                                            if select_now {
                                                act = Some(Act::Select(b.path.clone()));
                                            }
                                            if open_now {
                                                act = Some(Act::Open(
                                                    b.path.clone(),
                                                    BookTool::Manuscript,
                                                    true,
                                                ));
                                            }
                                        }
                                    });
                                }
                            }
                            ui.add_space(24.0);
                            style::hints(
                                ui,
                                &[("↵", "continuar"), ("clique", "selecionar"), ("2×", "abrir")],
                                p,
                            );
                            ui.add_space(32.0);
                        });
                    });
                });
            if st.literature.dialog.is_none() && !query_focused(ui) {
                let (esc, enter) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::Escape),
                        i.key_pressed(egui::Key::Enter) && !i.modifiers.any(),
                    )
                });
                if esc {
                    clear_query = true;
                }
                if enter && !ui.ctx().any_popup_open() {
                    enter_continue = true;
                }
            }
        }
        if clear_query {
            st.literature.shelf.query.clear();
        }
        if enter_continue && act.is_none() {
            act = Some(Act::Open(sel, BookTool::Manuscript, true));
        }
        if let Some(a) = act {
            self.shelf_apply(st, Some(a));
        }
    }

    fn shelf_empty_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui, p: Palette) -> Option<Act> {
        let mut act = None;
        let mut query = std::mem::take(&mut st.literature.shelf.query);
        egui::ScrollArea::vertical()
            .id_salt("letter-shelf-empty")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail = ui.available_width();
                let w = (avail - 48.0).clamp(260.0, 880.0).min(avail);
                let pad = ((avail - w) / 2.0).max(0.0);
                ui.add_space(22.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                kit::eyebrow(ui, "letter studio", p);
                                ui.label(
                                    RichText::new("Estante")
                                        .font(kit::serif(34.0))
                                        .color(p.text),
                                );
                                ui.label(
                                    RichText::new(
                                        "seus livros, capítulos e ferramentas de escrita",
                                    )
                                    .size(12.5)
                                    .color(p.muted),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if kit::button(ui, Some(icons::PLUS), "Novo livro", p)
                                        .clicked()
                                    {
                                        act = Some(Act::NewBook);
                                    }
                                    if kit::quiet(
                                        ui,
                                        Some(icons::FOLDER_OPEN),
                                        "Importar",
                                        p,
                                    )
                                    .clicked()
                                    {
                                        act = Some(Act::Import);
                                    }
                                    ui.allocate_ui(vec2(210.0, 32.0), |ui| {
                                        kit::search_field(ui, &mut query, "Buscar", p);
                                    });
                                },
                            );
                        });
                        ui.add_space(16.0);
                        kit::hairline(ui, p);
                        ui.add_space(24.0);
                        style::empty_state(
                            ui,
                            icons::BOOK_PLUS,
                            "Sua estante está vazia",
                            "Um livro reúne manuscrito em capítulos, elenco, enredo, mundo, trilha, capa e exportação.",
                            p,
                            |ui| {
                                if kit::primary_icon(ui, icons::PLUS, "Criar o primeiro livro", p)
                                    .clicked()
                                {
                                    act = Some(Act::NewBook);
                                }
                            },
                        );
                        ui.add_space(8.0);
                        ui.vertical_centered(|ui| {
                            if kit::quiet(ui, Some(icons::FOLDER_OPEN), "Importar um livro…", p)
                                .clicked()
                            {
                                act = Some(Act::Import);
                            }
                        });
                        ui.add_space(32.0);
                    });
                });
            });
        st.literature.shelf.query = query;
        act
    }

    fn shelf_apply(&mut self, st: &mut Studio, act: Option<Act>) {
        let Some(a) = act else { return };
        match a {
            Act::Select(path) => self.letter_select(st, &path),
            Act::Open(book, tool, cont) => {
                self.letter_open_book(st, &book, tool, cont);
            }
            Act::NewBook => {
                let author = self.letter_author();
                let folder = self
                    .sc
                    .as_ref()
                    .map(|s| s.settings.books_folder())
                    .unwrap_or_else(|| "Livros".into());
                st.literature.dialog = Some(Dialog::NewBook(NewBookForm::new(&author, &folder)));
            }
            Act::NewChapter(book) => {
                st.literature.dialog = Some(Dialog::NewChapter(NewChapterForm::new(&book)));
            }
            Act::NewCharacter(book) => {
                st.literature.dialog =
                    Some(Dialog::NewCharacter(NewCharacterForm::new(&book)));
            }
            Act::Import => self.letter_import_text_dialog(st),
            Act::ExportText(book) => self.letter_export_ttext(st, &book),
            Act::ExportBook(book) => self.letter_export_tbook(st, &book),
        }
    }
}

fn cast_section(
    ui: &mut egui::Ui,
    book_path: &str,
    cast: &[CastPreview],
    width: f32,
    p: Palette,
    act: &mut Option<Act>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        kit::eyebrow(ui, "elenco", p);
        ui.label(
            RichText::new(format!(
                "{} {}",
                cast.len(),
                if cast.len() == 1 {
                    "personagem"
                } else {
                    "personagens"
                }
            ))
            .size(11.0)
            .color(p.faint),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if kit::quiet(ui, Some(icons::USER_PLUS), "Novo personagem", p).clicked() {
                *act = Some(Act::NewCharacter(book_path.to_string()));
            }
            if kit::quiet(ui, Some(icons::USERS), "Ver elenco", p).clicked() {
                *act = Some(Act::Open(
                    book_path.to_string(),
                    BookTool::Cast,
                    false,
                ));
            }
        });
    });
    ui.add_space(8.0);
    if cast.is_empty() {
        ui.label(
            RichText::new("Nenhum personagem neste livro ainda.")
                .size(12.5)
                .color(p.muted),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Crie fichas para guardar papel, relações e detalhes do elenco.")
                .size(11.5)
                .color(p.faint),
        );
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if kit::button(ui, Some(icons::USER_PLUS), "Criar personagem", p).clicked() {
                *act = Some(Act::NewCharacter(book_path.to_string()));
            }
            if kit::button(ui, Some(icons::USERS), "Abrir elenco", p).clicked() {
                *act = Some(Act::Open(
                    book_path.to_string(),
                    BookTool::Cast,
                    false,
                ));
            }
        });
        return;
    }
    let shown = cast.len().min(4);
    for (i, c) in cast.iter().take(shown).enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let hovered = ui.rect_contains_pointer(rect);
        if hovered {
            ui.painter().rect_filled(rect, 4.0, p.bg_hover);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(vec2(6.0, 4.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            let ui = &mut child;
            style::avatar(ui, &c.name, style::hex_color(&c.color), 30.0, p);
            ui.add_space(8.0);
            let text_w = (rect.width() - 12.0 - 30.0 - 8.0).max(40.0);
            ui.allocate_ui_with_layout(
                vec2(text_w, 30.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add(
                        egui::Label::new(
                            RichText::new(&c.name)
                                .font(kit::medium(12.5))
                                .color(p.text),
                        )
                        .truncate(),
                    );
                    let role = if c.role.trim().is_empty() {
                        "sem papel definido"
                    } else {
                        c.role.trim()
                    };
                    ui.add(
                        egui::Label::new(RichText::new(role).size(11.0).color(p.faint))
                            .truncate(),
                    );
                },
            );
        }
        let hit = ui.interact(
            rect,
            ui.id().with(("letter-shelf-cast", i)),
            Sense::click(),
        );
        if hit.clicked() {
            *act = Some(Act::Open(book_path.to_string(), BookTool::Cast, false));
        }
    }
    if cast.len() > shown {
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("+ {} outros personagens", cast.len() - shown))
                .size(11.0)
                .color(p.faint),
        );
    }
}

fn days_section(ui: &mut egui::Ui, days: &[(String, i64)], width: f32, p: Palette) {
    let total: i64 = days.iter().map(|d| d.1).sum();
    style::section_head(
        ui,
        "últimos 14 dias",
        &if total > 0 {
            format!("{} palavras", fmt_n(total))
        } else {
            String::new()
        },
        p,
    );
    ui.add_space(8.0);
    if days.is_empty() {
        ui.label(
            RichText::new("Sem dados de escrita ainda.")
                .size(11.5)
                .color(p.faint),
        );
        return;
    }
    let max = days.iter().map(|d| d.1).max().unwrap_or(0).max(1) as f32;
    let h = 84.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let baseline = rect.top() + 60.0;
    ui.painter().hline(
        rect.left()..=rect.right(),
        baseline,
        Stroke::new(1.0_f32, p.border),
    );
    let col_w = (width / 14.0).max(1.0);
    for (i, (day, words)) in days.iter().enumerate() {
        let x0 = rect.left() + i as f32 * col_w;
        let cx = x0 + col_w / 2.0;
        let bar_w = (col_w * 0.42).clamp(5.0, 16.0);
        let bar_h = if *words > 0 {
            (*words as f32 / max * 50.0).clamp(4.0, 50.0)
        } else {
            2.0
        };
        let bar = Rect::from_min_max(
            pos2(cx - bar_w / 2.0, baseline - bar_h),
            pos2(cx + bar_w / 2.0, baseline),
        );
        ui.painter().rect_filled(
            bar,
            2.0,
            if *words > 0 {
                p.accent_strong
            } else {
                p.bg_active
            },
        );
        let label = day.get(8..).unwrap_or(day);
        ui.painter().text(
            pos2(cx, rect.top() + 74.0),
            Align2::CENTER_CENTER,
            label,
            FontId::monospace(10.0),
            p.faint,
        );
        let col_rect = Rect::from_min_size(pos2(x0, rect.top()), vec2(col_w, h));
        let resp = ui.interact(
            col_rect,
            ui.id().with(("letter-day", i)),
            Sense::hover(),
        );
        let d: Vec<&str> = day.split('-').rev().collect();
        let _ = resp.on_hover_text(format!("{}: {} palavras", d.join("/"), fmt_n(*words)));
    }
    if total == 0 {
        ui.add_space(4.0);
        ui.label(
            RichText::new("sem palavras registradas nos últimos 14 dias")
                .size(11.0)
                .color(p.faint),
        );
    }
}

fn query_focused(ui: &egui::Ui) -> bool {
    ui.ctx().egui_wants_keyboard_input()
}

fn progress(ui: &mut egui::Ui, frac: f32, width: f32, p: Palette) {
    let frac = if frac.is_nan() {
        0.0
    } else {
        frac.clamp(0.0, 1.0)
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(40.0), 4.0), Sense::hover());
    ui.painter().rect_filled(rect, 2.0, p.bg_active);
    if frac > 0.0 {
        let fill = egui::Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height()));
        ui.painter().rect_filled(fill, 2.0, p.accent_strong);
    }
}
