//! The native shelf of the letter studio: one editorial landing with the
//! selected book up close, the last fourteen days of writing, the shelf itself
//! grouped by series and the native creation/import actions.

use super::style;
use super::{BookTool, Dialog, NewBookForm, NewChapterForm, NewCharacterForm};
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{self, vec2, RichText, Sense};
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
                    let w = avail.min(1120.0);
                    let pad = ((avail - w) / 2.0).max(18.0);
                    ui.add_space(18.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(pad);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            // ── masthead ────────────────────────────────────
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    kit::eyebrow(ui, "letter studio", p);
                                    ui.label(
                                        RichText::new("Estante")
                                            .font(kit::serif(34.0))
                                            .color(p.text),
                                    );
                                    let total: usize =
                                        rows.iter().map(|(_, s)| s.words).sum();
                                    let sub = format!(
                                        "{} {} · {} palavras · {} hoje · {} {} seguidos",
                                        rows.len(),
                                        if rows.len() == 1 { "livro" } else { "livros" },
                                        fmt_n(total as i64),
                                        fmt_n(today_words),
                                        streak,
                                        if streak == 1 { "dia" } else { "dias" }
                                    );
                                    ui.label(RichText::new(sub).size(12.5).color(p.muted));
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if kit::button(ui, Some(icons::PLUS), "Novo livro", p)
                                            .clicked()
                                        {
                                            act = Some(Act::NewBook);
                                        }
                                        if kit::quiet(ui, Some(icons::FOLDER_OPEN), "Importar", p)
                                            .on_hover_text(
                                                "Importar .ttext, .tbook, .docx, .odt, .txt, .md ou .html",
                                            )
                                            .clicked()
                                        {
                                            act = Some(Act::Import);
                                        }
                                        ui.allocate_ui(vec2(210.0, 32.0), |ui| {
                                            kit::search_field(
                                                ui,
                                                query,
                                                "Buscar livro, autor, série…",
                                                p,
                                            );
                                        });
                                        let more = kit::icon_button(
                                            ui,
                                            icons::ELLIPSIS,
                                            "Exportar pacotes .ttext / .tbook",
                                            false,
                                            p,
                                        );
                                        egui::Popup::from_toggle_button_response(&more)
                                            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                                            .show(|ui| {
                                                ui.set_min_width(190.0);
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
                                    },
                                );
                            });
                            ui.add_space(16.0);
                            kit::hairline(ui, p);
                            ui.add_space(16.0);

                            // ── spotlight of the selected book ─────────────
                            if let Some((b, stats)) =
                                rows.iter().find(|(b, _)| b.path == sel)
                            {
                                let mut cover_click = false;
                                ui.horizontal_top(|ui| {
                                    let r = style::cover_art(
                                        ui,
                                        vault,
                                        caches,
                                        b,
                                        vec2(172.0, 258.0),
                                        true,
                                        p,
                                    );
                                    cover_click = r.clicked();
                                    let _ = r.on_hover_text("Abrir o livro");
                                    ui.add_space(24.0);
                                    ui.vertical(|ui| {
                                        ui.set_width((ui.available_width() - 8.0).max(260.0));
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
                                            ui.label(
                                                RichText::new(serie)
                                                    .font(kit::medium(11.5))
                                                    .color(p.muted),
                                            );
                                            ui.add_space(2.0);
                                        }
                                        ui.label(
                                            RichText::new(if b.title.is_empty() {
                                                "Sem título"
                                            } else {
                                                &b.title
                                            })
                                            .font(kit::serif(30.0))
                                            .color(p.text),
                                        );
                                        let genre = b
                                            .fm
                                            .get("genero")
                                            .and_then(|g| g.as_str())
                                            .unwrap_or("");
                                        let by: Vec<&str> =
                                            [b.author.as_str(), genre].into_iter().filter(|s| !s.is_empty()).collect();
                                        if !by.is_empty() {
                                            ui.label(
                                                RichText::new(by.join(" · "))
                                                    .size(13.5)
                                                    .color(p.muted),
                                            );
                                        }
                                        ui.add_space(14.0);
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
                                                            .font(egui::FontId::monospace(19.0))
                                                            .color(p.text),
                                                    );
                                                    ui.label(
                                                        RichText::new(l)
                                                            .size(11.0)
                                                            .color(p.faint),
                                                    );
                                                });
                                            }
                                        });
                                        if b.goal > 0 {
                                            ui.add_space(12.0);
                                            let frac =
                                                stats.words as f32 / b.goal.max(1) as f32;
                                            progress(
                                                ui,
                                                frac,
                                                380.0f32.min(ui.available_width() - 10.0),
                                                p,
                                            );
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
                                        ui.add_space(14.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing =
                                                vec2(8.0, 8.0);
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
                                        ui.add_space(10.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing =
                                                vec2(4.0, 4.0);
                                            ui.label(
                                                RichText::new("abrir em")
                                                    .size(10.5)
                                                    .color(p.faint),
                                            );
                                            for (tool, glyph, label) in BookTool::ALL {
                                                if tool == BookTool::Manuscript
                                                    || tool == BookTool::Cast
                                                {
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
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "· editado em {}",
                                                crate::sc::fmt_date(b.modified)
                                            ))
                                            .size(11.0)
                                            .color(p.faint),
                                        );
                                    });
                                });
                                if cover_click {
                                    act = Some(Act::Open(
                                        b.path.clone(),
                                        BookTool::Manuscript,
                                        false,
                                    ));
                                }

                                // ── last fourteen days ──────────────────────
                                ui.add_space(24.0);
                                style::section_head(ui, "últimos 14 dias", "", p);
                                ui.add_space(6.0);
                                fourteen_days(ui, &days, p);
                            } else {
                                ui.label(
                                    RichText::new("Selecione um livro na estante.")
                                        .color(p.muted),
                                );
                            }

                            // ── the shelf grid ──────────────────────────────
                            let needle = query.trim().to_lowercase();
                            let shown: Vec<&(techne_core::scriptorium::book::Book, std::sync::Arc<crate::sc::BookStats>)> =
                                rows.iter()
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
                            ui.add_space(26.0);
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
                                let mut groups: Vec<(String, Vec<&(techne_core::scriptorium::book::Book, std::sync::Arc<crate::sc::BookStats>)>)> =
                                    Vec::new();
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
                                        ui.add_space(12.0);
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
                                    ui.add_space(8.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(20.0, 18.0);
                                        for (b, s) in bs {
                                            let selected = b.path == sel;
                                            let mut select_now = false;
                                            let mut open_now = false;
                                            ui.allocate_ui_with_layout(
                                                vec2(138.0, 0.0),
                                                egui::Layout::top_down(egui::Align::Min),
                                                |ui| {
                                                    ui.set_width(138.0);
                                                    let c = style::cover_art(
                                                        ui,
                                                        vault,
                                                        caches,
                                                        b,
                                                        vec2(136.0, 204.0),
                                                        selected,
                                                        p,
                                                    );
                                                    if c.clicked() {
                                                        select_now = true;
                                                    }
                                                    if c.double_clicked() {
                                                        open_now = true;
                                                    }
                                                    ui.add_space(6.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(if b.title.is_empty() {
                                                                "Sem título"
                                                            } else {
                                                                &b.title
                                                            })
                                                            .font(kit::medium(13.0))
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
                                                        progress(
                                                            ui,
                                                            s.words as f32
                                                                / b.goal.max(1) as f32,
                                                            136.0,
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
                            ui.add_space(14.0);
                            style::hints(
                                ui,
                                &[("↵", "continuar"), ("clique", "selecionar"), ("2×", "abrir")],
                                p,
                            );
                        });
                    });
                    ui.add_space(30.0);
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
                let w = avail.min(880.0);
                let pad = ((avail - w) / 2.0).max(18.0);
                ui.add_space(22.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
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
                        ui.add_space(28.0);
                        style::empty_state(
                            ui,
                            icons::BOOK_PLUS,
                            "Sua estante está vazia",
                            "Um livro reúne manuscrito em capítulos, personagens, enredo, mundo, trilha, capa e exportação.",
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
                        if kit::quiet(ui, Some(icons::FOLDER_OPEN), "Importar um livro…", p)
                            .clicked()
                        {
                            act = Some(Act::Import);
                        }
                    });
                });
                ui.add_space(30.0);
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
                st.literature.dialog = Some(Dialog::NewCharacter(NewCharacterForm::new(&book)));
            }
            Act::Import => self.letter_import_text_dialog(st),
            Act::ExportText(book) => self.letter_export_ttext(st, &book),
            Act::ExportBook(book) => self.letter_export_tbook(st, &book),
        }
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

fn fourteen_days(ui: &mut egui::Ui, days: &[(String, i64)], p: Palette) {
    if days.is_empty() {
        ui.label(
            RichText::new("Sem dados de escrita ainda.")
                .size(11.5)
                .color(p.faint),
        );
        return;
    }
    let max = days.iter().map(|d| d.1).max().unwrap_or(0).max(1) as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (day, w) in days {
            let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 78.0), Sense::click());
            let base_y = rect.bottom() - 18.0;
            ui.painter().hline(
                rect.left()..=rect.right(),
                base_y,
                egui::Stroke::new(1.0_f32, p.border),
            );
            let h = if *w > 0 {
                (*w as f32 / max * 50.0).max(4.0)
            } else {
                2.0
            };
            let bar = egui::Rect::from_min_max(
                egui::pos2(rect.left() + 9.0, base_y - h),
                egui::pos2(rect.left() + 25.0, base_y),
            );
            ui.painter()
                .rect_filled(bar, 2.0, if *w > 0 { p.accent_strong } else { p.bg_active });
            let label = day.get(8..).unwrap_or(day);
            ui.painter().text(
                egui::pos2(rect.center().x, rect.bottom() - 6.0),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::monospace(10.0),
                p.faint,
            );
            let d: Vec<&str> = day.split('-').rev().collect();
            let _ = resp.on_hover_text(format!("{}: {} palavras", d.join("/"), fmt_n(*w)));
        }
    });
    let total: i64 = days.iter().map(|d| d.1).sum();
    if total == 0 {
        ui.label(
            RichText::new("sem palavras registradas nos últimos 14 dias")
                .size(11.0)
                .color(p.faint),
        );
    }
}
