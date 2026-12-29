//! Enredo (plot): a native beat board, step outline and plot-line view over
//! `<book>/Enredo/Enredo.md` (`techne_core::scriptorium::enredo`). Scenes are
//! edited in a side drawer and saved back to the JSON block with debounce.

use super::style;
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, RichText, Sense, Stroke};
use serde_json::{json, Value as Json};
use std::time::{Duration, Instant, SystemTime};
use techne_core::scriptorium::book::{self, STATUS};
use techne_core::scriptorium::enredo::{self as en, Col};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PlotMode {
    Board,
    Outline,
    Lines,
}

impl Default for PlotMode {
    fn default() -> Self {
        PlotMode::Board
    }
}

pub struct PlotState {
    pub dirty: bool,
    loaded: bool,
    data: Json,
    mtime: Option<SystemTime>,
    edited: Option<Instant>,
    mode: PlotMode,
    sel: Option<String>,
    filter: Option<String>,
    new_trama: String,
    confirm_delete: Option<String>,
    focus_sel: bool,
}

impl Default for PlotState {
    fn default() -> PlotState {
        PlotState {
            dirty: false,
            loaded: false,
            data: en::blank(),
            mtime: None,
            edited: None,
            mode: PlotMode::Board,
            sel: None,
            filter: None,
            new_trama: String::new(),
            confirm_delete: None,
            focus_sel: false,
        }
    }
}

enum Act {
    Select(String),
    NewScene(Option<String>),
    ToggleFilter(Option<String>),
}

impl App {
    pub(super) fn letter_save_plot(&mut self, st: &mut Studio) {
        let (book, data) = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            if !ws.plot.dirty {
                return;
            }
            (ws.book.clone(), ws.plot.data.clone())
        };
        let Some((b, _)) = self.letter_book(&book) else {
            return;
        };
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        let res = {
            let Some(v) = self.vault.as_ref() else {
                return;
            };
            let Ok(ix) = v.index.read() else { return };
            en::save(&root, &ix, &b, &data)
        };
        match res {
            Ok(()) => {
                let path = en::path(&b);
                self.letter_written(std::slice::from_ref(&path));
                let mtime = self
                    .vault
                    .as_ref()
                    .and_then(|v| std::fs::metadata(v.root.join(&path)).ok())
                    .and_then(|m| m.modified().ok());
                if let Some(ws) = st.literature.workspace.as_mut() {
                    if ws.book == book {
                        ws.plot.dirty = false;
                        ws.plot.mtime = mtime;
                    }
                }
            }
            Err(e) => {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    if ws.book == book {
                        ws.plot.edited = Some(Instant::now());
                    }
                }
                st.toast = Some(format!("Não foi possível salvar o enredo: {e}"));
            }
        }
    }

    pub(super) fn plot_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let book = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            ws.book.clone()
        };
        let Some((b, _)) = self.letter_book(&book) else {
            ui.label("Livro não encontrado.");
            return;
        };
        // lazy load
        let loaded = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.plot.loaded);
        if !loaded {
            let Some(v) = self.vault.as_ref() else { return };
            let data = en::load(&v.root, &b);
            let mtime = std::fs::metadata(v.root.join(en::path(&b)))
                .and_then(|m| m.modified())
                .ok();
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.plot.data = data;
                ws.plot.mtime = mtime;
                ws.plot.loaded = true;
                ws.plot.dirty = false;
            }
        }
        let due = st.literature.workspace.as_ref().is_some_and(|w| {
            w.plot.dirty
                && w.plot
                    .edited
                    .is_some_and(|t| t.elapsed() >= Duration::from_millis(650))
        });
        if due {
            self.letter_save_plot(st);
        }
        let saving = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.plot.dirty);
        if saving {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }

        let (data, cols, mut mode, mut filter, sel, book_title, mut focus_title) = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            let cols = {
                let Some(v) = self.vault.as_ref() else { return };
                let Ok(ix) = v.index.read() else { return };
                en::chapters(&ix, &b, &ws.plot.data)
            };
            (
                ws.plot.data.clone(),
                cols,
                ws.plot.mode,
                ws.plot.filter.clone(),
                ws.plot
                    .sel
                    .clone()
                    .filter(|id| en::scene_index(&ws.plot.data, id).is_some()),
                b.title.clone(),
                ws.plot.focus_sel,
            )
        };

        let scenes_n = data["cenas"].as_array().map(|a| a.len()).unwrap_or(0);
        let tramas_n = data["tramas"].as_array().map(|a| a.len()).unwrap_or(0);

        let mut acts: Vec<Act> = Vec::new();
        let mut new_trama_text = st
            .literature
            .workspace
            .as_ref()
            .map(|w| w.plot.new_trama.clone())
            .unwrap_or_default();
        let mut create_trama = false;
        let mut changed = false;

        // ── header ─────────────────────────────────────────────────────────
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("Enredo").font(kit::serif(24.0)).color(p.text));
                ui.label(
                    RichText::new(format!(
                        "{book_title} · {scenes_n} {} · {tramas_n} {}",
                        if scenes_n == 1 { "cena" } else { "cenas" },
                        if tramas_n == 1 { "linha" } else { "linhas" }
                    ))
                    .size(12.0)
                    .color(p.faint),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                style::save_state(ui, saving, p);
                let r = if scenes_n == 0 {
                    kit::primary_icon(ui, icons::PLUS, "Nova cena", p)
                } else {
                    kit::button(ui, Some(icons::PLUS), "Nova cena", p)
                };
                if r.clicked() {
                    acts.push(Act::NewScene(None));
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let tabs = [
                (icons::LAYOUT_GRID, "Board"),
                (icons::LIST_ORDERED, "Escaleta"),
                (icons::WAYPOINTS, "Linhas"),
            ];
            let cur = match mode {
                PlotMode::Board => 0,
                PlotMode::Outline => 1,
                PlotMode::Lines => 2,
            };
            if let Some(i) = kit::segmented(ui, &tabs, cur, p) {
                mode = match i {
                    0 => PlotMode::Board,
                    1 => PlotMode::Outline,
                    _ => PlotMode::Lines,
                };
            }
            ui.label(
                RichText::new(match mode {
                    PlotMode::Board => "linhas por capítulo, cenas em cartões",
                    PlotMode::Outline => "a escaleta em lista, para ler de cima a baixo",
                    PlotMode::Lines => "cada trama com as cenas que a atravessam",
                })
                .size(11.0)
                .color(p.faint),
            );
        });
        ui.add_space(6.0);

        // ── plot lines bar ─────────────────────────────────────────────────
        let tramas: Vec<(String, String, String)> = data["tramas"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| {
                (
                    t["id"].as_str().unwrap_or("").to_string(),
                    t["nome"].as_str().unwrap_or("").to_string(),
                    t["cor"].as_str().unwrap_or("#6b7280").to_string(),
                )
            })
            .collect();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            if kit::chip(ui, None, "todas as linhas", filter.is_none(), p).clicked() {
                acts.push(Act::ToggleFilter(None));
            }
            for (id, name, color) in &tramas {
                let on = filter.as_deref() == Some(id.as_str());
                if trama_chip(ui, name, color, on, p).clicked() {
                    acts.push(Act::ToggleFilter(if on { None } else { Some(id.clone()) }));
                }
            }
            ui.add_space(4.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut new_trama_text)
                    .hint_text(RichText::new("nova linha…").size(11.5).color(p.faint))
                    .desired_width(130.0)
                    .margin(egui::Margin::symmetric(7, 5)),
            );
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (kit::quiet(ui, Some(icons::PLUS), "linha", p).clicked() || enter)
                && !new_trama_text.trim().is_empty()
            {
                create_trama = true;
            }
        });
        ui.add_space(8.0);
        kit::hairline(ui, p);
        ui.add_space(8.0);

        let avail_h = ui.available_height().max(200.0);
        let has_drawer = sel.is_some();
        let drawer_w = if has_drawer {
            328.0f32.min(ui.available_width() * 0.42)
        } else {
            0.0
        };
        let mut drawer_close = false;
        let mut drawer_new_sel: Option<String> = None;
        let focus_requested = focus_title;

        ui.horizontal_top(|ui| {
            let main_w =
                (ui.available_width() - drawer_w - if has_drawer { 16.0 } else { 0.0 }).max(220.0);
            ui.allocate_ui_with_layout(
                vec2(main_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(main_w);
                    match mode {
                        PlotMode::Board => {
                            acts.extend(board_ui(
                                ui,
                                p,
                                &data,
                                &cols,
                                sel.as_deref(),
                                filter.as_deref(),
                                avail_h,
                            ));
                        }
                        PlotMode::Outline => {
                            acts.extend(outline_ui(
                                ui,
                                p,
                                &data,
                                &cols,
                                sel.as_deref(),
                                filter.as_deref(),
                                avail_h,
                            ));
                        }
                        PlotMode::Lines => {
                            acts.extend(lines_ui(
                                ui,
                                p,
                                &data,
                                &cols,
                                &tramas,
                                sel.as_deref(),
                                avail_h,
                            ));
                        }
                    }
                },
            );
            if let (true, Some(id)) = (has_drawer, sel.as_deref()) {
                ui.add_space(8.0);
                ui.allocate_ui_with_layout(
                    vec2(drawer_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(drawer_w);
                        let r = ui.available_rect_before_wrap();
                        ui.painter().vline(
                            r.left() - 8.0,
                            r.y_range(),
                            Stroke::new(1.0_f32, p.border),
                        );
                        ui.add_space(4.0);
                        let res = {
                            let Some(ws) = st.literature.workspace.as_mut() else {
                                return;
                            };
                            let PlotState {
                                data,
                                confirm_delete,
                                ..
                            } = &mut ws.plot;
                            drawer_ui(
                                ui,
                                p,
                                data,
                                id,
                                &cols,
                                &tramas,
                                confirm_delete,
                                &mut focus_title,
                            )
                        };
                        changed |= res.changed;
                        drawer_close = res.close;
                        drawer_new_sel = res.new_sel;
                    },
                );
            }
        });

        // ── apply local flags and actions ──────────────────────────────────
        if focus_requested {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.plot.focus_sel = false;
            }
        }
        {
            let Some(ws) = st.literature.workspace.as_mut() else {
                return;
            };
            ws.plot.mode = mode;
            ws.plot.new_trama = new_trama_text.clone();
            let keep_filter = match &filter {
                Some(f) => ws.plot.data["tramas"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|t| t["id"] == f.as_str())),
                None => true,
            };
            if !keep_filter {
                filter = None;
            }
            ws.plot.filter = filter.clone();
            if create_trama {
                let name = new_trama_text.trim().to_string();
                if !name.is_empty() {
                    en::new_trama(&mut ws.plot.data, &name);
                    ws.plot.new_trama.clear();
                    changed = true;
                }
            }
            for a in acts {
                match a {
                    Act::Select(id) => {
                        ws.plot.sel = Some(id);
                        ws.plot.confirm_delete = None;
                    }
                    Act::NewScene(cap) => {
                        let tr: Vec<&str> = filter.as_deref().into_iter().collect();
                        let id = en::new_scene(&mut ws.plot.data, cap.as_deref(), &tr);
                        ws.plot.sel = Some(id);
                        ws.plot.focus_sel = true;
                        ws.plot.confirm_delete = None;
                        changed = true;
                    }
                    Act::ToggleFilter(f) => {
                        let same = matches!((&filter, &f), (Some(cur), Some(next)) if cur == next);
                        filter = if same { None } else { f };
                        ws.plot.filter = filter.clone();
                    }
                }
            }
            if drawer_close {
                ws.plot.sel = None;
                ws.plot.confirm_delete = None;
            } else if let Some(id) = drawer_new_sel {
                ws.plot.sel = Some(id);
                ws.plot.focus_sel = true;
                ws.plot.confirm_delete = None;
            }
            if changed {
                ws.plot.dirty = true;
                ws.plot.edited = Some(Instant::now());
                ui.ctx().request_repaint_after(Duration::from_millis(350));
            }
        }
    }
}

fn trama_chip(
    ui: &mut egui::Ui,
    name: &str,
    color: &str,
    active: bool,
    p: Palette,
) -> egui::Response {
    let g = ui.fonts_mut(|f| {
        f.layout_no_wrap(name.to_string(), egui::FontId::proportional(12.5), p.text)
    });
    let (rect, r) =
        ui.allocate_exact_size(vec2((g.size().x + 34.0).min(260.0), 30.0), Sense::click());
    let fill = if active {
        p.accent_soft
    } else if r.is_pointer_button_down_on() {
        p.accent_soft
    } else if r.hovered() {
        p.bg_hover
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 7.0, fill);
    let dot = style::hex_color(color).unwrap_or(p.muted);
    ui.painter()
        .circle_filled(pos2(rect.left() + 12.0, rect.center().y), 3.5, dot);
    let clip_w = rect.width() - 26.0;
    let g =
        crate::sc::enredo_ui::truncated(ui, name, egui::FontId::proportional(12.5), p.text, clip_w);
    ui.painter().galley(
        pos2(rect.left() + 22.0, rect.center().y - g.size().y / 2.0),
        g,
        p.text,
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

fn col_title(col: &Col) -> String {
    if col.title.is_empty() {
        book::title_from_name(&col.path)
    } else {
        col.title.clone()
    }
}

fn filtered(data: &Json, cap: Option<&str>, filter: Option<&str>) -> Vec<usize> {
    en::scenes_in(data, cap)
        .into_iter()
        .filter(|&i| filter.is_none_or(|f| en::tramas_of(&data["cenas"][i]).contains(&f)))
        .collect()
}

fn trama_color(data: &Json, s: &Json) -> Option<String> {
    let first = en::tramas_of(s).into_iter().next()?;
    data["tramas"]
        .as_array()?
        .iter()
        .find(|t| t["id"] == first)
        .and_then(|t| t["cor"].as_str())
        .map(str::to_string)
}

fn scene_card(
    ui: &mut egui::Ui,
    p: Palette,
    data: &Json,
    s: &Json,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::click());
    let fill = if selected {
        p.accent_soft
    } else if resp.hovered() {
        p.bg_hover
    } else {
        p.bg
    };
    ui.painter().rect(
        rect,
        4.0,
        fill,
        Stroke::new(1.0_f32, if selected { p.accent_strong } else { p.border }),
        egui::StrokeKind::Inside,
    );
    if let Some(c) = trama_color(data, s) {
        if let Some(color) = style::hex_color(&c) {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                1.0,
                color,
            );
        }
    }
    let w = (rect.width() - 22.0).max(40.0);
    let title = s["titulo"]
        .as_str()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or("Sem título");
    let g = crate::sc::enredo_ui::truncated(ui, title, kit::medium(13.0), p.text, w);
    ui.painter()
        .galley(pos2(rect.left() + 12.0, rect.top() + 8.0), g, p.text);
    let resumo = s["resumo"].as_str().unwrap_or("").replace('\n', " ");
    let g = crate::sc::enredo_ui::truncated(
        ui,
        if resumo.is_empty() { "—" } else { &resumo },
        egui::FontId::proportional(11.0),
        p.faint,
        w,
    );
    ui.painter()
        .galley(pos2(rect.left() + 12.0, rect.top() + 28.0), g, p.faint);
    let status = s["status"].as_str().unwrap_or("ideia");
    let sc = style::hex_color(book::status_color(status)).unwrap_or(p.muted);
    ui.painter()
        .circle_filled(pos2(rect.left() + 15.0, rect.bottom() - 13.0), 3.0, sc);
    let mut meta = book::status_label(status).to_string();
    let pov = s["pov"].as_str().unwrap_or("");
    if !pov.is_empty() {
        meta.push_str(&format!(" · {pov}"));
    }
    let g = crate::sc::enredo_ui::truncated(
        ui,
        &meta,
        egui::FontId::proportional(10.5),
        p.faint,
        w - 8.0,
    );
    ui.painter()
        .galley(pos2(rect.left() + 22.0, rect.bottom() - 22.0), g, p.faint);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn board_ui(
    ui: &mut egui::Ui,
    p: Palette,
    data: &Json,
    cols: &[Col],
    sel: Option<&str>,
    filter: Option<&str>,
    avail_h: f32,
) -> Vec<Act> {
    let mut acts = Vec::new();
    egui::ScrollArea::horizontal()
        .id_salt("plot-board")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                // ideas column first
                let mut columns: Vec<(Option<String>, String, String, String)> =
                    vec![(None, "·".into(), "Ideias".into(), "sem capítulo".into())];
                for c in cols {
                    columns.push((
                        Some(c.path.clone()),
                        c.label.clone(),
                        col_title(c),
                        c.part.clone(),
                    ));
                }
                for (i, (cap, label, title, part)) in columns.iter().enumerate() {
                    ui.allocate_ui_with_layout(
                        vec2(252.0, avail_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(252.0);
                            if i > 0 {
                                ui.add_space(4.0);
                            }
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(label)
                                        .font(egui::FontId::monospace(10.5))
                                        .color(p.faint),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(title).font(kit::medium(13.5)).color(p.text),
                                    )
                                    .truncate(),
                                );
                            });
                            if !part.is_empty() {
                                ui.label(RichText::new(part).size(10.5).color(p.faint));
                            }
                            ui.add_space(4.0);
                            let indices = filtered(data, cap.as_deref(), filter);
                            let list_h = (avail_h - 92.0).max(80.0);
                            egui::ScrollArea::vertical()
                                .id_salt(("plot-col", i))
                                .auto_shrink([false, false])
                                .max_height(list_h)
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 6.0;
                                    for idx in indices {
                                        let s = &data["cenas"][idx];
                                        let id = s["id"].as_str().unwrap_or("");
                                        if scene_card(ui, p, data, s, sel == Some(id)).clicked() {
                                            acts.push(Act::Select(id.to_string()));
                                        }
                                    }
                                    if kit::quiet(ui, Some(icons::PLUS), "cena", p).clicked() {
                                        acts.push(Act::NewScene(cap.clone()));
                                    }
                                });
                        },
                    );
                    ui.add_space(10.0);
                }
            });
        });
    acts
}

fn outline_ui(
    ui: &mut egui::Ui,
    p: Palette,
    data: &Json,
    cols: &[Col],
    sel: Option<&str>,
    filter: Option<&str>,
    avail_h: f32,
) -> Vec<Act> {
    let mut acts = Vec::new();
    let mut sections: Vec<(Option<String>, String, String, String)> =
        vec![(None, "Ideias".into(), "sem capítulo".into(), "·".into())];
    for c in cols {
        sections.push((
            Some(c.path.clone()),
            col_title(c),
            c.part.clone(),
            c.label.clone(),
        ));
    }
    egui::ScrollArea::vertical()
        .id_salt("plot-outline")
        .auto_shrink([false, false])
        .max_height(avail_h)
        .show(ui, |ui| {
            for (cap, title, part, num) in &sections {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(num)
                            .font(egui::FontId::monospace(10.5))
                            .color(p.faint),
                    );
                    ui.label(RichText::new(title).font(kit::medium(13.5)).color(p.text));
                    if !part.is_empty() {
                        ui.label(RichText::new(part).size(10.5).color(p.faint));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::quiet(ui, Some(icons::PLUS), "cena", p).clicked() {
                            acts.push(Act::NewScene(cap.clone()));
                        }
                    });
                });
                let indices = filtered(data, cap.as_deref(), filter);
                if indices.is_empty() {
                    ui.label(
                        RichText::new("nenhuma cena ainda")
                            .size(11.5)
                            .color(p.faint),
                    );
                }
                for idx in indices {
                    let s = &data["cenas"][idx];
                    let id = s["id"].as_str().unwrap_or("");
                    let selected = sel == Some(id);
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                    if selected {
                        ui.painter().rect_filled(rect, 4.0, p.accent_soft);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, 4.0, p.bg_hover);
                    }
                    if let Some(c) = trama_color(data, s) {
                        if let Some(color) = style::hex_color(&c) {
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    rect.min + vec2(4.0, 7.0),
                                    vec2(3.0, rect.height() - 14.0),
                                ),
                                1.0,
                                color,
                            );
                        }
                    }
                    let status = s["status"].as_str().unwrap_or("ideia");
                    let sc = style::hex_color(book::status_color(status)).unwrap_or(p.muted);
                    ui.painter()
                        .circle_filled(pos2(rect.left() + 18.0, rect.center().y), 3.0, sc);
                    let w = (rect.width() - 48.0).max(60.0);
                    let title = s["titulo"]
                        .as_str()
                        .filter(|t| !t.trim().is_empty())
                        .unwrap_or("Sem título");
                    let g =
                        crate::sc::enredo_ui::truncated(ui, title, kit::medium(13.0), p.text, w);
                    ui.painter()
                        .galley(pos2(rect.left() + 28.0, rect.top() + 5.0), g, p.text);
                    let resumo = s["resumo"].as_str().unwrap_or("").replace('\n', " ");
                    let g = crate::sc::enredo_ui::truncated(
                        ui,
                        if resumo.is_empty() { "—" } else { &resumo },
                        egui::FontId::proportional(11.0),
                        p.faint,
                        w,
                    );
                    ui.painter()
                        .galley(pos2(rect.left() + 28.0, rect.top() + 23.0), g, p.faint);
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        acts.push(Act::Select(id.to_string()));
                    }
                }
            }
        });
    acts
}

fn lines_ui(
    ui: &mut egui::Ui,
    p: Palette,
    data: &Json,
    cols: &[Col],
    tramas: &[(String, String, String)],
    sel: Option<&str>,
    avail_h: f32,
) -> Vec<Act> {
    let mut acts = Vec::new();
    egui::ScrollArea::vertical()
        .id_salt("plot-lines")
        .auto_shrink([false, false])
        .max_height(avail_h)
        .show(ui, |ui| {
            if tramas.is_empty() {
                ui.add_space(18.0);
                ui.label(
                    RichText::new("Crie uma linha no campo acima para ver o enredo por trama.")
                        .color(p.muted),
                );
            }
            let mut groups: Vec<(Option<&str>, String, String)> = tramas
                .iter()
                .map(|(id, name, color)| (Some(id.as_str()), name.clone(), color.clone()))
                .collect();
            groups.push((None, "Sem trama".into(), "#6b7280".into()));
            let ordered = en::ordered(cols, data);
            for (tid, name, color) in groups {
                let list: Vec<usize> = ordered
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let ts = en::tramas_of(&data["cenas"][i]);
                        match tid {
                            Some(id) => ts.contains(&id),
                            None => ts.is_empty(),
                        }
                    })
                    .collect();
                if list.is_empty() && tid.is_none() {
                    continue;
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.painter().circle_filled(
                        pos2(ui.cursor().left() + 6.0, ui.cursor().top() + 12.0),
                        3.5,
                        style::hex_color(&color).unwrap_or(p.muted),
                    );
                    ui.add_space(14.0);
                    ui.label(RichText::new(&name).font(kit::medium(13.5)).color(p.text));
                    ui.label(
                        RichText::new(format!("{} cenas", list.len()))
                            .size(11.0)
                            .color(p.faint),
                    );
                });
                if list.is_empty() {
                    ui.label(
                        RichText::new("Nenhuma cena nesta linha.")
                            .size(11.5)
                            .color(p.faint),
                    );
                }
                for idx in list {
                    let s = &data["cenas"][idx];
                    let id = s["id"].as_str().unwrap_or("");
                    let selected = sel == Some(id);
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                    if selected {
                        ui.painter().rect_filled(rect, 4.0, p.accent_soft);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, 4.0, p.bg_hover);
                    }
                    let cap = en::cap_of(s);
                    let chapter = cap
                        .and_then(|c| cols.iter().find(|col| col.path == c))
                        .map(|c| format!("{} · {}", c.label, col_title(c)))
                        .unwrap_or_else(|| "Ideias".into());
                    let cg = crate::sc::enredo_ui::truncated(
                        ui,
                        &chapter,
                        egui::FontId::monospace(10.0),
                        p.faint,
                        130.0,
                    );
                    ui.painter().galley(
                        pos2(rect.left() + 8.0, rect.center().y - cg.size().y / 2.0),
                        cg,
                        p.faint,
                    );
                    let title = s["titulo"]
                        .as_str()
                        .filter(|t| !t.trim().is_empty())
                        .unwrap_or("Sem título");
                    let g = crate::sc::enredo_ui::truncated(
                        ui,
                        title,
                        kit::medium(12.5),
                        p.text,
                        (rect.width() - 160.0).max(60.0),
                    );
                    ui.painter().galley(
                        pos2(rect.left() + 144.0, rect.center().y - g.size().y / 2.0),
                        g,
                        p.text,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        acts.push(Act::Select(id.to_string()));
                    }
                }
            }
        });
    acts
}

struct DrawerRes {
    changed: bool,
    close: bool,
    new_sel: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn drawer_ui(
    ui: &mut egui::Ui,
    p: Palette,
    data: &mut Json,
    id: &str,
    cols: &[Col],
    tramas: &[(String, String, String)],
    confirm_delete: &mut Option<String>,
    focus_title: &mut bool,
) -> DrawerRes {
    let mut res = DrawerRes {
        changed: false,
        close: false,
        new_sel: None,
    };
    let Some(idx) = en::scene_index(data, id) else {
        res.close = true;
        return res;
    };
    let mut move_to: Option<Option<String>> = None;
    let mut delete = false;
    let mut duplicate = false;
    let mut close = false;
    egui::ScrollArea::vertical()
        .id_salt("plot-drawer")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                kit::eyebrow(ui, "cena", p);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button_sized(ui, icons::X, "Fechar (Esc)", false, p, 28.0, 13.0)
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
            ui.add_space(6.0);
            {
                let s = &mut data["cenas"][idx];
                let mut title = s["titulo"].as_str().unwrap_or("").to_string();
                let r = ui.add(
                    egui::TextEdit::singleline(&mut title)
                        .id_salt(("plot-title", id))
                        .hint_text(RichText::new("Título da cena").color(p.faint))
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(8, 6)),
                );
                if *focus_title {
                    r.request_focus();
                    *focus_title = false;
                }
                if r.changed() {
                    s["titulo"] = json!(title);
                    res.changed = true;
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Status").size(11.0).color(p.muted));
                let cur_status = s["status"].as_str().unwrap_or("ideia").to_string();
                let label = book::status_label(&cur_status);
                egui::ComboBox::from_id_salt(("plot-status", id))
                    .width(ui.available_width())
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for (k, l, _) in STATUS.iter() {
                            if ui.selectable_label(cur_status == *k, *l).clicked() {
                                s["status"] = json!(k);
                                res.changed = true;
                            }
                        }
                    });
                ui.add_space(8.0);
                let mut resumo = s["resumo"].as_str().unwrap_or("").to_string();
                ui.label(RichText::new("Resumo").size(11.0).color(p.muted));
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut resumo)
                            .desired_width(f32::INFINITY)
                            .desired_rows(4)
                            .margin(egui::Margin::symmetric(8, 6)),
                    )
                    .changed()
                {
                    s["resumo"] = json!(resumo);
                    res.changed = true;
                }
                ui.add_space(8.0);
                ui.columns(2, |cols| {
                    for (ci, key, label) in
                        [(0usize, "pov", "Ponto de vista"), (1, "local", "Lugar")]
                    {
                        let ui = &mut cols[ci];
                        ui.label(RichText::new(label).size(11.0).color(p.muted));
                        let mut v = s[key].as_str().unwrap_or("").to_string();
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut v)
                                    .desired_width(f32::INFINITY)
                                    .margin(egui::Margin::symmetric(7, 5)),
                            )
                            .changed()
                        {
                            s[key] = json!(v);
                            res.changed = true;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.label(RichText::new("Quando").size(11.0).color(p.muted));
                let mut quando = s["quando"].as_str().unwrap_or("").to_string();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut quando)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(7, 5)),
                    )
                    .changed()
                {
                    s["quando"] = json!(quando);
                    res.changed = true;
                }
                ui.add_space(10.0);
                ui.label(RichText::new("Tramas").size(11.0).color(p.muted));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for (tid, name, color) in tramas {
                        let active = en::tramas_of(s).contains(&tid.as_str());
                        if trama_chip(ui, name, color, active, p).clicked() {
                            let mut list: Vec<String> =
                                en::tramas_of(s).into_iter().map(String::from).collect();
                            if active {
                                list.retain(|x| x != tid);
                            } else {
                                list.push(tid.clone());
                            }
                            s["tramas"] = json!(list);
                            res.changed = true;
                        }
                    }
                });
                ui.add_space(10.0);
                ui.label(RichText::new("Capítulo").size(11.0).color(p.muted));
                let cur_cap = en::cap_of(s).map(String::from);
                let cur_label = cur_cap
                    .as_deref()
                    .and_then(|c| cols.iter().find(|col| col.path == c))
                    .map(|c| format!("{} · {}", c.label, col_title(c)))
                    .unwrap_or_else(|| "Ideias (sem capítulo)".into());
                egui::ComboBox::from_id_salt(("plot-cap", id))
                    .width(ui.available_width())
                    .selected_text(cur_label)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(cur_cap.is_none(), "Ideias (sem capítulo)")
                            .clicked()
                            && cur_cap.is_some()
                        {
                            move_to = Some(None);
                        }
                        for c in cols {
                            let on = cur_cap.as_deref() == Some(c.path.as_str());
                            if ui
                                .selectable_label(on, format!("{} · {}", c.label, col_title(c)))
                                .clicked()
                                && !on
                            {
                                move_to = Some(Some(c.path.clone()));
                            }
                        }
                    });
                ui.add_space(10.0);
                ui.label(RichText::new("Notas").size(11.0).color(p.muted));
                let mut notas = s["notas"].as_str().unwrap_or("").to_string();
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut notas)
                            .desired_width(f32::INFINITY)
                            .desired_rows(4)
                            .margin(egui::Margin::symmetric(8, 6)),
                    )
                    .changed()
                {
                    s["notas"] = json!(notas);
                    res.changed = true;
                }
            }
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                if kit::button(ui, Some(icons::COPY), "Duplicar", p).clicked() {
                    duplicate = true;
                }
                if *confirm_delete == Some(id.to_string()) {
                    if kit::danger_quiet(ui, "confirmar exclusão", p).clicked() {
                        delete = true;
                    }
                    if kit::quiet(ui, None, "cancelar", p).clicked() {
                        *confirm_delete = None;
                    }
                } else if kit::button(ui, Some(icons::TRASH_2), "Excluir", p).clicked() {
                    *confirm_delete = Some(id.to_string());
                }
            });
        });
    if let Some(cap) = move_to {
        en::move_scene(data, id, cap.as_deref(), None, None);
        res.changed = true;
    }
    if duplicate {
        if let Some(nid) = en::duplicate_scene(data, id) {
            res.new_sel = Some(nid);
            res.changed = true;
        }
    }
    if delete {
        en::delete_scene(data, id);
        res.close = true;
        res.changed = true;
    } else if close {
        res.close = true;
    }
    res
}
