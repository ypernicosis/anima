//! A tela de escrita do letter studio: barra de palavras/meta/timer/foco,
//! capítulos + rascunhos à esquerda, editor com preferências de texto e
//! página à direita (formatação, outline, busca) e barra flutuante opcional.
//!
//! O texto continua sendo Markdown no arquivo do capítulo; a formatação age
//! sobre a seleção do `TextEdit` e grava os marcadores, preservando o
//! frontmatter. Os rascunhos são snapshots do livro guardados fora da pasta do
//! livro, em `.anima/techne/letter-drafts/`.

use super::style;
use super::writer::{
    self, Draft, DraftChapter, DraftPreviewState, FormatAction, PageMode, PanelTab, WriterAlign,
    WriterState,
};
use super::{split_body, Dialog, NewChapterForm};
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Margin, RichText, Stroke,
};
use std::time::Duration;
use techne_core::scriptorium::book::{self, Chapter};
use techne_core::scriptorium::{count_words, fmt_n};

#[derive(Default)]
struct TopAction {
    toggle_left: bool,
}

#[derive(Default)]
struct LeftAction {
    select_chapter: Option<String>,
    new_chapter: bool,
    toggle_left: bool,
    save_draft: bool,
    open_draft: Option<String>,
}

#[derive(Default)]
struct RightAction {
    replace_one: bool,
    replace_all: bool,
    select_chapter: Option<String>,
}

impl App {
    pub(super) fn manuscript_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;

        // Autosave com debounce, igual ao editor anterior.
        let due = st.literature.manuscript.as_ref().is_some_and(|m| {
            m.dirty
                && m.edited
                    .map(|t| t.elapsed() >= Duration::from_millis(700))
                    .unwrap_or(false)
        });
        if due {
            self.letter_save_manuscript(st);
        }
        if st.literature.manuscript.as_ref().is_some_and(|m| m.dirty) {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }

        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        let Some((book, current)) = st
            .literature
            .manuscript
            .as_ref()
            .map(|m| (m.book.clone(), m.chapter.clone()))
        else {
            return;
        };
        let (cur_head, mut text, cur_words) = st
            .literature
            .manuscript
            .as_ref()
            .map(|m| (m.head.clone(), m.text.clone(), m.words))
            .unwrap_or_default();
        let chapters = match self.letter_chapters(&book) {
            Some((_, chs)) => chs,
            None => Vec::new(),
        };
        let cur_info = current
            .as_ref()
            .and_then(|path| chapters.iter().find(|c| &c.path == path))
            .cloned();
        let chap_title = cur_info
            .as_ref()
            .map(|c| {
                if c.title.is_empty() {
                    book::title_from_name(&c.path)
                } else {
                    c.title.clone()
                }
            })
            .unwrap_or_else(|| "Sem capítulo".into());

        st.literature.writer.ensure_loaded(&root);
        st.literature.writer.sync_drafts(&root, &book, false);
        let mut writer = std::mem::take(&mut st.literature.writer);

        // Timer: conta enquanto está rodando e avisa ao zerar.
        let timer_was_running = writer.timer.running;
        let timer_running = writer.timer.tick();
        let mut toast_msg: Option<String> = None;
        if timer_was_running && !timer_running && writer.timer.remaining_secs == 0 {
            toast_msg = Some("Temporizador concluído — pausa para respirar.".into());
        }
        if writer.timer.running {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }

        let focus = writer.focus;
        let show_left = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.show_index);
        let mut prefs_changed = false;
        let mut changed = false;
        let mut select_chapter: Option<String> = None;
        let mut new_chapter = false;
        let mut toggle_left = false;
        let mut save_draft = false;
        let mut open_draft: Option<String> = None;
        let mut replace_one = false;
        let mut replace_all = false;
        let mut jump_pending_sel: Option<(usize, usize)> = None;

        // ── barra superior ────────────────────────────────────────────────
        let top = top_bar(
            ui,
            &mut writer,
            &chap_title,
            chapters.len(),
            current
                .as_ref()
                .and_then(|p| chapters.iter().position(|c| &c.path == p)),
            cur_words,
            show_left,
            &mut prefs_changed,
            p,
        );
        if top.toggle_left {
            toggle_left = true;
        }

        let avail_h = ui.available_height().max(140.0);
        let editor_id =
            egui::Id::unique(("letter-editor-field", book.as_str(), current.as_deref()));
        let prefs = writer.prefs.clone();
        let words_now = cur_words;

        ui.horizontal_top(|ui| {
            if show_left && !focus {
                let total_w = ui.available_width();
                let left_w = (total_w * 0.2).clamp(178.0, 234.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(left_w, avail_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(left_w);
                        ui.set_height(avail_h);
                        let act = left_panel(
                            ui,
                            &mut writer,
                            &chapters,
                            current.as_deref(),
                            p,
                            avail_h,
                        );
                        if let Some(path) = act.select_chapter {
                            select_chapter = Some(path);
                        }
                        if act.new_chapter {
                            new_chapter = true;
                        }
                        if act.toggle_left {
                            toggle_left = true;
                        }
                        if act.save_draft {
                            save_draft = true;
                        }
                        if act.open_draft.is_some() {
                            open_draft = act.open_draft;
                        }
                    },
                );
                let sep_x = ui.cursor().left() + 4.0;
                ui.painter().vline(
                    sep_x,
                    ui.max_rect().y_range(),
                    Stroke::new(1.0_f32, p.border),
                );
                ui.add_space(12.0);
            }

            let show_right = writer.prefs.show_panel && !focus;
            let total_w = ui.available_width();
            let right_w = if show_right {
                (total_w * 0.27).clamp(248.0, 304.0)
            } else {
                0.0
            };
            let editor_w = (total_w - right_w - if show_right { 32.0 } else { 8.0 }).max(180.0);

            ui.allocate_ui_with_layout(
                egui::vec2(editor_w, avail_h),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(editor_w);
                    ui.set_height(avail_h);
                    ui.set_clip_rect(ui.max_rect());

                    if current.is_none() {
                        style::empty_state(
                            ui,
                            icons::FEATHER,
                            "Nenhum capítulo ainda",
                            "Crie o primeiro capítulo para começar a escrever.",
                            p,
                            |ui| {
                                if kit::primary_icon(ui, icons::PLUS, "Criar capítulo", p).clicked() {
                                    new_chapter = true;
                                }
                            },
                        );
                        return;
                    }

                    // ── aplica formatação pendente sobre a seleção salva ──
                    let mut jump_to: Option<(usize, usize)> = None;
                    if let Some(action) = writer.pending.take() {
                        let sel = writer.selection.or_else(|| {
                            egui::widgets::text_edit::TextEditState::load(ui.ctx(), editor_id)
                                .and_then(|s| s.cursor.char_range())
                                .map(|r| {
                                    let rr = r.as_sorted_char_range();
                                    (rr.start.0, rr.end.0)
                                })
                        });
                        if let Some((s, e)) = sel {
                            let (new_text, ns, ne) = writer::apply_format(&text, s, e, action);
                            if new_text != text {
                                text = new_text;
                                changed = true;
                            }
                            jump_pending_sel = Some((ns, ne));
                        }
                    }
                    if let Some(sel) = jump_pending_sel.take() {
                        jump_to = Some(sel);
                    }
                    if let Some(sel) = writer.jump_sel.take() {
                        jump_to = Some(sel);
                    } else if let Some(pos) = writer.jump.take() {
                        jump_to = Some((pos, pos));
                    }

                    // Foco: se ninguém está digitando, devolve o cursor ao texto.
                    if focus && ui.ctx().memory(|m| m.focused().is_none()) {
                        ui.ctx().memory_mut(|m| m.request_focus(editor_id));
                    }

                    let (page_bg, ink, desk_bg) = writer::theme_colors(&prefs.editor_theme, &p);
                    let area_rect = ui.available_rect_before_wrap();
                    ui.painter().rect_filled(area_rect, 6.0, desk_bg);
                    let area_h = ui.available_height().max(120.0);
                    let body_font = writer::font_id(&prefs.font, prefs.size);
                    let line_h = (prefs.size * prefs.line_height).max(prefs.size + 2.0);
                    let align = prefs.align;
                    let bottom_pad = if prefs.show_toolbar && !focus { 78.0 } else { 26.0 };

                    egui::ScrollArea::vertical()
                        .id_salt(("letter-editor-scroll", book.as_str(), current.as_deref()))
                        .auto_shrink([false, false])
                        .max_height(area_h)
                        .show(ui, |ui| {
                            let pages = prefs.page_mode == PageMode::Pages;
                            let avail_w = ui.available_width().clamp(200.0, editor_w - 12.0);
                            let (sheet_w, pad_x, pad_y, min_h) = if pages {
                                let (pw_mm, ph_mm) =
                                    writer::page_mm(&prefs.page_size, prefs.landscape);
                                let px_per_mm = 96.0 / 25.4;
                                let max_w = (avail_w - 28.0).max(240.0);
                                let scale = (max_w / (pw_mm * px_per_mm)).min(1.0);
                                let sw = (pw_mm * px_per_mm * scale)
                                    .max(220.0)
                                    .min((avail_w - 8.0).max(220.0));
                                let sh = ph_mm * px_per_mm * scale;
                                let (mx, my) = writer::margins_factor(&prefs.margins);
                                (
                                    sw,
                                    (sw * mx).clamp(18.0, 110.0),
                                    (sh * my).clamp(22.0, 98.0),
                                    sh,
                                )
                            } else {
                                let sw = (avail_w - 36.0).clamp(240.0, 760.0);
                                (
                                    sw,
                                    (sw * 0.07).clamp(20.0, 58.0),
                                    34.0,
                                    (area_h - 22.0).max(360.0),
                                )
                            };
                            let content_w = (sheet_w - pad_x * 2.0).max(120.0);
                            let bottom_pad = if prefs.show_toolbar && !focus {
                                bottom_pad
                            } else {
                                26.0
                            };

                            ui.allocate_ui_with_layout(
                                egui::vec2(avail_w, min_h.max(1.0)),
                                Layout::top_down(Align::Center),
                                |ui| {
                                    ui.set_width(avail_w);
                                    let frame = egui::Frame::new()
                                        .fill(page_bg)
                                        .stroke(Stroke::new(1.0_f32, p.border))
                                        .corner_radius(3.0)
                                        .inner_margin(Margin {
                                            left: pad_x.round() as i8,
                                            right: pad_x.round() as i8,
                                            top: 0,
                                            bottom: 0,
                                        });
                                    frame.show(ui, |ui| {
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(content_w, min_h.max(1.0)),
                                            Layout::top_down(Align::Min),
                                            |ui| {
                                                ui.set_width(content_w);
                                                ui.set_min_height(min_h);
                                                ui.add_space(if pages { pad_y } else { 26.0 });

                                                if let Some(c) = &cur_info {
                                                    if !c.part.is_empty() {
                                                        crate::kit::eyebrow(ui, &c.part, p);
                                                        ui.add_space(2.0);
                                                    }
                                                }
                                                ui.label(
                                                    RichText::new(&chap_title)
                                                        .font(crate::kit::serif(if focus {
                                                            26.0
                                                        } else {
                                                            24.0
                                                        }))
                                                        .color(ink),
                                                );
                                                ui.add_space(6.0);
                                                let (rule, _) = ui.allocate_exact_size(
                                                    egui::vec2(34.0, 2.0),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect_filled(rule, 1.0, p.accent_strong);
                                                ui.add_space(if focus { 18.0 } else { 14.0 });

                                                let mut layouter = |ui: &egui::Ui,
                                                                    buf: &dyn egui::TextBuffer,
                                                                    wrap: f32| {
                                                    let mut job =
                                                        egui::text::LayoutJob::default();
                                                    job.wrap.max_width = wrap;
                                                    job.halign = align.halign();
                                                    job.justify = align.justify();
                                                    job.keep_trailing_whitespace = true;
                                                    if !buf.as_str().is_empty() {
                                                        job.append(
                                                            buf.as_str(),
                                                            0.0,
                                                            egui::TextFormat {
                                                                font_id: body_font.clone(),
                                                                color: ink,
                                                                line_height: Some(line_h),
                                                                ..Default::default()
                                                            },
                                                        );
                                                    }
                                                    ui.fonts_mut(|f| f.layout_job(job))
                                                };
                                                let edit = egui::TextEdit::multiline(&mut text)
                                                    .id(editor_id)
                                                    .font(body_font.clone())
                                                    .text_color(ink)
                                                    .desired_width(f32::INFINITY)
                                                    .desired_rows(20)
                                                    .frame(egui::Frame::NONE)
                                                    .margin(Margin::ZERO)
                                                    .hint_text(
                                                        RichText::new("Comece a escrever…")
                                                            .font(body_font.clone())
                                                            .color(ink.gamma_multiply(0.42)),
                                                    )
                                                    .layouter(&mut layouter);
                                                // O cursor do egui usa a altura da linha inteira
                                                // (incluindo a entrelinha); desenhamos um cursor
                                                // próprio, proporcional ao tamanho da fonte.
                                                let old_cursor = ui.visuals().text_cursor.stroke;
                                                ui.visuals_mut().text_cursor.stroke = Stroke::NONE;
                                                let mut out = edit.show(ui);
                                                ui.visuals_mut().text_cursor.stroke = old_cursor;
                                                let time = ui.input(|i| i.time);
                                                if out.response.changed() {
                                                    changed = true;
                                                }
                                                let current_sel = out.cursor_range.map(|r| {
                                                    let rr = r.as_sorted_char_range();
                                                    (rr.start.0, rr.end.0)
                                                });
                                                if out.response.changed()
                                                    || current_sel != writer.selection
                                                {
                                                    writer.caret_epoch = time;
                                                }
                                                if let Some(sel) = current_sel {
                                                    writer.selection = Some(sel);
                                                }
                                                if let Some((s, e)) = jump_to {
                                                    writer.selection = Some((s, e));
                                                    writer.caret_epoch = time;
                                                    out.state.cursor.set_char_range(Some(
                                                        egui::text::CCursorRange::two(
                                                            egui::text::CCursor::new(s),
                                                            egui::text::CCursor::new(e),
                                                        ),
                                                    ));
                                                    out.state.clone().store(ui.ctx(), editor_id);
                                                    out.response.request_focus();
                                                    let origin = out.galley_pos
                                                        - egui::vec2(out.galley.rect.left(), 0.0);
                                                    let rect = out
                                                        .galley
                                                        .pos_from_cursor(egui::text::CCursor::new(e))
                                                        .translate(origin.to_vec2());
                                                    ui.scroll_to_rect(
                                                        rect.expand(100.0),
                                                        Some(Align::Center),
                                                    );
                                                }
                                                if out.response.has_focus() {
                                                    if let Some(single) = out
                                                        .cursor_range
                                                        .and_then(|r| r.single())
                                                    {
                                                        let blink_on =
                                                            ((time - writer.caret_epoch) % 1.06)
                                                                < 0.53;
                                                        if blink_on {
                                                            let row = out
                                                                .galley
                                                                .pos_from_cursor(single);
                                                            let origin = out.galley_pos
                                                                - egui::vec2(
                                                                    out.galley.rect.left(),
                                                                    0.0,
                                                                );
                                                            let x = origin.x + row.center().x;
                                                            let cy = origin.y + row.center().y;
                                                            let h = (prefs.size * 1.12)
                                                                .clamp(10.0, 72.0);
                                                            let w = (prefs.size / 13.0)
                                                                .clamp(1.0, 2.0);
                                                            ui.painter().rect_filled(
                                                                egui::Rect::from_min_max(
                                                                    egui::pos2(
                                                                        x,
                                                                        cy - h / 2.0,
                                                                    ),
                                                                    egui::pos2(
                                                                        x + w,
                                                                        cy + h / 2.0,
                                                                    ),
                                                                ),
                                                                0.5,
                                                                ink,
                                                            );
                                                        }
                                                    }
                                                }

                                                if pages {
                                                    ui.add_space(14.0);
                                                    if prefs.page_numbers {
                                                        ui.vertical_centered(|ui| {
                                                            ui.label(
                                                                RichText::new("1")
                                                                    .font(writer::font_id(
                                                                        &prefs.font,
                                                                        11.0,
                                                                    ))
                                                                    .color(
                                                                        ink.gamma_multiply(0.5),
                                                                    ),
                                                            );
                                                        });
                                                    }
                                                    ui.add_space(pad_y.min(42.0));
                                                } else {
                                                    ui.add_space(bottom_pad);
                                                }
                                            },
                                        );
                                    });
                                },
                            );
                        });
                },
            );

            if show_right {
                ui.add_space(12.0);
                let sep_x = ui.cursor().left();
                ui.painter().vline(
                    sep_x,
                    ui.max_rect().y_range(),
                    Stroke::new(1.0_f32, p.border),
                );
                ui.add_space(10.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(right_w, avail_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(right_w);
                        ui.set_height(avail_h);
                        ui.set_clip_rect(ui.max_rect());
                        let act = right_panel(
                            ui,
                            &mut writer,
                            &chapters,
                            current.as_deref(),
                            &text,
                            p,
                            &mut prefs_changed,
                        );
                        if act.replace_one {
                            replace_one = true;
                        }
                        if act.replace_all {
                            replace_all = true;
                        }
                        if act.select_chapter.is_some() {
                            select_chapter = act.select_chapter;
                        }
                    },
                );
            }
        });

        // Barra flutuante de formatação (pode ser ocultada pelo painel ou pelo X).
        if prefs.show_toolbar && !focus && current.is_some() {
            if floating_toolbar(ui.ctx(), &mut writer, p) {
                prefs_changed = true;
            }
        }

        // ── substituição ────────────────────────────────────────────────
        if replace_one || replace_all {
            if !writer.find_query.trim().is_empty() {
                if replace_all {
                    let (new_text, n) =
                        writer::replace_all(&text, &writer.find_query, &writer.replace_query);
                    if n > 0 {
                        text = new_text;
                        changed = true;
                        writer.find_at = 0;
                        toast_msg = Some(format!(
                            "{n} ocorrência{} substituída{}.",
                            if n == 1 { "" } else { "s" },
                            if n == 1 { "" } else { "s" }
                        ));
                    }
                } else {
                    let matches = writer::find_matches(&text, &writer.find_query);
                    if !matches.is_empty() {
                        let (s, e) = matches
                            .iter()
                            .copied()
                            .find(|(s, _)| *s >= writer.find_at)
                            .unwrap_or(matches[0]);
                        let (new_text, ns, ne) =
                            writer::replace_range(&text, s, e, &writer.replace_query);
                        text = new_text;
                        changed = true;
                        writer.find_at = ne;
                        writer.jump_sel = Some((ns, ne));
                    }
                }
            }
        }

        // ── marca o manuscrito sujo e guarda o texto novo ───────────────
        let words_now = if changed { count_words(&text) } else { words_now };
        if changed {
            if let Some(m) = st.literature.manuscript.as_mut() {
                m.text = text.clone();
                m.dirty = true;
                m.words = words_now;
                m.edited = Some(std::time::Instant::now());
            }
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }

        // ── rascunhos: salvar snapshot / abrir preview ──────────────────
        if save_draft {
            if chapters.is_empty() {
                toast_msg = Some("Crie um capítulo antes de salvar um rascunho.".into());
            } else {
                let name = writer.draft_name.clone().unwrap_or_default();
                let mut snapshot = Vec::new();
                for c in &chapters {
                    let (head, body) = if current.as_deref() == Some(c.path.as_str()) {
                        (cur_head.clone(), text.clone())
                    } else {
                        match std::fs::read_to_string(root.join(&c.path)) {
                            Ok(raw) => split_body(&raw),
                            Err(_) => continue,
                        }
                    };
                    snapshot.push(DraftChapter {
                        path: c.path.clone(),
                        title: if c.title.is_empty() {
                            book::title_from_name(&c.path)
                        } else {
                            c.title.clone()
                        },
                        head,
                        body,
                    });
                }
                match writer::save_draft(&root, &book, &name, snapshot) {
                    Ok(d) => {
                        writer.draft_name = Some(String::new());
                        writer.draft_error = None;
                        writer.sync_drafts(&root, &book, true);
                        toast_msg = Some(format!("Rascunho \"{}\" salvo.", d.name));
                    }
                    Err(e) => {
                        writer.draft_error = Some(e);
                    }
                }
            }
        }
        if let Some(id) = open_draft {
            match writer::load_draft(&root, &book, &id) {
                Ok(draft) => {
                    writer.preview = Some(DraftPreviewState {
                        draft,
                        chapter: 0,
                        confirm_restore: false,
                        confirm_delete: false,
                    });
                }
                Err(e) => toast_msg = Some(e),
            }
        }

        if prefs_changed {
            writer.save_prefs(&root);
        }
        st.literature.writer = writer;

        if let Some(msg) = toast_msg {
            st.toast = Some(msg);
        }
        if toggle_left {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.show_index = !ws.show_index;
            }
        }
        if let Some(path) = select_chapter {
            self.letter_select_chapter(st, path);
        }
        if new_chapter {
            st.literature.dialog = Some(Dialog::NewChapter(NewChapterForm::new(&book)));
        }
    }

    /// Modal de pré-visualização/restauração/exclusão de rascunho. Chamado
    /// depois do workspace para ficar por cima e fora de um `ui` desabilitado.
    pub(super) fn letter_writer_modal(&mut self, st: &mut Studio, ctx: &egui::Context) {
        if st.literature.writer.preview.is_none() {
            return;
        }
        let p = self.palette;
        kit::scrim(ctx, p);
        enum Outcome {
            None,
            Close,
            Restore,
            Delete,
        }
        let mut outcome = Outcome::None;

        if let Some(pv) = st.literature.writer.preview.as_mut() {
            let draft = &pv.draft;
            if ui_escape(ctx) {
                outcome = Outcome::Close;
            }
            egui::Window::new("letter-draft-preview")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_width(680.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&draft.name)
                                    .font(kit::serif(22.0))
                                    .color(p.text),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    writer::draft_date(draft.created_at),
                                    "rascunho do livro"
                                ))
                                .size(11.0)
                                .color(p.faint),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if kit::icon_button_sized(ui, icons::X, "Fechar", false, p, 28.0, 14.0)
                                .clicked()
                            {
                                outcome = Outcome::Close;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    let words: usize = draft
                        .chapters
                        .iter()
                        .map(|c| count_words(&c.body))
                        .sum();
                    ui.label(
                        RichText::new(format!(
                            "{} palavras · {} capítulos",
                            fmt_n(words as i64),
                            draft.chapters.len()
                        ))
                        .size(11.0)
                        .color(p.muted),
                    );
                    ui.add_space(8.0);
                    kit::hairline(ui, p);
                    ui.add_space(8.0);

                    if draft.chapters.is_empty() {
                        ui.label(
                            RichText::new("Este rascunho não tem capítulos.")
                                .size(12.0)
                                .color(p.faint),
                        );
                    } else {
                        let selected = pv.chapter.min(draft.chapters.len() - 1);
                        let mut chapter_click = None;
                        ui.horizontal_top(|ui| {
                            let list_w = 176.0;
                            ui.allocate_ui_with_layout(
                                egui::vec2(list_w, 310.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(list_w);
                                    ui.set_height(310.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("letter-draft-preview-chapters")
                                        .auto_shrink([false, false])
                                        .max_height(310.0)
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            for (i, c) in draft.chapters.iter().enumerate() {
                                                let name = if c.title.is_empty() {
                                                    book::title_from_name(&c.path)
                                                } else {
                                                    c.title.clone()
                                                };
                                                let mut row = kit::Row::new(&name)
                                                    .icon(icons::FILE_TEXT)
                                                    .selected(i == selected);
                                                row.height = 30.0;
                                                if row.show(ui, p).clicked() {
                                                    chapter_click = Some(i);
                                                }
                                            }
                                        });
                                },
                            );
                            ui.add_space(10.0);
                            let preview_w = ui.available_width().max(200.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(preview_w, 310.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(preview_w);
                                    ui.set_height(310.0);
                                    if let Some(c) = draft.chapters.get(selected) {
                                        egui::ScrollArea::vertical()
                                            .id_salt("letter-draft-preview-body")
                                            .auto_shrink([false, false])
                                            .max_height(310.0)
                                            .show(ui, |ui| {
                                                if c.body.trim().is_empty() {
                                                    ui.label(
                                                        RichText::new("(capítulo vazio)")
                                                            .size(12.0)
                                                            .color(p.faint),
                                                    );
                                                } else {
                                                    ui.label(
                                                        RichText::new(&c.body)
                                                            .font(writer::font_id("garamond", 16.0))
                                                            .color(p.text),
                                                    );
                                                }
                                            });
                                    }
                                },
                            );
                        });
                        if let Some(i) = chapter_click {
                            pv.chapter = i;
                            pv.confirm_restore = false;
                            pv.confirm_delete = false;
                        }
                    }

                    ui.add_space(10.0);
                    kit::hairline(ui, p);
                    ui.add_space(8.0);
                    if pv.confirm_restore {
                        ui.label(
                            RichText::new(
                                "Restaurar substitui o texto dos capítulos presentes no rascunho; capítulos criados depois continuam intactos.",
                            )
                            .size(11.0)
                            .color(p.muted),
                        );
                        ui.add_space(4.0);
                    } else if pv.confirm_delete {
                        ui.label(
                            RichText::new("Apagar este rascunho para sempre?")
                                .size(11.0)
                                .color(p.error),
                        );
                        ui.add_space(4.0);
                    }
                    ui.horizontal(|ui| {
                        if pv.confirm_restore {
                            if kit::danger(ui, "Confirmar restauração", p).clicked() {
                                outcome = Outcome::Restore;
                            }
                            if kit::quiet(ui, None, "cancelar", p).clicked() {
                                pv.confirm_restore = false;
                            }
                        } else if pv.confirm_delete {
                            if kit::danger(ui, "Confirmar exclusão", p).clicked() {
                                outcome = Outcome::Delete;
                            }
                            if kit::quiet(ui, None, "cancelar", p).clicked() {
                                pv.confirm_delete = false;
                            }
                        } else {
                            if kit::primary(ui, "Restaurar rascunho", p).clicked() {
                                pv.confirm_restore = true;
                                pv.confirm_delete = false;
                            }
                            if kit::button(ui, Some(icons::TRASH_2), "Apagar", p).clicked() {
                                pv.confirm_delete = true;
                                pv.confirm_restore = false;
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if kit::quiet(ui, None, "fechar", p).clicked() {
                                outcome = Outcome::Close;
                            }
                        });
                    });
                });
        }

        match outcome {
            Outcome::None => {}
            Outcome::Close => {
                st.literature.writer.preview = None;
            }
            Outcome::Restore => {
                if let Some(pv) = st.literature.writer.preview.take() {
                    if let Err(e) = self.letter_restore_draft(st, &pv.draft) {
                        st.toast = Some(e);
                    }
                }
            }
            Outcome::Delete => {
                if let Some(pv) = st.literature.writer.preview.take() {
                    let root = self.vault.as_ref().map(|v| v.root.clone());
                    let book = st
                        .literature
                        .manuscript
                        .as_ref()
                        .map(|m| m.book.clone())
                        .or_else(|| {
                            st.literature
                                .workspace
                                .as_ref()
                                .map(|w| w.book.clone())
                        });
                    if let (Some(root), Some(book)) = (root, book) {
                        match writer::delete_draft(&root, &book, &pv.draft.id) {
                            Ok(()) => {
                                st.literature.writer.sync_drafts(&root, &book, true);
                                st.toast = Some(format!(
                                    "Rascunho \"{}\" apagado.",
                                    pv.draft.name
                                ));
                            }
                            Err(e) => st.toast = Some(e),
                        }
                    }
                }
            }
        }
    }

    pub(super) fn letter_restore_draft(&mut self, st: &mut Studio, draft: &Draft) -> Result<(), String> {
        if self.vault.is_none() {
            return Err("Cofre fechado.".into());
        }
        let book_path = st
            .literature
            .manuscript
            .as_ref()
            .map(|m| m.book.clone())
            .or_else(|| {
                st.literature
                    .workspace
                    .as_ref()
                    .map(|w| w.book.clone())
            })
            .ok_or_else(|| "Nenhum livro aberto.".to_string())?;
        let manuscript_prefix = self
            .letter_book(&book_path)
            .map(|(b, _)| format!("{}/", b.manuscript))
            .unwrap_or_default();
        let mut wrote = 0usize;
        for ch in &draft.chapters {
            let Some(rel) = super::letter_safe_rel(&ch.path) else {
                return Err(format!("Caminho inválido no rascunho: {}", ch.path));
            };
            if !manuscript_prefix.is_empty() && !rel.starts_with(&manuscript_prefix) {
                return Err(format!(
                    "O rascunho aponta para fora do manuscrito: {}",
                    ch.path
                ));
            }
            let raw = format!("{}{}", ch.head, ch.body);
            self.letter_write(&rel, &raw)?;
            wrote += 1;
        }
        if let Some(m) = st.literature.manuscript.as_mut() {
            let current = m.chapter.clone();
            if let Some(ch) = current
                .as_deref()
                .and_then(|p| draft.chapters.iter().find(|c| c.path == p))
            {
                m.head = ch.head.clone();
                m.text = ch.body.clone();
                m.words = count_words(&ch.body);
                m.dirty = false;
                m.edited = None;
            }
        }
        st.literature.writer.find_at = 0;
        st.literature.writer.jump = None;
        st.literature.writer.jump_sel = None;
        st.literature.writer.selection = None;
        st.literature.writer.pending = None;
        st.toast = Some(format!(
            "Rascunho \"{}\" restaurado ({} capítulo{}).",
            draft.name,
            wrote,
            if wrote == 1 { "" } else { "s" }
        ));
        Ok(())
    }
}

fn ui_escape(ctx: &egui::Context) -> bool {
    if ctx.any_popup_open() {
        return false;
    }
    ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

fn top_bar(
    ui: &mut egui::Ui,
    writer: &mut WriterState,
    chap_title: &str,
    chapters_total: usize,
    chap_pos: Option<usize>,
    words: usize,
    show_left: bool,
    prefs_changed: &mut bool,
    p: Palette,
) -> TopAction {
    let mut act = TopAction::default();
    if writer.focus {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new("modo foco").size(10.5).color(p.faint));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kit::icon_button_sized(ui, icons::FOCUS, "Sair do foco · Esc", true, p, 28.0, 14.0)
                    .clicked()
                {
                    writer.focus = false;
                }
                if writer.timer.running {
                    ui.label(
                        RichText::new(writer.timer.label())
                            .font(FontId::monospace(11.0))
                            .color(p.muted),
                    );
                }
                ui.label(
                    RichText::new(format!("{} palavras", fmt_n(words as i64)))
                        .size(11.0)
                        .color(p.faint),
                );
            });
        });
        ui.add_space(4.0);
        return act;
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if kit::icon_button_sized(
            ui,
            icons::PANEL_LEFT,
            "Capítulos e rascunhos",
            show_left,
            p,
            28.0,
            14.0,
        )
        .clicked()
        {
            act.toggle_left = true;
        }
        ui.add(
            egui::Label::new(
                RichText::new(chap_title)
                    .font(kit::serif(16.0))
                    .color(p.text),
            )
            .truncate(),
        );
        if chapters_total > 0 {
            if let Some(pos) = chap_pos {
                ui.label(
                    RichText::new(format!("cap. {} de {}", pos + 1, chapters_total))
                        .size(10.5)
                        .color(p.faint),
                );
            }
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if kit::icon_button_sized(ui, icons::FOCUS, "Modo foco · ocultar painéis", false, p, 28.0, 14.0)
                .clicked()
            {
                writer.focus = true;
            }
            if kit::icon_button_sized(
                ui,
                icons::PANEL_RIGHT,
                if writer.prefs.show_panel {
                    "Ocultar painel"
                } else {
                    "Mostrar painel"
                },
                writer.prefs.show_panel,
                p,
                28.0,
                14.0,
            )
            .clicked()
            {
                writer.prefs.show_panel = !writer.prefs.show_panel;
                *prefs_changed = true;
            }

            // Timer
            let timer_resp = kit::chip(
                ui,
                Some(icons::CLOCK),
                &writer.timer.label(),
                writer.timer.running,
                p,
            );
            egui::Popup::from_toggle_button_response(&timer_resp)
                .align(egui::RectAlign::BOTTOM_END)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_width(214.0);
                    ui.label(
                        RichText::new("Temporizador")
                            .font(kit::medium(12.0))
                            .color(p.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(writer.timer.label())
                            .font(FontId::monospace(24.0))
                            .color(p.text),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for mins in [15u64, 25, 45, 60] {
                            let on = writer.timer.total_secs == mins * 60;
                            if kit::chip(ui, None, &format!("{mins} min"), on, p).clicked() {
                                writer.timer.set_minutes(mins);
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let label = if writer.timer.running {
                            "Pausar"
                        } else {
                            "Iniciar"
                        };
                        if kit::primary(ui, label, p).clicked() {
                            writer.timer.toggle();
                        }
                        if kit::quiet(ui, None, "reiniciar", p).clicked() {
                            writer.timer.reset();
                        }
                    });
                });

            // Meta de escrita
            let goal = writer.prefs.goal;
            let pct = if goal > 0 {
                ((words as f32 / goal as f32) * 100.0).round() as i32
            } else {
                0
            };
            let goal_label = if goal > 0 {
                format!("meta · {pct}%")
            } else {
                "meta".into()
            };
            let goal_resp = kit::chip(
                ui,
                Some(icons::TARGET),
                &goal_label,
                goal > 0 && words as i64 >= goal,
                p,
            );
            egui::Popup::from_toggle_button_response(&goal_resp)
                .align(egui::RectAlign::BOTTOM_END)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_width(224.0);
                    ui.label(
                        RichText::new("Meta de escrita")
                            .font(kit::medium(12.0))
                            .color(p.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!(
                            "{} palavras neste capítulo",
                            fmt_n(words as i64)
                        ))
                        .size(11.0)
                        .color(p.muted),
                    );
                    ui.add_space(4.0);
                    let dv = ui.add(
                        egui::DragValue::new(&mut writer.prefs.goal)
                            .range(0..=1_000_000)
                            .speed(50.0)
                            .suffix(" palavras"),
                    );
                    if dv.changed() {
                        *prefs_changed = true;
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for preset in [250i64, 500, 1000, 2000, 5000] {
                            if kit::chip(
                                ui,
                                None,
                                &fmt_n(preset),
                                writer.prefs.goal == preset,
                                p,
                            )
                            .clicked()
                            {
                                writer.prefs.goal = preset;
                                *prefs_changed = true;
                            }
                        }
                    });
                    if writer.prefs.goal > 0 {
                        ui.add_space(6.0);
                        let frac = words as f32 / writer.prefs.goal as f32;
                        kit::progress(
                            ui,
                            frac.clamp(0.0, 1.0),
                            &format!(
                                "{} / {} palavras",
                                fmt_n(words as i64),
                                fmt_n(writer.prefs.goal)
                            ),
                            p,
                        );
                    }
                });

            ui.label(
                RichText::new(format!("{} palavras", fmt_n(words as i64)))
                    .size(11.0)
                    .color(p.muted),
            );
        });
    });
    ui.add_space(4.0);
    kit::hairline(ui, p);
    ui.add_space(6.0);
    act
}

fn left_panel(
    ui: &mut egui::Ui,
    writer: &mut WriterState,
    chapters: &[Chapter],
    current: Option<&str>,
    p: Palette,
    avail_h: f32,
) -> LeftAction {
    let mut act = LeftAction::default();
    ui.horizontal(|ui| {
        kit::eyebrow(ui, "capítulos", p);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if kit::icon_button_sized(ui, icons::PANEL_LEFT, "Esconder capítulos", false, p, 28.0, 13.0)
                .clicked()
            {
                act.toggle_left = true;
            }
        });
    });
    ui.add_space(4.0);

    let chapter_h = ((avail_h * 0.42) - 38.0).max(84.0);
    egui::ScrollArea::vertical()
        .id_salt("letter-chapters")
        .auto_shrink([false, false])
        .max_height(chapter_h)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for c in chapters {
                let is = current == Some(c.path.as_str());
                let name = if c.title.is_empty() {
                    book::title_from_name(&c.path)
                } else {
                    c.title.clone()
                };
                let label = format!(
                    "{}{}{}",
                    if c.numbered { "" } else { "· " },
                    name,
                    if c.part.is_empty() {
                        String::new()
                    } else {
                        format!("  ·  {}", c.part)
                    }
                );
                let mut row = kit::Row::new(&label)
                    .icon(icons::FILE_TEXT)
                    .selected(is);
                row.height = 30.0;
                if row.show(ui, p).clicked() {
                    act.select_chapter = Some(c.path.clone());
                }
            }
        });
    ui.add_space(4.0);
    if kit::quiet(ui, Some(icons::PLUS), "capítulo", p).clicked() {
        act.new_chapter = true;
    }

    ui.add_space(6.0);
    kit::hairline(ui, p);
    ui.add_space(8.0);

    ui.horizontal(|ui| {
        kit::eyebrow(ui, "rascunhos", p);
        if !writer.drafts.is_empty() {
            ui.label(
                RichText::new(format!("{}", writer.drafts.len()))
                    .size(10.5)
                    .color(p.faint),
            );
        }
    });
    ui.add_space(4.0);
    let name = writer.draft_name.get_or_insert_with(String::new);
    let field = ui.add(
        egui::TextEdit::singleline(name)
            .hint_text("nome do rascunho")
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(7, 5)),
    );
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if kit::button(ui, Some(icons::SAVE), "salvar rascunho", p).clicked() || enter {
        act.save_draft = true;
    }
    if let Some(err) = &writer.draft_error {
        ui.label(RichText::new(err).size(10.5).color(p.error));
    }
    ui.add_space(4.0);
    let list_h = (ui.available_height() - 4.0).max(56.0);
    egui::ScrollArea::vertical()
        .id_salt("letter-drafts")
        .auto_shrink([false, false])
        .max_height(list_h)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if writer.drafts.is_empty() {
                ui.label(
                    RichText::new(
                        "Salve uma versão nomeada do livro para comparar ou voltar depois.",
                    )
                    .size(11.0)
                    .color(p.faint),
                );
            }
            for d in &writer.drafts {
                let row_resp = {
                    let mut row = kit::Row::new(&d.name)
                        .icon(icons::GIT_FORK)
                        .trailing(format!("{} pal.", fmt_n(d.words as i64)));
                    row.height = 30.0;
                    row.show(ui, p)
                };
                if row_resp.clicked() {
                    act.open_draft = Some(d.id.clone());
                }
                row_resp.on_hover_text(format!(
                    "{} · {} capítulo{}\nClique para visualizar",
                    writer::draft_date(d.created_at),
                    d.chapters,
                    if d.chapters == 1 { "" } else { "s" }
                ));
            }
        });
    act
}

fn right_panel(
    ui: &mut egui::Ui,
    writer: &mut WriterState,
    chapters: &[Chapter],
    current: Option<&str>,
    text: &str,
    p: Palette,
    prefs_changed: &mut bool,
) -> RightAction {
    let mut act = RightAction::default();
    let mut tab = writer.panel;
    let panel_w = ui.available_width().max(180.0);
    ui.horizontal(|ui| {
        let items = [("", "Formato"), ("", "Outline"), ("", "Buscar")];
        let idx = match tab {
            PanelTab::Format => 0,
            PanelTab::Outline => 1,
            PanelTab::Find => 2,
        };
        if let Some(i) = kit::segmented(ui, &items, idx, p) {
            tab = match i {
                0 => PanelTab::Format,
                1 => PanelTab::Outline,
                _ => PanelTab::Find,
            };
            writer.panel = tab;
        }
    });
    ui.add_space(6.0);
    kit::hairline(ui, p);
    ui.add_space(8.0);
    let h = (ui.available_height() - 4.0).max(80.0);
    let tab_idx: u8 = match tab {
        PanelTab::Format => 0,
        PanelTab::Outline => 1,
        PanelTab::Find => 2,
    };
    let inner_w = (panel_w - 14.0).max(160.0);
    egui::ScrollArea::vertical()
        .id_salt(("letter-writer-panel", tab_idx))
        .auto_shrink([false, false])
        .max_width(panel_w)
        .max_height(h)
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            match tab {
                PanelTab::Format => format_panel(ui, writer, p, prefs_changed),
                PanelTab::Outline => outline_panel(
                    ui,
                    writer,
                    chapters,
                    current,
                    text,
                    p,
                    &mut act.select_chapter,
                ),
                PanelTab::Find => find_panel(ui, writer, text, p, &mut act),
            }
        });
    act
}

fn format_panel(ui: &mut egui::Ui, writer: &mut WriterState, p: Palette, prefs_changed: &mut bool) {
    let WriterState {
        prefs, pending, ..
    } = writer;

    // Texto
    kit::eyebrow(ui, "texto", p);
    ui.add_space(2.0);
    ui.label(RichText::new("Fonte").size(11.0).color(p.muted));
    let font_label = writer::FONTS
        .iter()
        .find(|f| f.0 == prefs.font)
        .map(|f| f.1)
        .unwrap_or("EB Garamond");
    egui::ComboBox::from_id_salt("writer-font")
        .width(ui.available_width())
        .selected_text(font_label)
        .show_ui(ui, |ui| {
            for (key, label, _) in writer::FONTS {
                if ui.selectable_label(prefs.font == key, label).clicked() {
                    prefs.font = key.to_string();
                    *prefs_changed = true;
                }
            }
        });
    ui.add_space(6.0);
    slider_row(
        ui,
        "Tamanho",
        &mut prefs.size,
        13.0..=32.0,
        1.0,
        " px",
        p,
        prefs_changed,
    );
    slider_row(
        ui,
        "Entrelinha",
        &mut prefs.line_height,
        1.2..=2.2,
        0.05,
        "",
        p,
        prefs_changed,
    );

    ui.add_space(10.0);
    kit::hairline(ui, p);
    ui.add_space(10.0);

    // Estilo
    kit::eyebrow(ui, "estilo", p);
    ui.add_space(2.0);
    let actions: [(FormatAction, Option<&str>); 12] = [
        (FormatAction::Bold, Some(icons::BOLD)),
        (FormatAction::Italic, Some(icons::ITALIC)),
        (FormatAction::Strike, None),
        (FormatAction::Code, Some(icons::CODE)),
        (FormatAction::Link, Some(icons::LINK)),
        (FormatAction::Quote, Some(icons::QUOTE)),
        (FormatAction::BulletList, Some(icons::LIST)),
        (FormatAction::NumberedList, Some(icons::LIST_ORDERED)),
        (FormatAction::Heading(1), Some(icons::HEADING)),
        (FormatAction::Heading(2), Some(icons::HEADING)),
        (FormatAction::Heading(3), Some(icons::HEADING)),
        (FormatAction::Paragraph, Some(icons::TYPE)),
    ];
    egui::Grid::new("writer-format-grid")
        .num_columns(2)
        .spacing([6.0, 6.0])
        .show(ui, |ui| {
            for (i, (action, glyph)) in actions.iter().enumerate() {
                let label = match action {
                    FormatAction::BulletList => "Lista",
                    FormatAction::NumberedList => "Numerada",
                    FormatAction::Paragraph => "Parágrafo",
                    other => other.label(),
                };
                if kit::chip(ui, *glyph, label, false, p)
                    .on_hover_text(action.label())
                    .clicked()
                {
                    *pending = Some(*action);
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });

    ui.add_space(10.0);
    kit::hairline(ui, p);
    ui.add_space(10.0);

    // Alinhamento
    kit::eyebrow(ui, "alinhamento", p);
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (align, glyph, tip) in [
            (WriterAlign::Left, icons::ALIGN_LEFT, "Esquerda"),
            (WriterAlign::Center, icons::ALIGN_CENTER, "Centro"),
            (WriterAlign::Right, icons::ALIGN_RIGHT, "Direita"),
            (WriterAlign::Justify, icons::ALIGN_JUSTIFY, "Justificado"),
        ] {
            if kit::icon_button_sized(ui, glyph, tip, prefs.align == align, p, 34.0, 15.0)
                .clicked()
            {
                prefs.align = align;
                *prefs_changed = true;
            }
        }
        ui.label(RichText::new(prefs.align.label()).size(10.5).color(p.faint));
    });

    ui.add_space(10.0);
    kit::hairline(ui, p);
    ui.add_space(10.0);

    // Página
    kit::eyebrow(ui, "página", p);
    ui.add_space(2.0);
    let mode_items = [("", "Sem páginas"), ("", "Páginas")];
    let mode_idx = if prefs.page_mode == PageMode::Pageless {
        0
    } else {
        1
    };
    if let Some(i) = kit::segmented(ui, &mode_items, mode_idx, p) {
        prefs.page_mode = if i == 0 {
            PageMode::Pageless
        } else {
            PageMode::Pages
        };
        *prefs_changed = true;
    }
    if prefs.page_mode == PageMode::Pages {
        ui.add_space(6.0);
        ui.label(RichText::new("Tamanho da página").size(11.0).color(p.muted));
        let size_label = writer::PAGE_SIZES
            .iter()
            .find(|x| x.0 == prefs.page_size)
            .map(|x| x.1)
            .unwrap_or("A5");
        egui::ComboBox::from_id_salt("writer-page-size")
            .width(ui.available_width())
            .selected_text(size_label)
            .show_ui(ui, |ui| {
                for (key, label, _, _) in writer::PAGE_SIZES {
                    if ui.selectable_label(prefs.page_size == key, label).clicked() {
                        prefs.page_size = key.to_string();
                        *prefs_changed = true;
                    }
                }
            });
        ui.add_space(4.0);
        ui.label(RichText::new("Orientação").size(11.0).color(p.muted));
        let orient = [("", "Vertical"), ("", "Paisagem")];
        if let Some(i) = kit::segmented(
            ui,
            &orient,
            if prefs.landscape { 1 } else { 0 },
            p,
        ) {
            prefs.landscape = i == 1;
            *prefs_changed = true;
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Margens").size(11.0).color(p.muted));
        let marg = [("", "Estreita"), ("", "Normal"), ("", "Larga")];
        let marg_idx = match prefs.margins.as_str() {
            "narrow" => 0,
            "wide" => 2,
            _ => 1,
        };
        if let Some(i) = kit::segmented(ui, &marg, marg_idx, p) {
            prefs.margins = match i {
                0 => "narrow",
                2 => "wide",
                _ => "normal",
            }
            .into();
            *prefs_changed = true;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Numeração").size(11.5).color(p.muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kit::toggle(ui, &mut prefs.page_numbers, p).changed() {
                    *prefs_changed = true;
                }
            });
        });
    } else {
        ui.add_space(4.0);
        ui.label(
            RichText::new("O texto flui sem quebra de página.")
                .size(10.5)
                .color(p.faint),
        );
    }

    ui.add_space(10.0);
    kit::hairline(ui, p);
    ui.add_space(10.0);

    // Tema
    kit::eyebrow(ui, "tema", p);
    ui.add_space(2.0);
    let theme_idx = writer::THEMES
        .iter()
        .position(|t| t.0 == prefs.editor_theme)
        .unwrap_or(0);
    let theme_items: Vec<(&str, &str)> = writer::THEMES.iter().map(|t| ("", t.1)).collect();
    if let Some(i) = kit::segmented(ui, &theme_items, theme_idx, p) {
        prefs.editor_theme = writer::THEMES[i].0.to_string();
        *prefs_changed = true;
    }

    ui.add_space(10.0);
    kit::hairline(ui, p);
    ui.add_space(10.0);

    // Barra flutuante
    kit::eyebrow(ui, "barra flutuante", p);
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Mostrar barra inferior").size(11.5).color(p.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if kit::toggle(ui, &mut prefs.show_toolbar, p).changed() {
                *prefs_changed = true;
            }
        });
    });
    ui.label(
        RichText::new("Atalhos de formatação sobre o texto; oculte quando quiser escrever limpo.")
            .size(10.5)
            .color(p.faint),
    );
}

fn slider_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    suffix: &str,
    p: Palette,
    changed: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.5).color(p.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let text = if suffix.contains("px") || step >= 1.0 {
                format!("{:.0}{}", value, suffix)
            } else {
                format!("{:.2}{}", value, suffix)
            };
            ui.label(RichText::new(text).size(11.0).color(p.faint));
        });
    });
    let r = ui.add(egui::Slider::new(value, range).step_by(step as f64).show_value(false));
    if r.changed() {
        *changed = true;
    }
    ui.add_space(2.0);
}

fn outline_panel(
    ui: &mut egui::Ui,
    writer: &mut WriterState,
    chapters: &[Chapter],
    current: Option<&str>,
    text: &str,
    p: Palette,
    select_chapter: &mut Option<String>,
) {
    kit::eyebrow(ui, "capítulos", p);
    ui.add_space(2.0);
    for c in chapters {
        let is = current == Some(c.path.as_str());
        let name = if c.title.is_empty() {
            book::title_from_name(&c.path)
        } else {
            c.title.clone()
        };
        let mut row = kit::Row::new(&name).icon(icons::FILE_TEXT).selected(is);
        row.height = 28.0;
        if row.show(ui, p).clicked() {
            *select_chapter = Some(c.path.clone());
        }
    }
    ui.add_space(8.0);
    kit::hairline(ui, p);
    ui.add_space(8.0);
    kit::eyebrow(ui, "títulos do capítulo", p);
    ui.add_space(2.0);
    let items = writer::outline(text);
    if items.is_empty() {
        ui.label(
            RichText::new(
                "Use Título 1, 2 ou 3 no painel de formatação para dividir o texto em partes.",
            )
            .size(11.0)
            .color(p.faint),
        );
    } else {
        for it in items {
            let resp = {
                let mut row = kit::Row::new(&it.title)
                    .icon(icons::HASH)
                    .depth(it.level.saturating_sub(1))
                    .trailing(format!("H{}", it.level));
                row.height = 28.0;
                row.show(ui, p)
            };
            if resp.clicked() {
                writer.jump = Some(it.char_idx);
            }
        }
    }
}

fn find_panel(
    ui: &mut egui::Ui,
    writer: &mut WriterState,
    text: &str,
    p: Palette,
    act: &mut RightAction,
) {
    kit::eyebrow(ui, "buscar no capítulo", p);
    ui.add_space(2.0);
    let query_resp = ui.add(
        egui::TextEdit::singleline(&mut writer.find_query)
            .hint_text("buscar…")
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(7, 5)),
    );
    if query_resp.changed() {
        writer.find_at = 0;
    }
    let matches = writer::find_matches(text, &writer.find_query);
    ui.add_space(4.0);
    let mut next_click = false;
    let mut prev_click = false;
    ui.horizontal(|ui| {
        let count_text = if writer.find_query.trim().is_empty() {
            "digite para buscar".to_string()
        } else if matches.is_empty() {
            "nenhum resultado".to_string()
        } else {
            format!(
                "{} resultado{}",
                matches.len(),
                if matches.len() == 1 { "" } else { "s" }
            )
        };
        ui.label(RichText::new(count_text).size(11.0).color(p.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if kit::icon_button_sized(ui, icons::CHEVRON_DOWN, "Próximo", false, p, 28.0, 14.0)
                .clicked()
            {
                next_click = true;
            }
            if kit::icon_button_sized(ui, icons::CHEVRON_UP, "Anterior", false, p, 28.0, 14.0)
                .clicked()
            {
                prev_click = true;
            }
        });
    });
    if next_click {
        if let Some((s, e)) = writer::next_match(&matches, writer.find_at) {
            writer.find_at = e;
            writer.jump_sel = Some((s, e));
        }
    }
    if prev_click && !matches.is_empty() {
        let cur = writer.find_at;
        let (s, e) = matches
            .iter()
            .rev()
            .copied()
            .find(|(_, e)| *e < cur)
            .unwrap_or(matches[matches.len() - 1]);
        writer.find_at = e;
        writer.jump_sel = Some((s, e));
    }

    ui.add_space(10.0);
    kit::hairline(ui, p);
    ui.add_space(10.0);
    kit::eyebrow(ui, "substituir por", p);
    ui.add_space(2.0);
    ui.add(
        egui::TextEdit::singleline(&mut writer.replace_query)
            .hint_text("novo texto")
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(7, 5)),
    );
    ui.add_space(6.0);
    let enabled = !writer.find_query.trim().is_empty() && !matches.is_empty();
    ui.horizontal(|ui| {
        ui.add_enabled_ui(enabled, |ui| {
            if kit::button(ui, Some(icons::REPLACE), "Substituir", p).clicked() {
                act.replace_one = true;
            }
            if kit::button(ui, None, "Tudo", p).clicked() {
                act.replace_all = true;
            }
        });
    });
    ui.add_space(8.0);
    ui.label(
        RichText::new("A busca ignora maiúsculas/minúsculas e age só neste capítulo.")
            .size(10.5)
            .color(p.faint),
    );
}

/// Retorna `true` se preferências mudaram (barra escondida).
fn floating_toolbar(ctx: &egui::Context, writer: &mut WriterState, p: Palette) -> bool {
    let mut prefs_changed = false;
    egui::Area::new(egui::Id::unique("letter-writer-toolbar"))
        .anchor(Align2::CENTER_BOTTOM, [0.0, -16.0])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let shadow = egui::epaint::Shadow {
                offset: [0, 4],
                blur: 18,
                spread: 0,
                color: Color32::from_black_alpha(if p.dark { 80 } else { 28 }),
            };
            egui::Frame::new()
                .fill(p.bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(12.0)
                .shadow(shadow)
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.horizontal(|ui| {
                        let buttons: [(FormatAction, &str, &str); 9] = [
                            (FormatAction::Bold, icons::BOLD, "Negrito"),
                            (FormatAction::Italic, icons::ITALIC, "Itálico"),
                            (FormatAction::Code, icons::CODE, "Código"),
                            (FormatAction::Quote, icons::QUOTE, "Citação"),
                            (FormatAction::BulletList, icons::LIST, "Lista"),
                            (FormatAction::NumberedList, icons::LIST_ORDERED, "Lista numerada"),
                            (FormatAction::Heading(1), icons::HEADING, "Título 1"),
                            (FormatAction::Heading(2), icons::HEADING, "Título 2"),
                            (FormatAction::Link, icons::LINK, "Link"),
                        ];
                        for (i, (action, glyph, tip)) in buttons.into_iter().enumerate() {
                            if i == 7 {
                                let (rect, _) =
                                    ui.allocate_exact_size(egui::vec2(1.0, 22.0), egui::Sense::hover());
                                ui.painter().rect_filled(rect, 0.5, p.border);
                                ui.add_space(2.0);
                            }
                            if kit::icon_button_sized(ui, glyph, tip, false, p, 30.0, 14.0)
                                .clicked()
                            {
                                writer.pending = Some(action);
                            }
                        }
                        ui.add_space(4.0);
                        if kit::icon_button_sized(
                            ui,
                            icons::EYE_OFF,
                            "Ocultar barra flutuante",
                            false,
                            p,
                            30.0,
                            14.0,
                        )
                        .clicked()
                        {
                            writer.prefs.show_toolbar = false;
                            prefs_changed = true;
                        }
                    });
                });
        });
    prefs_changed
}
