//! Sidebars and chrome: ribbon, file explorer, search, bookmarks, backlinks,
//! outline, tags, calendar, tab bar, status bar, dialogs and settings.

use std::collections::HashMap;
use crate::app::{App, Ask, AskKind, LeftTab, Mode, RightTab};
use crate::config::{self, VaultConfig};
use crate::vault::{self, Folder};
use ateliet_core::calendar::{self, MonthRequest};
use ateliet_core::search;
use chrono::{Datelike, NaiveDate};
use crate::icons;
use crate::kit;
use crate::theme::Palette;
use eframe::egui::{self, Color32, RichText, Sense};

enum FileCmd {
    Bookmark,
    Reveal,
    External,
    /// Move into this folder ("" is the root).
    MoveTo(String),
    /// A new quadro (Kanban) or Excalidraw drawing in this folder.
    NewQuadro,
    NewDrawing,
    /// Move the selected items into this folder.
    MoveManyTo(Vec<String>, String),
    /// Open the selected files, each in a tab.
    OpenMany(Vec<String>),
    /// Open in a pane beside the one in use.
    Beside,
}

/// The explorer's selection: several files and folders picked with Shift
/// (a range from the anchor) or Ctrl/Cmd (one more, or one less), as in
/// Anima. Kept in egui's memory between frames.
#[derive(Clone, Default)]
struct Selection {
    items: Vec<String>,
    /// Where a Shift range starts: the last item clicked.
    anchor: Option<String>,
    /// The rows in the order they were drawn last frame, for ranges.
    order: Vec<String>,
}

impl Selection {
    fn id() -> egui::Id {
        egui::Id::unique("explorer-selection")
    }

    fn has(&self, path: &str) -> bool {
        self.items.iter().any(|x| x == path)
    }

    /// A click on `path` with these modifiers; true when it only changed
    /// the selection (the click must not open or fold anything).
    fn click(&mut self, path: &str, m: egui::Modifiers, active: Option<&str>) -> bool {
        if m.shift {
            let anchor = self.anchor.clone().or_else(|| active.map(str::to_string)).unwrap_or_else(|| path.to_string());
            let a = self.order.iter().position(|x| *x == anchor);
            let b = self.order.iter().position(|x| x == path);
            self.items = match (a, b) {
                (Some(a), Some(b)) => self.order[a.min(b)..=a.max(b)].to_vec(),
                _ => vec![path.to_string()],
            };
            self.anchor = Some(anchor);
            return true;
        }
        if m.command {
            if self.items.is_empty() {
                // the open note is where a selection starts
                if let Some(a) = active.filter(|a| *a != path && self.order.iter().any(|x| x == a)) {
                    self.items.push(a.to_string());
                }
            }
            match self.items.iter().position(|x| x == path) {
                Some(i) => {
                    self.items.remove(i);
                }
                None => self.items.push(path.to_string()),
            }
            self.anchor = Some(path.to_string());
            return true;
        }
        self.items.clear();
        self.anchor = Some(path.to_string());
        false
    }

    /// The selection when `path` is part of it with others, else nothing.
    fn group(&self, path: &str) -> Option<Vec<String>> {
        (self.items.len() > 1 && self.has(path)).then(|| self.items.clone())
    }
}

/// Several explorer items being dragged together.
#[derive(Clone)]
struct DraggedMany(Vec<String>);

/// What the explorer shows first (Anima's `fileSortOrder` values).
const SORTS: [(&str, &str); 6] = [("alphabetical", "Nome (A a Z)"), ("alphabeticalReverse", "Nome (Z a A)"), ("byModifiedTime", "Editados por último"), ("byModifiedTimeReverse", "Editados primeiro"), ("byCreatedTime", "Criados por último"), ("byCreatedTimeReverse", "Criados primeiro")];

struct Order<'a> {
    sort: &'a str,
    times: &'a HashMap<&'a str, (u64, u64)>,
}

enum TabCmd {
    CloseOthers,
    CloseRight,
    /// Show beside the active tab (a split).
    Beside,
    /// The same note in a second pane.
    Twin,
    Reveal,
    OpenExternal,
}
/// The "divide the screen" menu.
#[derive(Clone, Copy)]
enum SplitCmd {
    Right,
    Down,
    SameRight,
    SameDown,
    Flip,
    Even,
    Close,
    Join,
}
use serde_json::Value;
use std::sync::mpsc::{self, Receiver};

// ── search ────────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct SearchState {
    pub query: String,
    pub run_now: bool,
    last: String,
    results: Vec<search::FileResult>,
    pending: Option<Receiver<Vec<search::FileResult>>>,
}

// ── calendar ──────────────────────────────────────────────────────────────

pub struct CalendarState {
    pub year: i32,
    pub month: u32,
    pub week_start: Option<u32>,
    pub words_per_dot: u32,
    pub confirm: bool,
    cache: Option<(u64, i32, u32, Value)>,
}

impl CalendarState {
    pub fn new() -> Self {
        let t = ateliet_core::datefmt::today();
        CalendarState { year: t.year(), month: t.month(), week_start: None, words_per_dot: 250, confirm: false, cache: None }
    }

    pub fn load(&mut self, cfg: &VaultConfig) {
        let v = cfg.tool("calendar", "calendar");
        let days = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
        self.week_start = v["weekStart"].as_str().and_then(|w| days.iter().position(|d| *d == w.to_lowercase())).map(|i| i as u32);
        self.words_per_dot = v["wordsPerDot"].as_u64().unwrap_or(250) as u32;
        self.confirm = v["shouldConfirmBeforeCreate"].as_bool().unwrap_or(false);
        self.cache = None;
    }
}

impl Default for CalendarState {
    fn default() -> Self {
        Self::new()
    }
}

fn icon_button(ui: &mut egui::Ui, glyph: &str, tip: &str, active: bool, p: Palette) -> egui::Response {
    kit::icon_button(ui, glyph, tip, active, p)
}

/// A short vertical hairline between the ribbon's groups: 20 px tall with
/// 6 px of air on each side.
fn ribbon_rule(ui: &mut egui::Ui, p: Palette) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
    ui.painter().vline(rect.center().x, rect.y_range(), egui::Stroke::new(1.0_f32, p.border));
    ui.add_space(6.0);
}

pub fn ribbon(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    let rail = if app.left_open { 48.0 } else { 64.0 };
    egui::Panel::left("ribbon").exact_size(rail).resizable(false).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 10, bottom: 10 })).show(ui, |ui| {
        if p.wallpaper {
            let card = ui.clip_rect().shrink2(egui::vec2(4.0, 6.0));
            app.surface_card(ui, card, p.bg_secondary, 0.12, 20.0);
        } else {
            app.surface_at(ui, p.bg_secondary, 0.12);
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            if icon_button(ui, icons::FOLDER_CLOSED, "Arquivos", app.left_open && app.left_tab == LeftTab::Files, p).clicked() {
                toggle_left(app, LeftTab::Files);
            }
            if icon_button(ui, icons::SEARCH, "Buscar (Ctrl+Shift+F)", app.left_open && app.left_tab == LeftTab::Search, p).clicked() {
                toggle_left(app, LeftTab::Search);
            }
            if icon_button(ui, icons::BOOKMARK, "Favoritos", app.left_open && app.left_tab == LeftTab::Bookmarks, p).clicked() {
                toggle_left(app, LeftTab::Bookmarks);
            }
            ribbon_rule(ui, p);
            if icon_button(ui, icons::NOTEBOOK_PEN, "Journal (Ctrl+Shift+J)", app.journal_mode, p).clicked() {
                app.close_film();
                if app.journal_mode {
                    app.journal_mode = false;
                } else {
                    if app.webcanvas_mode {
                        app.close_webcanvas();
                    }
                    app.journal_mode = true;
                }
                app.tracker_mode = false;
            }
            app.tracker_ribbon_button(ui);
            app.film_ribbon_button(ui);
            app.webcanvas_ribbon_button(ui);
            let reading = !app.journal_mode && !app.tracker_mode && !app.film_mode && !app.webcanvas_mode && app.active_tab().is_some_and(|t| t.reader.is_some());
            if icon_button(ui, icons::BOOK_OPEN, "Leitor: estante de EPUB, PDF e quadrinhos", reading, p).clicked() {
                app.close_film();
                app.journal_mode = false;
                app.tracker_mode = false;
                app.open_book(crate::reader_ui::SHELF, None, true);
            }
            // The integrated work-video panel is AppKit/WebKit on macOS; the
            // other systems have no equivalent, so the button is not offered.
            #[cfg(target_os = "macos")]
            if icon_button(ui, icons::FILM, "Vídeo: computador ou YouTube (⌘⌥V)", app.video.active(), p).clicked() {
                app.video.toggle_dock();
            }
            if icon_button(ui, icons::CALENDAR_DAYS, "Nota de hoje", false, p).clicked() {
                app.open_daily(ateliet_core::datefmt::today().date());
            }
            if icon_button(ui, icons::LAYOUT_TEMPLATE, "Inserir modelo (Alt+E)", false, p).clicked() {
                app.palette_ui = Some(crate::commands::Palette::templates(app, app.tabs.is_empty()));
            }
            if icon_button(ui, icons::COMMAND, "Comandos (Ctrl+P)", false, p).clicked() {
                app.palette_ui = Some(crate::commands::Palette::commands());
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                if icon_button(ui, icons::SETTINGS, "Configurações", app.settings_open, p).clicked() {
                    app.settings_open = !app.settings_open;
                }
                let up = app.updater.available();
                let tip = match app.updater.state {
                    crate::update::State::Ready => "O Ateliet foi atualizado: reinicie para usar a versão nova".to_string(),
                    crate::update::State::Building => format!("Atualizando: {}…", app.updater.step),
                    _ => match &app.updater.status {
                        Some(s) if s.available => format!("Atualizar o Ateliet ({} {})", s.behind, if s.behind == 1 { "commit novo" } else { "commits novos" }),
                        _ => "Atualizar o Ateliet".into(),
                    },
                };
                let r = icon_button(ui, icons::CIRCLE_ARROW_DOWN, &tip, up, p);
                if up {
                    ui.painter().circle_filled(r.rect.right_top() + egui::vec2(-7.0, 7.0), 3.5, p.accent_strong);
                }
                if r.clicked() {
                    app.updater.open = true;
                    if app.updater.state == crate::update::State::Idle {
                        app.updater.check();
                    }
                }
                if icon_button(ui, icons::ARCHIVE, "Abrir outro cofre", false, p).clicked() {
                    app.save_all();
                    app.vault = None;
                    app.tabs.clear();
                }
                ribbon_rule(ui, p);
            });
        });
    });
}

fn toggle_left(app: &mut App, tab: LeftTab) {
    if app.tracker_mode {
        app.tracker.show_side = !app.tracker.show_side;
        return;
    }
    if app.left_open && app.left_tab == tab {
        app.left_open = false;
    } else {
        app.left_open = true;
        app.left_tab = tab;
    }
}

fn header_tabs<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, tabs: &[(T, &str, &str)], p: Palette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (t, glyph, tip) in tabs {
            if icon_button(ui, glyph, tip, *current == *t, p).clicked() {
                *current = *t;
            }
        }
    });
    ui.add_space(6.0);
}

pub fn left(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    let margin = if p.islands { 10 } else { 6 };
    let max_w = (ui.ctx().input(|i| i.viewport_rect().width()) * 0.30).clamp(180.0, 520.0);
    egui::Panel::left("left").resizable(true).show_separator_line(false).default_size(264.0_f32.min(max_w)).size_range(180.0..=max_w).frame(egui::Frame::new().inner_margin(egui::Margin { left: margin, right: margin, top: margin, bottom: margin })).show(ui, |ui| {
        app.surface_at(ui, p.bg_secondary, 0.09);
        ui.add_space(20.0);
        match app.left_tab {
            LeftTab::Files => files(app, ui),
            LeftTab::Search => search_panel(app, ui),
            LeftTab::Bookmarks => bookmarks(app, ui),
        }
    });
}

fn files(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    // One read of the settings for the whole frame (the button and the sort).
    let appj = app.cfg.as_ref().map(|c| c.read("app.json")).unwrap_or(Value::Null);
    let mut cur = appj["fileSortOrder"].as_str().unwrap_or("alphabetical").to_string();
    let mut focus_filter = false;
    // The explorer's header: what the panel shows, the filter and the
    // actions that make new things.
    ui.horizontal(|ui| {
        ui.label(RichText::new("arquivos").font(kit::medium(11.0)).color(p.faint));
        if app.vault.is_some() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let fr = kit::icon_button_sized(ui, icons::FILTER, "filtrar por nome", app.files_filter_open, p, 24.0, 14.0);
                if fr.clicked() {
                    app.files_filter_open = !app.files_filter_open;
                    if app.files_filter_open {
                        focus_filter = true;
                    } else {
                        app.files_filter.clear();
                    }
                }
                let sr = kit::icon_button_sized(ui, icons::ARROW_UP_DOWN, "Ordem", false, p, 24.0, 14.0);
                egui::Popup::from_toggle_button_response(&sr).close_behavior(egui::PopupCloseBehavior::CloseOnClick).show(|ui| {
                    ui.set_min_width(190.0);
                    for (k, l) in SORTS {
                        if ui.selectable_label(cur == k, l).clicked() {
                            if let Some(c) = &app.cfg {
                                c.merge("app.json", serde_json::json!({ "fileSortOrder": k }));
                            }
                            cur = k.to_string();
                        }
                    }
                });
                if kit::icon_button_sized(ui, icons::SQUARE_PEN, "Nova nota (Ctrl+N)", false, p, 24.0, 14.0).clicked() {
                    app.new_note("");
                }
                if kit::icon_button_sized(ui, icons::SQUARE_KANBAN, "Novo quadro", false, p, 24.0, 14.0).clicked() {
                    app.new_quadro("", false);
                }
                if kit::icon_button_sized(ui, icons::FOLDER_PLUS, "Nova pasta", false, p, 24.0, 14.0).clicked() {
                    app.ask = Some(Ask { title: "Nova pasta".into(), value: String::new(), kind: AskKind::NewFolder(String::new()) });
                }
            });
        }
    });
    if app.vault.is_none() {
        ui.add_space(10.0);
        ui.label(RichText::new("abra um cofre").size(12.0).color(p.faint));
        return;
    }
    if app.files_filter_open {
        ui.add_space(4.0);
        let r = kit::search_field(ui, &mut app.files_filter, "filtrar por nome", p);
        if focus_filter {
            r.request_focus();
        }
        if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.files_filter.clear();
            app.files_filter_open = false;
        }
        ui.add_space(4.0);
    }
    let needle = app.files_filter.trim().to_lowercase();
    let filtering = !needle.is_empty();
    if filtering
        && !app
            .vault
            .as_ref()
            .is_some_and(|v| v.files.iter().any(|e| !e.folder && filter_matches(&e.path, &needle)))
    {
        if explorer_empty(ui, p, "nenhum arquivo", "nada com esse nome", Some("limpar filtro")) {
            app.files_filter.clear();
            app.files_filter_open = false;
        }
        return;
    }
    if app.vault.as_ref().is_some_and(|v| v.files.is_empty()) {
        if explorer_empty(ui, p, "cofre vazio", "comece uma nota", Some("nova nota")) {
            app.new_note("");
        }
        return;
    }
    ui.add_space(4.0);
    let active = app.active_path();
    let mut open: Option<(String, bool)> = None;
    let mut ask: Option<Ask> = None;
    let mut new_in: Option<String> = None;
    let marks = app.cfg.as_ref().map(|c| bookmarked(&c.read("bookmarks.json"))).unwrap_or_default();
    let mut cmd: Option<(String, FileCmd)> = None;
    let sort = cur;
    let Some(v) = &app.vault else { return };
    // Borrowed, not cloned: a time-sorted vault used to copy every path once
    // per frame just to look up two numbers.
    let times: HashMap<&str, (u64, u64)> = if sort.starts_with("alpha") {
        HashMap::new()
    } else {
        v.files.iter().map(|e| (e.path.as_str(), (e.mtime, e.ctime))).collect()
    };
    let order = Order { sort: &sort, times: &times };
    let mut sel: Selection = ui.data(|d| d.get_temp(Selection::id())).unwrap_or_default();
    let mut drawn: Vec<String> = Vec::new();
    let resp = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let mut fx = FolderCx { active: active.as_deref(), open: &mut open, ask: &mut ask, new_in: &mut new_in, marks: &marks, cmd: &mut cmd, order: &order, filter: filtering.then_some(needle.as_str()), sel: &mut sel, drawn: &mut drawn, p };
        folder_ui(ui, &v.tree, "", 0, &mut fx);
        // the space below: drop here to move to the root; a click clears the selection
        let (rest, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ui.available_height().max(40.0)), Sense::click());
        if let Some(c) = dropped(&r, "") {
            cmd = Some(c);
        }
        if r.dnd_hover_payload::<String>().is_some() || r.dnd_hover_payload::<DraggedMany>().is_some() {
            ui.painter().rect_stroke(rest.shrink(2.0), 6.0, egui::Stroke::new(1.5_f32, p.accent_strong), egui::StrokeKind::Inside);
        }
        if r.clicked() {
            sel.items.clear();
        }
    });
    if !sel.items.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Escape)) && !ui.ctx().egui_wants_keyboard_input() {
        sel.items.clear();
    }
    sel.order = drawn;
    sel.items.retain(|x| sel.order.contains(x));
    ui.data_mut(|d| d.insert_temp(Selection::id(), sel));
    let _ = resp;
    if let Some((p, nt)) = open {
        app.open(&p, nt);
    }
    if let Some(a) = ask {
        app.ask = Some(a);
    }
    if let Some(f) = new_in {
        app.new_note(&f);
    }
    if let Some((path, c)) = cmd {
        match c {
            FileCmd::Bookmark => {
                if let Some(cfg) = &app.cfg {
                    toggle_bookmark(cfg, &path);
                }
            }
            FileCmd::MoveTo(folder) => move_into(app, &path, &folder),
            FileCmd::MoveManyTo(items, folder) => {
                // an item inside another selected folder moves with it
                let tops: Vec<&String> = items.iter().filter(|x| !items.iter().any(|y| y != *x && x.starts_with(&format!("{y}/")))).collect();
                for it in tops {
                    if *it != folder && !folder.starts_with(&format!("{it}/")) {
                        move_into(app, it, &folder);
                    }
                }
                ui.data_mut(|d| d.remove::<Selection>(Selection::id()));
            }
            FileCmd::OpenMany(items) => {
                for it in items {
                    app.open(&it, true);
                }
            }
            FileCmd::Beside => app.open_beside(&path),
            FileCmd::NewQuadro => app.new_quadro(&path, false),
            FileCmd::NewDrawing => app.new_quadro(&path, true),
            FileCmd::Reveal | FileCmd::External => {
                if let Some(v) = &app.vault {
                    let abs = v.abs(&path);
                    let _ = open::that(if matches!(c, FileCmd::Reveal) { abs.parent().map(|d| d.to_path_buf()).unwrap_or(abs) } else { abs });
                }
            }
        }
    }
}

/// Move a file or folder into `folder` ("" is the root), keeping its name.
fn move_into(app: &mut App, path: &str, folder: &str) {
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    let to = if folder.is_empty() { name } else { format!("{folder}/{name}") };
    if to != path {
        app.rename(path, &to);
    }
}

fn file_icon(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "md" => icons::FILE_TEXT,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "avif" | "psd" | "clip" => icons::IMAGE,
        "storyboard" => icons::CLAPPERBOARD,
        "excalidraw" => icons::PEN_TOOL,
        "canvas" => icons::NETWORK,
        "mp3" | "wav" | "ogg" | "m4a" | "flac" => icons::MUSIC,
        "mp4" | "mov" | "webm" => icons::FILM,
        _ => icons::FILE,
    }
}

/// Whether a vault-relative path contains the explorer's filter (already
/// lowercased). Folder names are part of the path, so a folder's name finds
/// the files inside it too.
fn filter_matches(path: &str, needle: &str) -> bool {
    path.to_lowercase().contains(needle)
}

/// Whether a folder has any file whose path contains the filter; the
/// explorer hides the folders that only lead to nothing.
fn folder_has_match(f: &Folder, needle: &str) -> bool {
    f.files.values().any(|p| filter_matches(p, needle))
        || f.folders.values().any(|sub| folder_has_match(sub, needle))
}

/// The explorer's quiet empty state; true when its action was clicked.
fn explorer_empty(ui: &mut egui::Ui, p: Palette, title: &str, hint: &str, action: Option<&str>) -> bool {
    let mut clicked = false;
    ui.add_space(30.0);
    ui.vertical_centered(|ui| {
        ui.label(kit::icon(icons::FILE_TEXT, 22.0).color(p.faint));
        ui.add_space(8.0);
        ui.label(RichText::new(title).font(kit::medium(13.0)).color(p.muted));
        ui.add_space(2.0);
        ui.label(RichText::new(hint).size(11.5).color(p.faint));
        if let Some(label) = action {
            ui.add_space(10.0);
            clicked = kit::quiet(ui, None, label, p).clicked();
        }
    });
    clicked
}

#[allow(clippy::too_many_arguments)]
/// Bookmarked paths (the files at any depth of `bookmarks.json`).
fn bookmarked(b: &Value) -> Vec<String> {
    fn walk(items: &[Value], out: &mut Vec<String>) {
        for it in items {
            if let Some(p) = it["path"].as_str() {
                out.push(p.to_string());
            }
            walk(it["items"].as_array().map(|a| a.as_slice()).unwrap_or(&[]), out);
        }
    }
    let mut out = Vec::new();
    walk(b["items"].as_array().map(|a| a.as_slice()).unwrap_or(&[]), &mut out);
    out
}

/// Add or remove a file from the top level of `bookmarks.json`.
fn toggle_bookmark(cfg: &VaultConfig, path: &str) {
    let mut b = cfg.read("bookmarks.json");
    let mut items = b["items"].as_array().cloned().unwrap_or_default();
    fn strip(items: &mut Vec<Value>, path: &str) -> bool {
        let before = items.len();
        items.retain(|it| it["path"] != path);
        let mut hit = items.len() != before;
        for it in items.iter_mut() {
            if let Some(sub) = it["items"].as_array_mut() {
                hit |= strip(sub, path);
            }
        }
        hit
    }
    if !strip(&mut items, path) {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        items.push(serde_json::json!({ "type": "file", "ctime": ms, "path": path }));
    }
    b = serde_json::json!({ "items": items });
    cfg.merge("bookmarks.json", b);
}

/// What drawing the explorer's tree reads and changes.
struct FolderCx<'a> {
    active: Option<&'a str>,
    open: &'a mut Option<(String, bool)>,
    ask: &'a mut Option<Ask>,
    new_in: &'a mut Option<String>,
    marks: &'a [String],
    cmd: &'a mut Option<(String, FileCmd)>,
    order: &'a Order<'a>,
    /// The explorer's filter, lowercased: only paths that contain it show.
    filter: Option<&'a str>,
    sel: &'a mut Selection,
    /// The rows in drawing order (for Shift ranges next frame).
    drawn: &'a mut Vec<String>,
    p: Palette,
}

/// Drag and drop on a row: dragging a selected item takes the whole
/// selection; a folder takes what is dropped on it.
fn row_dnd(ui: &egui::Ui, r: &egui::Response, full: &str, folder: bool, fx: &mut FolderCx) {
    if r.drag_started() {
        match fx.sel.group(full) {
            Some(items) => r.dnd_set_drag_payload(DraggedMany(items)),
            None => r.dnd_set_drag_payload(full.to_string()),
        }
    }
    if !folder {
        return;
    }
    // a file or folder dropped here moves in (not a folder into itself)
    if let Some(c) = dropped(r, full) {
        *fx.cmd = Some(c);
    }
    if r.dnd_hover_payload::<String>().is_some() || r.dnd_hover_payload::<DraggedMany>().is_some() {
        ui.painter().rect_stroke(r.rect, 6.0, egui::Stroke::new(1.5_f32, fx.p.accent_strong), egui::StrokeKind::Inside);
    }
}

/// What was dropped on `folder`, as the move it asks for. The payload's type
/// is checked first: taking it as the wrong type would throw it away.
fn dropped(r: &egui::Response, folder: &str) -> Option<(String, FileCmd)> {
    if egui::DragAndDrop::has_payload_of_type::<DraggedMany>(&r.ctx) {
        let many = r.dnd_release_payload::<DraggedMany>()?;
        return Some((String::new(), FileCmd::MoveManyTo(many.0.clone(), folder.to_string())));
    }
    let src = r.dnd_release_payload::<String>()?;
    (*src != folder && !folder.starts_with(&format!("{src}/"))).then(|| ((*src).clone(), FileCmd::MoveTo(folder.to_string())))
}

/// The right-click menu of a row that is part of a selection of several.
fn group_menu(ui: &mut egui::Ui, items: &[String], fx: &mut FolderCx) {
    let p = fx.p;
    ui.label(RichText::new(format!("{} itens selecionados", items.len())).size(12.0).color(p.faint));
    let files: Vec<String> = items.iter().filter(|x| x.contains('.')).cloned().collect();
    if !files.is_empty() && kit::menu_item(ui, icons::EXTERNAL_LINK, "Abrir em abas", p) {
        *fx.cmd = Some((String::new(), FileCmd::OpenMany(files.clone())));
        ui.close();
    }
    if kit::menu_item(ui, icons::LINK, "Copiar links", p) {
        let links: Vec<String> = items.iter().map(|x| format!("[[{}]]", vault::basename(x).trim_end_matches(".md"))).collect();
        ui.ctx().copy_text(links.join("\n"));
        ui.close();
    }
    if kit::menu_item(ui, icons::FOLDER_OPEN, "Mover para…", p) {
        *fx.ask = Some(Ask { title: format!("Mover {} itens para a pasta", items.len()), value: String::new(), kind: AskKind::MoveMany(items.to_vec()) });
        ui.close();
    }
    kit::menu_sep(ui, p);
    if kit::menu_danger(ui, icons::TRASH_2, &format!("Excluir {} itens", items.len()), p) {
        *fx.ask = Some(Ask { title: format!("Excluir {} itens?", items.len()), value: String::new(), kind: AskKind::ConfirmDeleteMany(items.to_vec()) });
        ui.close();
    }
}

fn folder_ui(ui: &mut egui::Ui, f: &Folder, path: &str, depth: usize, fx: &mut FolderCx) {
    let p = fx.p;
    let order = fx.order;
    let mut folders: Vec<(&String, &Folder)> = f.folders.iter().collect();
    if order.sort == "alphabeticalReverse" {
        folders.reverse();
    }
    for (name, sub) in folders {
        if fx.filter.is_some_and(|needle| !folder_has_match(sub, needle)) {
            continue;
        }
        let full = if path.is_empty() { name.clone() } else { format!("{path}/{name}") };
        let id = ui.make_persistent_id(("folder", &full));
        // a filter shows every folder that leads to a match, open
        let is_open = if fx.filter.is_some() {
            true
        } else {
            ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false)
        };
        fx.drawn.push(full.clone());
        let r = kit::Row::new(name).depth(depth).chevron(is_open).selected(fx.sel.has(&full)).draggable().show(ui, p);
        row_dnd(ui, &r, &full, true, fx);
        if r.clicked() && !fx.sel.click(&full, ui.input(|i| i.modifiers), fx.active) {
            ui.data_mut(|d| d.insert_temp(id, !is_open));
        }
        if let Some(items) = fx.sel.group(&full) {
            r.context_menu(|ui| group_menu(ui, &items, fx));
        } else {
            folder_menu(&r, name, &full, fx);
        }
        if is_open {
            folder_ui(ui, sub, &full, depth + 1, fx);
        }
    }
    folder_files(ui, f, depth, fx);
}

fn folder_menu(r: &egui::Response, name: &str, full: &str, fx: &mut FolderCx) {
    let p = fx.p;
    let full = full.to_string();
    let (new_in, ask, cmd) = (&mut *fx.new_in, &mut *fx.ask, &mut *fx.cmd);
    {
        r.context_menu(|ui| {
            if kit::menu_item(ui, icons::FILE_PLUS, "Nova nota", p) {
                *new_in = Some(full.clone());
                ui.close();
            }
            if kit::menu_item(ui, icons::SQUARE_KANBAN, "Novo quadro", p) {
                *cmd = Some((full.clone(), FileCmd::NewQuadro));
                ui.close();
            }
            if kit::menu_item(ui, icons::PEN_TOOL, "Novo desenho (Excalidraw)", p) {
                *cmd = Some((full.clone(), FileCmd::NewDrawing));
                ui.close();
            }
            if kit::menu_item(ui, icons::FOLDER_PLUS, "Nova pasta", p) {
                *ask = Some(Ask { title: "Nova pasta".into(), value: String::new(), kind: AskKind::NewFolder(full.clone()) });
                ui.close();
            }
            if kit::menu_item(ui, icons::FOLDER_OPEN, "Mostrar na pasta", p) {
                *cmd = Some((format!("{full}/."), FileCmd::Reveal));
            }
            kit::menu_sep(ui, p);
            if kit::menu_item(ui, icons::PENCIL, "Renomear", p) {
                *ask = Some(Ask { title: "Renomear pasta".into(), value: name.to_string(), kind: AskKind::Rename(full.clone()) });
                ui.close();
            }
            if kit::menu_danger(ui, icons::TRASH_2, "Excluir", p) {
                *ask = Some(Ask { title: format!("Excluir a pasta “{name}” e tudo dentro dela?"), value: String::new(), kind: AskKind::ConfirmDelete(full.clone()) });
                ui.close();
            }
        });
    }
}

fn folder_files(ui: &mut egui::Ui, f: &Folder, depth: usize, fx: &mut FolderCx) {
    let p = fx.p;
    let order = fx.order;
    let mut files: Vec<(&String, &String)> = f.files.iter().collect();
    match order.sort {
        "alphabeticalReverse" => files.reverse(),
        "byModifiedTime" => files.sort_by_key(|(_, full)| std::cmp::Reverse(order.times.get(full.as_str()).map(|t| t.0).unwrap_or(0))),
        "byModifiedTimeReverse" => files.sort_by_key(|(_, full)| order.times.get(full.as_str()).map(|t| t.0).unwrap_or(0)),
        "byCreatedTime" => files.sort_by_key(|(_, full)| std::cmp::Reverse(order.times.get(full.as_str()).map(|t| t.1).unwrap_or(0))),
        "byCreatedTimeReverse" => files.sort_by_key(|(_, full)| order.times.get(full.as_str()).map(|t| t.1).unwrap_or(0)),
        _ => {}
    }
    for (name, full) in files {
        if fx.filter.is_some_and(|needle| !filter_matches(full, needle)) {
            continue;
        }
        let is_md = name.to_lowercase().ends_with(".md");
        let label = if is_md { &name[..name.len() - 3] } else { name.as_str() };
        let is_active = fx.active == Some(full.as_str());
        fx.drawn.push(full.clone());
        // a selection of several shows instead of the open note
        let selected = if fx.sel.items.len() > 1 { fx.sel.has(full) } else { is_active || fx.sel.has(full) };
        // files line up with the folder names above them (past the chevron)
        let r = kit::Row::new(label).depth(depth).icon(file_icon(name)).selected(selected).dim(!is_md && !name.ends_with(".storyboard") && !name.ends_with(".excalidraw")).draggable().show(ui, p);
        row_dnd(ui, &r, full, false, fx);
        if r.clicked() && !fx.sel.click(full, ui.input(|i| i.modifiers), fx.active) {
            *fx.open = Some((full.clone(), false));
        }
        if r.middle_clicked() {
            *fx.open = Some((full.clone(), true));
        }
        if let Some(items) = fx.sel.group(full) {
            r.context_menu(|ui| group_menu(ui, &items, fx));
            continue;
        }
        let (open, ask, cmd, marks) = (&mut *fx.open, &mut *fx.ask, &mut *fx.cmd, fx.marks);
        r.context_menu(|ui| {
            if kit::menu_item(ui, icons::EXTERNAL_LINK, "Abrir em nova aba", p) {
                *open = Some((full.clone(), true));
            }
            if kit::menu_item(ui, icons::SQUARE_SPLIT_HORIZONTAL, "Abrir ao lado", p) {
                *cmd = Some((full.clone(), FileCmd::Beside));
            }
            let marked = marks.iter().any(|m| m == full);
            if kit::menu_item(ui, icons::BOOKMARK, if marked { "Remover dos favoritos" } else { "Favoritar" }, p) {
                *cmd = Some((full.clone(), FileCmd::Bookmark));
            }
            kit::menu_sep(ui, p);
            if kit::menu_item(ui, icons::LINK, "Copiar link", p) {
                ui.ctx().copy_text(format!("[[{label}]]"));
            }
            if kit::menu_item(ui, icons::COPY, "Copiar caminho", p) {
                ui.ctx().copy_text(full.clone());
            }
            if kit::menu_item(ui, icons::FOLDER_OPEN, "Mostrar na pasta", p) {
                *cmd = Some((full.clone(), FileCmd::Reveal));
            }
            if crate::techne::is_visual_file(full) && kit::menu_item(ui, icons::COMPONENT, "abrir no techne", p) {
                *open = Some((full.clone(), false));
            }
            if !is_md && kit::menu_item(ui, icons::EXTERNAL_LINK, "abrir no app do sistema", p) {
                *cmd = Some((full.clone(), FileCmd::External));
            }
            kit::menu_sep(ui, p);
            if kit::menu_item(ui, icons::PENCIL, "Renomear", p) {
                *ask = Some(Ask { title: "Renomear".into(), value: label.to_string(), kind: AskKind::Rename(full.clone()) });
            }
            if kit::menu_danger(ui, icons::TRASH_2, "Excluir", p) {
                *ask = Some(Ask { title: format!("Excluir “{label}”?"), value: String::new(), kind: AskKind::ConfirmDelete(full.clone()) });
                ui.close();
            }
        });
    }
}

fn search_panel(app: &mut App, ui: &mut egui::Ui) {
    let Some(v) = &app.vault else { return };
    let p = app.palette;
    let s = &mut app.search;
    let r = kit::search_field(ui, &mut s.query, "Buscar no cofre", p);
    if s.run_now {
        r.request_focus();
    }
    if (s.run_now || (r.changed() && s.query.len() >= 2) || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))) && s.query != s.last {
        s.run_now = false;
        s.last = s.query.clone();
        let (tx, rx) = mpsc::channel();
        let (root, q, c) = (v.root.clone(), s.query.clone(), ui.ctx().clone());
        std::thread::spawn(move || {
            let _ = tx.send(search::search(&root, &q, false, 200));
            c.request_repaint();
        });
        s.pending = Some(rx);
    }
    s.run_now = false;
    if let Some(rx) = &s.pending {
        if let Ok(res) = rx.try_recv() {
            s.results = res;
            s.pending = None;
        }
    }
    ui.add_space(6.0);
    if s.pending.is_some() {
        ui.spinner();
    } else if !s.query.is_empty() {
        let total: usize = s.results.iter().map(|r| r.total).sum();
        ui.label(RichText::new(format!("{} arquivos · {} ocorrências", s.results.len(), total)).small().color(p.faint));
    } else {
        ui.label(RichText::new("tag:  path:  \"frase exata\"  -excluir").small().color(p.faint));
    }
    ui.add_space(4.0);
    let mut open: Option<String> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        for r in &s.results {
            let name = vault::basename(&r.path);
            if kit::Row::new(name).icon(icons::FILE_TEXT).trailing(r.total.to_string()).show(ui, p).clicked() {
                open = Some(r.path.clone());
            }
            for m in r.matches.iter().take(3) {
                let text: String = m.text.trim().chars().take(160).collect();
                let resp = ui.horizontal(|ui| {
                    ui.add_space(30.0);
                    ui.add(egui::Label::new(RichText::new(text).small().color(p.muted)).sense(Sense::click()).truncate())
                });
                if resp.inner.clicked() {
                    open = Some(r.path.clone());
                }
            }
            ui.add_space(6.0);
        }
    });
    if let Some(p) = open {
        app.open(&p, false);
    }
}

fn bookmarks(app: &mut App, ui: &mut egui::Ui) {
    let Some(cfg) = &app.cfg else { return };
    let p = app.palette;
    let b = cfg.read("bookmarks.json");
    let mut open = None;
    fn walk(items: &[Value], ui: &mut egui::Ui, depth: usize, open: &mut Option<String>, p: Palette) {
        for it in items {
            match it["type"].as_str() {
                Some("file") => {
                    let path = it["path"].as_str().unwrap_or_default();
                    let title = it["title"].as_str().map(str::to_string).unwrap_or_else(|| vault::basename(path).to_string());
                    if kit::Row::new(&title).depth(depth).icon(icons::FILE_TEXT).show(ui, p).clicked() {
                        *open = Some(path.to_string());
                    }
                }
                Some("group") => {
                    let title = it["title"].as_str().unwrap_or("Grupo");
                    let id = ui.make_persistent_id(("bm-group", title, depth));
                    let is_open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
                    if kit::Row::new(title).depth(depth).chevron(is_open).show(ui, p).clicked() {
                        ui.data_mut(|d| d.insert_temp(id, !is_open));
                    }
                    if is_open {
                        walk(it["items"].as_array().map(|a| a.as_slice()).unwrap_or(&[]), ui, depth + 1, open, p);
                    }
                }
                _ => {}
            }
        }
    }
    let items = b["items"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        ui.label(RichText::new("Nenhum favorito.").color(p.faint));
    }
    ui.spacing_mut().item_spacing.y = 1.0;
    walk(&items, ui, 0, &mut open, p);
    if let Some(p) = open {
        app.open(&p, false);
    }
}

pub fn right(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    let video_here = app.video.docked() && app.side_reader.is_none();
    let min = if video_here { 260.0 } else { 220.0 };
    let max: f32 = (ui.available_rect_before_wrap().width() - 360.0).clamp(min, 520.0);
    let margin = if p.islands { 12 } else { 10 };
    egui::Panel::right("right").resizable(true).show_separator_line(false).default_size((if video_here { 340.0_f32 } else { 290.0 }).min(max)).size_range(min..=max).frame(egui::Frame::new().inner_margin(egui::Margin { left: margin, right: margin, top: margin, bottom: margin })).show(ui, |ui| {
        app.surface_at(ui, p.bg_secondary, 0.09);
        if video_here { app.video.dock(ui, p); }
        if !app.right_open { return; }
        let mut tab = app.right_tab;
        header_tabs(ui, &mut tab, &[(RightTab::Calendar, icons::CALENDAR, "Calendário"), (RightTab::Backlinks, icons::LINK, "Backlinks"), (RightTab::Outline, icons::LIST, "Estrutura"), (RightTab::Tags, icons::HASH, "Tags"), (RightTab::Videos, icons::FILM, "Vídeos")], p);
        app.right_tab = tab;
        match app.right_tab {
            RightTab::Backlinks => backlinks(app, ui),
            RightTab::Outline => outline(app, ui),
            RightTab::Tags => tags(app, ui),
            RightTab::Calendar => { egui::ScrollArea::vertical().id_salt("calendar-support").show(ui, |ui| calendar_panel(app, ui)); }
            RightTab::Videos => videos(app, ui),
        }
    });
}

fn video_size(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64) }
    else if bytes >= 1 << 20 { format!("{:.0} MB", bytes as f64 / (1u64 << 20) as f64) }
    else { format!("{:.0} KB", (bytes as f64 / 1024.0).max(1.0)) }
}

/// Videos of the vault in the support panel: newest first, a click puts the
/// embed at the note's cursor (the same `insert_pictures` as the pictures).
fn videos(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    let mut files: Vec<(String, u64, u64)> = app.vault.as_ref().map(|v| {
        v.files.iter()
            .filter(|e| !e.folder && crate::media_ui::is_video(&e.path))
            .map(|e| (e.path.clone(), e.size, e.mtime))
            .collect()
    }).unwrap_or_default();
    files.sort_by(|a, b| b.2.cmp(&a.2));
    ui.horizontal(|ui| {
        ui.label(crate::kit::icon(icons::FILM, 13.0).color(p.muted));
        ui.label(egui::RichText::new("Vídeos do cofre").size(12.5).color(p.muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(files.len().to_string()).size(11.5).color(p.faint));
        });
    });
    ui.add_space(4.0);
    if files.is_empty() {
        ui.label(egui::RichText::new("Nenhum vídeo no cofre. Arraste um arquivo para uma nota ou use Inserir imagem ou vídeo…").size(12.0).color(p.faint));
        return;
    }
    let mut insert: Option<String> = None;
    egui::ScrollArea::vertical().id_salt("support-videos").auto_shrink([false, false]).show(ui, |ui| {
        for (path, size, _) in files {
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            let folder = path.rsplit_once('/').map(|(f, _)| f.to_string()).unwrap_or_default();
            let trailing = if folder.is_empty() { video_size(size) } else { folder };
            let r = kit::Row::new(&name).icon(icons::FILM).trailing(trailing).show(ui, p);
            let r = r.on_hover_text(format!("{path}\nClique para pôr o vídeo na nota"));
            if r.clicked() {
                insert = Some(path.clone());
            }
            r.context_menu(|ui| {
                if kit::menu_item(ui, icons::FILE_PLUS, "Pôr na nota", p) {
                    insert = Some(path.clone());
                    ui.close();
                }
                if kit::menu_item(ui, icons::EXTERNAL_LINK, "Abrir no app padrão", p) {
                    if let Some(v) = &app.vault {
                        let _ = open::that(v.abs(&path));
                    }
                    ui.close();
                }
                kit::menu_sep(ui, p);
                if kit::menu_item(ui, icons::PEN_LINE, "Renomear…", p) {
                    app.video_tools.open_rename(&path);
                    ui.close();
                }
                if crate::media_ui::trim_supported() && kit::menu_item(ui, icons::SCISSORS, "Cortar…", p) {
                    let info = app.vault.as_ref().and_then(|v| crate::media_ui::video_info(&v.abs(&path)));
                    app.video_tools.open_trim(&path, info);
                    ui.close();
                }
            });
        }
    });
    if let Some(path) = insert {
        app.insert_pictures(&[path]);
    }
}

fn backlinks(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    let (Some(v), Some(path)) = (&app.vault, app.active_path()) else {
        ui.label(RichText::new("Nenhum arquivo aberto.").color(p.faint));
        return;
    };
    let (inl, outl): (Vec<String>, Vec<String>) = {
        let ix = v.index.read().unwrap();
        (ix.inlinks(&path), ix.page(&path).map(|p| p.outlinks.iter().map(|l| l.path.clone()).collect()).unwrap_or_default())
    };
    let mut open = None;
    ui.spacing_mut().item_spacing.y = 1.0;
    kit::section(ui, &format!("Menções com link · {}", inl.len()), p);
    for s in &inl {
        if kit::Row::new(vault::basename(s)).icon(icons::ARROW_LEFT).show(ui, p).clicked() {
            open = Some(s.clone());
        }
    }
    ui.add_space(10.0);
    kit::section(ui, &format!("Links de saída · {}", outl.len()), p);
    for s in &outl {
        let exists = v.abs(s).exists();
        if kit::Row::new(vault::basename(s)).icon(icons::ARROW_RIGHT).dim(!exists).show(ui, p).clicked() {
            open = Some(s.clone());
        }
    }
    // notes naming this one without a link
    let generation = v.index.read().map(|ix| ix.generation).unwrap_or(0);
    if app.unlinked.as_ref().is_none_or(|u| u.0 != path || u.1 != generation) {
        let name = vault::basename(&path).trim_end_matches(".md").to_string();
        let mut found = Vec::new();
        if path.to_lowercase().ends_with(".md") {
            for e in v.markdown_files() {
                if e.path == path || inl.contains(&e.path) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(v.abs(&e.path)) else { continue };
                for (at, line) in ateliet_core::relink::unlinked_mentions(&text, &name) {
                    found.push((e.path.clone(), at, line));
                }
            }
        }
        app.unlinked = Some((path.clone(), generation, found));
    }
    let mentions = app.unlinked.as_ref().map(|u| u.2.clone()).unwrap_or_default();
    ui.add_space(10.0);
    kit::section(ui, &format!("Menções sem link · {}", mentions.len()), p);
    let mut link: Option<(String, usize)> = None;
    for (src, at, line) in mentions.iter().take(60) {
        if kit::Row::new(vault::basename(src)).icon(icons::FILE_TEXT).show(ui, p).clicked() {
            open = Some(src.clone());
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);
            let short: String = line.chars().take(140).collect();
            ui.label(RichText::new(short).size(11.5).color(p.faint));
            if ui.add(egui::Label::new(RichText::new("Linkar").size(11.5).color(p.accent_strong)).sense(Sense::click())).on_hover_text("Transforma esta menção em link").clicked() {
                link = Some((src.clone(), *at));
            }
        });
        ui.add_space(4.0);
    }
    if let Some((src, at)) = link {
        let name = vault::basename(&path).trim_end_matches(".md").to_string();
        if let Ok(text) = std::fs::read_to_string(v.abs(&src)) {
            let new_text = ateliet_core::relink::link_mention(&text, at, name.len(), &name);
            if v.write(&src, &new_text).is_ok() {
                v.index.write().unwrap().update(&[src.clone()]);
                for t in &mut app.tabs {
                    if t.path == src && !t.dirty() {
                        t.text = new_text.clone();
                        t.saved = new_text.clone();
                    }
                }
                app.unlinked = None;
            }
        }
    }
    if let Some(p) = open {
        app.open_link(&p, false);
    }
}

fn outline(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    let Some(tab) = app.tabs.get_mut(app.active) else { return };
    if tab.quadro.is_some() {
        ui.label(RichText::new("Sem títulos.").color(p.faint));
        return;
    }
    let doc = tab.doc_settled(ui.ctx());
    if doc.headings.is_empty() {
        ui.label(RichText::new("Sem títulos.").color(p.faint));
    }
    ui.spacing_mut().item_spacing.y = 1.0;
    let min = doc.headings.iter().map(|h| h.0).min().unwrap_or(1);
    for (level, text, line) in &doc.headings {
        if kit::Row::new(text).depth((level - min) as usize).show(ui, p).clicked() {
            tab.scroll_to = Some(*line);
        }
    }
}

fn tags(app: &mut App, ui: &mut egui::Ui) {
    let Some(v) = &app.vault else { return };
    let p = app.palette;
    let tags = v.index.read().unwrap().tag_counts();
    let mut clicked = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        for (t, n) in &tags {
            if kit::Row::new(t.trim_start_matches('#')).icon(icons::HASH).trailing(n.to_string()).show(ui, p).clicked() {
                clicked = Some(t.trim_start_matches('#').to_string());
            }
        }
    });
    if let Some(t) = clicked {
        app.apply(crate::markdown::Action::Tag(t));
    }
}

fn calendar_panel(app: &mut App, ui: &mut egui::Ui) {
    let Some(v) = &app.vault else { return };
    let p = app.palette;
    let generation = v.index.read().map(|ix| ix.generation).unwrap_or(0);
    let c = &mut app.calendar;
    let fresh = matches!(&c.cache, Some((g, y, m, _)) if *g == generation && *y == c.year && *m == c.month);
    if !fresh {
        let req = MonthRequest { year: c.year, month: c.month, format: app.daily.format.clone(), folder: app.daily.folder.clone(), week_start: c.week_start, words_per_dot: c.words_per_dot, locale: app.locale.clone() };
        let data = calendar::month(&v.root, &v.index.read().unwrap(), &req);
        c.cache = Some((generation, c.year, c.month, data));
    }
    let data = c.cache.as_ref().unwrap().3.clone();
    let month = data["month"].as_str().unwrap_or_default();
    let mut first_char_upper: String = month.chars().take(1).flat_map(char::to_uppercase).collect();
    first_char_upper.push_str(&month.chars().skip(1).collect::<String>());
    ui.horizontal(|ui| {
        ui.label(RichText::new(first_char_upper).font(kit::bold(16.0)).color(p.text));
        ui.label(RichText::new(data["year"].to_string()).font(kit::medium(16.0)).color(p.faint_or()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if kit::icon_button_sized(ui, icons::CHEVRON_RIGHT, "Próximo mês", false, p, 24.0, 14.0).clicked() {
                if c.month == 12 {
                    c.month = 1;
                    c.year += 1;
                } else {
                    c.month += 1;
                }
            }
            if ui.add(egui::Button::new(RichText::new(if app.locale.starts_with("pt") { "Hoje" } else { "Today" }).size(12.0).color(p.muted)).frame(false)).clicked() {
                let t = ateliet_core::datefmt::today();
                c.year = t.year();
                c.month = t.month();
            }
            if kit::icon_button_sized(ui, icons::CHEVRON_LEFT, "Mês anterior", false, p, 24.0, 14.0).clicked() {
                if c.month == 1 {
                    c.month = 12;
                    c.year -= 1;
                } else {
                    c.month -= 1;
                }
            }
        });
    });
    ui.add_space(6.0);
    let active = app.tabs.get(app.active).map(|t| t.path.clone());
    let mut open_day: Option<NaiveDate> = None;
    let cell = ((ui.available_width() - 6.0 * 2.0) / 7.0).max(24.0);
    egui::Grid::new("calendar").spacing([2.0, 2.0]).min_col_width(cell).max_col_width(cell).show(ui, |ui| {
        for w in data["weekdays"].as_array().cloned().unwrap_or_default() {
            ui.vertical_centered(|ui| ui.label(RichText::new(w.as_str().unwrap_or_default().chars().take(3).collect::<String>()).font(kit::medium(10.5)).color(p.faint_or())));
        }
        ui.end_row();
        for week in data["weeks"].as_array().cloned().unwrap_or_default() {
            for d in week["days"].as_array().cloned().unwrap_or_default() {
                let day = d["day"].as_u64().unwrap_or(0);
                let in_month = d["inMonth"].as_bool().unwrap_or(false);
                let today = d["today"].as_bool().unwrap_or(false);
                let is_active = active.as_deref() == d["path"].as_str();
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(cell, 34.0), Sense::click());
                let bg = if is_active { p.accent_strong } else if resp.hovered() { p.bg_hover } else { Color32::TRANSPARENT };
                ui.painter().rect_filled(rect.shrink(1.0), 8.0, bg);
                if today && !is_active {
                    ui.painter().rect_stroke(rect.shrink(1.5), 8.0, egui::Stroke::new(1.0_f32, p.accent_strong), egui::StrokeKind::Inside);
                }
                let color = if is_active { p.on_accent } else if today { p.accent_strong } else if in_month { p.text } else { p.faint_or() };
                let font = if today { kit::bold(12.5) } else { egui::FontId::proportional(12.5) };
                ui.painter().text(rect.center_top() + egui::vec2(0.0, 7.0), egui::Align2::CENTER_TOP, day.to_string(), font, color);
                let dots = d["dots"].as_u64().unwrap_or(0) as usize;
                let tasks = d["openTasks"].as_u64().unwrap_or(0) > 0;
                let n = dots + tasks as usize;
                let dot_color = if is_active { p.on_accent } else { p.faint_or() };
                for i in 0..n {
                    let x = rect.center().x + (i as f32 - (n as f32 - 1.0) / 2.0) * 6.0;
                    let c = egui::pos2(x, rect.bottom() - 7.0);
                    if i < dots {
                        ui.painter().circle_filled(c, 1.8, dot_color);
                    } else {
                        ui.painter().circle_stroke(c, 1.8, egui::Stroke::new(1.0_f32, dot_color));
                    }
                }
                if resp.clicked() {
                    open_day = d["date"].as_str().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                }
            }
            ui.end_row();
        }
    });
    if let Some(d) = open_day {
        app.open_daily(d);
    }
}

// ── tabs, status bar, empty state ──────────────────────────────────────────

pub fn tab_bar(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    egui::Panel::top("tabs").show_separator_line(false).exact_size(44.0).frame(egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 6, bottom: 6 })).show(ui, |ui| {
        if p.wallpaper {
            let card = ui.clip_rect().shrink2(egui::vec2(8.0, 0.0));
            app.surface_card(ui, card, p.bg_secondary, 0.06, 14.0);
        } else {
            app.surface_at(ui, p.bg_secondary, 0.06);
        }
        let mut close = None;
        let mut tab_cmd: Option<(usize, TabCmd)> = None;
        let n_tabs = app.tabs.len();
        let mut select = None;
        // the tabs menu's next/previous, applied after the bar is drawn
        let mut cycle: Option<bool> = None;
        // dragging a tab: (from, pointer x, released)
        let mut drag: Option<(usize, f32, bool)> = None;
        // a tab dragged down out of the bar, onto the panes (or back up)
        let mut dock: Option<Option<u64>> = None;
        let mut split_cmd: Option<SplitCmd> = None;
        let mut first_x = 0.0;
        let mut tab_step = 0.0;
        let compact_tools = app.video.docked() && ui.available_width() < 430.0;
        let active_memory = egui::Id::unique("ateliet-tab-active-seen");
        let active_changed = ui.data(|d| d.get_temp::<usize>(active_memory)) != Some(app.active);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(8.0);
            // The tools are outside the tab strip, so their real width must
            // be reserved before the tabs are sized. When there are many
            // notes, the tabs get narrower instead of running under the tools.
            let tools_w = if compact_tools { 34.0 } else { 214.0 };
            let n = app.tabs.len().max(1) as f32;
            // the tabs menu always sits between the strip and the tools
            let base_avail = (ui.available_width() - tools_w - 38.0).max(100.0);
            let avail = base_avail;
            let tab_space = (avail - 32.0).max(60.0);
            let tab_w = (tab_space / n - 2.0).clamp(72.0, 190.0);
            egui::ScrollArea::horizontal().max_width(avail).auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (i, t) in app.tabs.iter().enumerate() {
                        let active = i == app.active;
                        let w = tab_w + if active { 40.0 } else { 0.0 };
                        let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 32.0), Sense::click_and_drag());
                        if i == 0 {
                            first_x = rect.left();
                            tab_step = tab_w + 2.0;
                        }
                        if r.dragged() || r.drag_stopped() {
                            if let Some(ptr) = ui.input(|inp| inp.pointer.latest_pos()) {
                                if ptr.y > rect.bottom() + 8.0 {
                                    // out of the bar: into a pane (the panes take the release)
                                    if r.dragged() {
                                        dock = Some(Some(t.uid));
                                    }
                                } else {
                                    if app.pane_drag == Some(t.uid) {
                                        dock = Some(None);
                                    }
                                    drag = Some((i, ptr.x, r.drag_stopped()));
                                }
                            }
                        }
                        let rect = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.max.y - 0.5));
                        // the pointer over the tab, its close button included (that
                        // button takes the hover from the tab when under the pointer)
                        let hovered = ui.rect_contains_pointer(rect) && !egui::DragAndDrop::has_any_payload(ui.ctx());
                        let tab_fill = if active { p.bg } else if hovered { p.bg_hover } else { egui::Color32::TRANSPARENT };
                        let shape = rect.shrink2(egui::vec2(1.0, 1.0));
                        if active {
                            ui.painter().rect(shape, egui::CornerRadius::same(10), tab_fill, egui::Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                        } else if hovered {
                            ui.painter().rect_filled(shape, 10.0, tab_fill);
                        }
                        let glyph = if t.quadro.as_ref().is_some_and(|q| q.is_kanban()) {
                            icons::SQUARE_KANBAN
                        } else if t.quadro.is_some() {
                            icons::PEN_TOOL
                        } else {
                            icons::FILE_TEXT
                        };
                        let cy = rect.center().y - 1.0;
                        ui.painter().text(egui::pos2(rect.left() + 16.0, cy), egui::Align2::CENTER_CENTER, glyph, kit::icon_font(13.0), if active { p.muted } else { p.faint });
                        let title = format!("{}{}", t.title(), if t.dirty() { " •" } else { "" });
                        // shown in a pane of the divided centre
                        let shown = app.panes.as_ref().is_some_and(|n| n.contains(t.uid));
                        let color = if active || shown { p.text } else { p.muted };
                        let range = if hovered { 58.0 } else { 42.0 };
                        let title_text = title.clone();
                        let mut job = egui::text::LayoutJob::single_section(title, egui::TextFormat { font_id: if active { kit::medium(12.5) } else { egui::FontId::proportional(12.5) }, color, ..Default::default() });
                        job.wrap = egui::text::TextWrapping::truncate_at_width((w - range).max(12.0));
                        let galley = ui.fonts_mut(|f| f.layout_job(job));
                        ui.painter().galley(egui::pos2(rect.left() + 29.0, cy - galley.size().y / 2.0), galley, color);
                        if (active || hovered) && w >= 96.0 {
                            let xr = egui::Rect::from_center_size(egui::pos2(rect.right() - 16.0, cy), egui::vec2(20.0, 20.0));
                            let xresp = ui.interact(xr, ui.scope_id().with(("close-tab", i)), Sense::click());
                            if xresp.hovered() {
                                ui.painter().rect_filled(xr, 5.0, p.bg_active);
                            }
                            ui.painter().text(xr.center(), egui::Align2::CENTER_CENTER, icons::X, kit::icon_font(12.0), p.muted);
                            if xresp.clicked() {
                                close = Some(i);
                            }
                        }
                        if i == app.active && active_changed {
                            r.scroll_to_me(Some(egui::Align::Center));
                        }
                        if r.clicked() && close.is_none() {
                            select = Some(i);
                        }
                        if r.middle_clicked() {
                            close = Some(i);
                        }
                        let _ = r.clone().on_hover_text(title_text);
                        let is_file = !t.path.starts_with("scriptorium:");
                        r.context_menu(|ui| {
                            if kit::menu_entry(ui, icons::X, "Fechar", "Ctrl+W", true, false, p) {
                                close = Some(i);
                            }
                            if kit::menu_entry(ui, "", "Fechar as outras", "", n_tabs > 1, false, p) {
                                tab_cmd = Some((i, TabCmd::CloseOthers));
                            }
                            if kit::menu_entry(ui, "", "Fechar as da direita", "", i + 1 < n_tabs, false, p) {
                                tab_cmd = Some((i, TabCmd::CloseRight));
                            }
                            if i != app.active && !shown && kit::menu_entry(ui, icons::PANEL_RIGHT, "Abrir ao lado", "", true, false, p) {
                                tab_cmd = Some((i, TabCmd::Beside));
                            }
                            if t.is_note() && kit::menu_entry(ui, icons::COPY, "Abrir a mesma nota ao lado", "", true, false, p) {
                                tab_cmd = Some((i, TabCmd::Twin));
                            }
                            if is_file {
                                kit::menu_sep(ui, p);
                                if kit::menu_item(ui, icons::COPY, "Copiar caminho", p) {
                                    ui.ctx().copy_text(t.path.clone());
                                }
                                if kit::menu_item(ui, icons::LINK, "Copiar link", p) {
                                    ui.ctx().copy_text(format!("[[{}]]", vault::basename(&t.path)));
                                }
                                if kit::menu_item(ui, icons::FOLDER_OPEN, "Mostrar na pasta", p) {
                                    tab_cmd = Some((i, TabCmd::Reveal));
                                }
                                if kit::menu_item(ui, icons::EXTERNAL_LINK, "Abrir no app padrão", p) {
                                    tab_cmd = Some((i, TabCmd::OpenExternal));
                                }
                            }
                        });
                    }
                    // where a dragged tab would land
                    if let Some((from, x, released)) = drag {
                        let to = (((x - first_x) / tab_step.max(1.0)).floor().max(0.0) as usize).min(n_tabs.saturating_sub(1));
                        if released {
                            if to != from {
                                let t = app.tabs.remove(from);
                                app.tabs.insert(to, t);
                                // the active tab stays the same tab
                                app.active = if app.active == from {
                                    to
                                } else if from < app.active && to >= app.active {
                                    app.active - 1
                                } else if from > app.active && to <= app.active {
                                    app.active + 1
                                } else {
                                    app.active
                                };
                                app.save_session();
                            }
                        } else if to != from {
                            let lx = first_x + to as f32 * tab_step + if to > from { tab_step - 2.0 } else { -1.0 };
                            let top = ui.min_rect().top();
                            ui.painter().vline(lx, egui::Rangef::new(top + 4.0, top + 31.0), egui::Stroke::new(2.0_f32, p.accent_strong));
                        }
                    }
                    if kit::icon_button_sized(ui, icons::PLUS, "Nova nota", false, p, 26.0, 14.0).clicked() {
                        app.new_note("");
                    }
                });
            });
            if app.tabs.get(app.active).is_some() {
                ui.data_mut(|d| d.insert_temp(active_memory, app.active));
            }
            // "todas as abas": every open tab, and what to do with the rest.
            // `Popup::menu` takes the open state, so the screenshot hook
            // (`ATELIET_TABS`) can show it without a click.
            let menu_r = kit::icon_button_sized(ui, icons::CHEVRON_DOWN, "todas as abas", app.tabs_menu_open, p, 26.0, 14.0);
            let mut menu_open = app.tabs_menu_open;
            if menu_r.clicked() {
                menu_open = !menu_open;
            }
            egui::Popup::menu(&menu_r).open_bool(&mut menu_open).show(|ui| {
                ui.set_min_width(240.0);
                ui.label(RichText::new("todas as abas").font(kit::medium(10.5)).color(p.faint));
                for (i, t) in app.tabs.iter().enumerate() {
                    let active = i == app.active;
                    let title = format!("{}{}", t.title(), if t.dirty() { " •" } else { "" });
                    if ui.selectable_label(active, title).clicked() {
                        select = Some(i);
                        ui.close();
                    }
                }
                kit::menu_sep(ui, p);
                if kit::menu_entry(ui, "", "fechar as outras", "", n_tabs > 1, false, p) {
                    tab_cmd = Some((app.active, TabCmd::CloseOthers));
                }
                if kit::menu_entry(ui, "", "fechar à direita", "", app.active + 1 < n_tabs, false, p) {
                    tab_cmd = Some((app.active, TabCmd::CloseRight));
                }
                kit::menu_sep(ui, p);
                if kit::menu_entry(ui, "", "próxima aba", "Ctrl+Tab", n_tabs > 1, false, p) {
                    cycle = Some(true);
                }
                if kit::menu_entry(ui, "", "aba anterior", "Ctrl+Shift+Tab", n_tabs > 1, false, p) {
                    cycle = Some(false);
                }
            });
            app.tabs_menu_open = menu_open;
            ui.add_space(4.0);
            let mut tools = |ui: &mut egui::Ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                // `tools` is laid out right to left: the first button is the
                // rightmost one. The right panel sits to the right of the
                // left panel's button, as in the rest of the app.
                let (g, tip) = if app.right_open { (icons::PANEL_RIGHT_CLOSE, "Esconder painel direito") } else { (icons::PANEL_RIGHT_OPEN, "Mostrar painel direito") };
                if icon_button(ui, g, tip, false, p).clicked() {
                    app.right_open = !app.right_open;
                }
                let (g, tip) = if app.left_open { (icons::PANEL_LEFT_CLOSE, "Esconder painel esquerdo") } else { (icons::PANEL_LEFT_OPEN, "Mostrar painel esquerdo") };
                if icon_button(ui, g, tip, false, p).clicked() {
                    app.left_open = !app.left_open;
                }
                // a book beside the notes, as beside the Journal
                let beside = app.side_reader.is_some();
                if icon_button(ui, icons::LIBRARY, if beside { "Fechar o leitor ao lado" } else { "Ler ao lado das notas" }, beside, p).clicked() {
                    if beside {
                        app.close_side_reader();
                    } else {
                        let book = app.tabs.get(app.active).and_then(|t| t.reader.as_ref()).and_then(|r| r.here());
                        app.read_beside_notes(book);
                    }
                }
                // the centre in panes: beside, below, the same note twice
                let split = app.split_shown();
                let sr = icon_button(ui, icons::SQUARE_SPLIT_HORIZONTAL, "Dividir a tela", split, p);
                egui::Popup::from_toggle_button_response(&sr).close_behavior(egui::PopupCloseBehavior::CloseOnClick).show(|ui| {
                    ui.set_min_width(250.0);
                    let note = app.tabs.get(app.active).is_some_and(|t| t.is_note());
                    for (g, label, cmd, on) in [
                        (icons::PANEL_RIGHT, "Dividir à direita", SplitCmd::Right, true),
                        (icons::ARROW_DOWN, "Dividir abaixo", SplitCmd::Down, true),
                        (icons::COPY, "A mesma nota à direita", SplitCmd::SameRight, note),
                        (icons::COPY, "A mesma nota abaixo", SplitCmd::SameDown, note),
                    ] {
                        if kit::menu_entry(ui, g, label, "", on, false, p) {
                            split_cmd = Some(cmd);
                        }
                    }
                    kit::menu_sep(ui, p);
                    let flip = if app.panes.as_ref().is_some_and(|n| n.stacked()) { "Pôr lado a lado" } else { "Pôr um em cima do outro" };
                    for (g, label, cmd) in [
                        (icons::ARROW_RIGHT_LEFT, flip, SplitCmd::Flip),
                        (icons::COLUMNS_3, "Igualar os tamanhos", SplitCmd::Even),
                        (icons::X, "Fechar este painel", SplitCmd::Close),
                        (icons::MINIMIZE, "Juntar todos os painéis", SplitCmd::Join),
                    ] {
                        if kit::menu_entry(ui, g, label, "", split, false, p) {
                            split_cmd = Some(cmd);
                        }
                    }
                    kit::menu_sep(ui, p);
                    ui.label(RichText::new("Arraste o topo de um painel, ou uma aba, para a borda de outro painel.").size(11.0).color(p.faint));
                });
                if let Some(t) = app.tabs.get_mut(app.active) {
                    if t.quadro.is_none() {
                        // the note's alignment, kept in its frontmatter
                        let cur = crate::align::TextAlign::of_note(&t.text);
                        let ar = icon_button(ui, cur.icon(), "Alinhamento do texto", false, p);
                        egui::Popup::from_toggle_button_response(&ar).close_behavior(egui::PopupCloseBehavior::CloseOnClick).show(|ui| {
                            ui.set_min_width(200.0);
                            for a in crate::align::ALL {
                                if kit::menu_entry(ui, a.icon(), a.label(), if a == cur { "atual" } else { "" }, true, false, p) && a != cur {
                                    crate::align::apply(ui.ctx(), t, a);
                                }
                            }
                        });
                        let (g, tip) = if t.mode == Mode::Edit { (icons::BOOK_OPEN, "Modo leitura (Ctrl+E)") } else { (icons::PENCIL, "Modo edição (Ctrl+E)") };
                        if icon_button(ui, g, tip, false, p).clicked() {
                            t.mode = if t.mode == Mode::Edit { Mode::Read } else { Mode::Edit };
                        }
                    }
                }
            };
            if compact_tools {
                ui.menu_button(kit::icon(icons::ELLIPSIS, 16.0), |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), &mut tools);
                }).response.on_hover_text("Ferramentas da nota");
            } else {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), &mut tools);
            }
        });
        if let Some(d) = dock {
            app.pane_drag = d;
        }
        if let Some(c) = split_cmd {
            use crate::panes::Side;
            match c {
                SplitCmd::Right => app.split_pane(Side::Right, false),
                SplitCmd::Down => app.split_pane(Side::Bottom, false),
                SplitCmd::SameRight => app.split_pane(Side::Right, true),
                SplitCmd::SameDown => app.split_pane(Side::Bottom, true),
                SplitCmd::Flip => app.flip_panes(),
                SplitCmd::Even => app.even_panes(),
                SplitCmd::Close => {
                    if let Some(u) = app.tabs.get(app.active).map(|t| t.uid) {
                        app.close_pane(u);
                    }
                }
                SplitCmd::Join => app.join_panes(),
            }
        }
        if let Some(i) = select {
            app.focus_tab(i);
        }
        if let Some(i) = close {
            app.close_tab(i);
        }
        if let Some(forward) = cycle {
            app.cycle_tab(forward);
        }
        if let Some((i, cmd)) = tab_cmd {
            match cmd {
                TabCmd::CloseOthers => app.close_other_tabs(i),
                TabCmd::CloseRight => app.close_tabs_right_of(i),
                TabCmd::Beside => app.show_beside(i),
                TabCmd::Twin => {
                    app.focus_tab(i);
                    app.split_pane(crate::panes::Side::Right, true);
                }
                TabCmd::Reveal | TabCmd::OpenExternal => {
                    if let (Some(v), Some(t)) = (&app.vault, app.tabs.get(i)) {
                        let abs = v.abs(&t.path);
                        let target = if matches!(cmd, TabCmd::Reveal) { abs.parent().map(|d| d.to_path_buf()).unwrap_or(abs) } else { abs };
                        let _ = open::that(target);
                    }
                }
            }
        }
    });
}

/// Thousands with a dot, as in pt-BR ("12.345").
fn fmt_n(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// What the status bar names: the vault, the mode and the active note's
/// words (a book or a board has none). The mode is still returned for
/// callers and tests, but the bar itself leaves it to the ribbon's active
/// button (Occam: no repeated mode label).
pub(crate) fn status_parts(app: &App, ctx: &egui::Context) -> (Option<String>, &'static str, Option<usize>) {
    let vault = app.vault.as_ref().map(|v| v.name.clone());
    // the Journal, the tracker and the WebCanvas fill the window; the note
    // behind them is not what is on the screen, so its count would lie
    let words = if app.journal_mode || app.tracker_mode || app.webcanvas_mode {
        None
    } else {
        app.tabs.get(app.active).filter(|t| t.is_note()).map(|t| t.words(ctx))
    };
    (vault, app.mode_label(), words)
}

pub fn status_bar(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    let (vault, _mode, words) = status_parts(app, ui.ctx());
    // `techne::installed` caches its lookup in a OnceLock; asking every
    // frame costs nothing.
    let techne = crate::techne::installed();
    egui::Panel::bottom("status").show_separator_line(false).exact_size(22.0).frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 3))).show(ui, |ui| {
        ui.horizontal(|ui| {
            let small = |s: String| RichText::new(s).size(11.5).color(p.faint_or());
            if app.vault.as_ref().is_some_and(|v| !v.indexed.load(std::sync::atomic::Ordering::SeqCst)) {
                ui.add(egui::Spinner::new().size(11.0).color(p.faint));
                ui.label(small("Indexando…".into()));
            }
            if app.templater.running > 0 {
                ui.label(small("Executando modelo…".into()));
            }
            if let Some(name) = &vault {
                ui.label(RichText::new(format!("cofre {name}")).size(11.5).color(p.muted));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                // Occam: the badge only appears when something is missing
                if !techne {
                    let state = ui.label(RichText::new("techne ausente").size(11.5).color(p.faint_or()));
                    state.on_hover_text(format!("techne não encontrado em {} — abrir no app do sistema", crate::techne::expected()));
                }
                if let Some(words) = words {
                    if let Some(t) = app.tabs.get(app.active) {
                        let chars = t.text.chars().count();
                        let back = app.vault.as_ref().map(|v| v.index.read().map(|ix| ix.inlinks(&t.path).len()).unwrap_or(0)).unwrap_or(0);
                        ui.label(small(format!("{back} {}", if back == 1 { "backlink" } else { "backlinks" })));
                        ui.label(small(format!("{} caracteres", fmt_n(chars as i64))));
                        ui.label(small(format!("{} palavras", fmt_n(words as i64))));
                    }
                }
            });
        });
    });
}

pub fn empty_state(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.26).max(30.0));
        ui.label(kit::icon(icons::FEATHER, 30.0).color(p.faint));
        ui.add_space(14.0);
        ui.label(RichText::new("Nada aberto").font(kit::medium(17.0)).color(p.text));
        ui.add_space(4.0);
        ui.label(RichText::new("Comece uma nota, abra um arquivo ou volte ao livro.").color(p.muted));
        ui.add_space(22.0);
        ui.allocate_ui(egui::vec2(300.0, 200.0), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            // Von Restorff: the one strong button of the empty state comes before the list
            if kit::primary_icon(ui, icons::SQUARE_PEN, "Nova nota", p).clicked() {
                app.new_note("");
            }
            ui.add_space(6.0);
            let rows = [(icons::SEARCH, "Ir para arquivo", "Ctrl+O"), (icons::CALENDAR_DAYS, "Nota de hoje", "")];
            for (i, (g, label, key)) in rows.into_iter().enumerate() {
                if kit::Row::new(label).icon(g).trailing(key).show(ui, p).clicked() {
                    match i {
                        0 => app.palette_ui = Some(crate::commands::Palette::files()),
                        1 => app.open_daily(ateliet_core::datefmt::today().date()),
                        _ => {}
                    }
                }
            }
            let recent: Vec<String> = app.recent.iter().take(6).cloned().collect();
            if !recent.is_empty() {
                ui.add_space(18.0);
                kit::section(ui, "Recentes", p);
                for r in recent {
                    if kit::Row::new(vault::basename(&r)).icon(icons::FILE_TEXT).show(ui, p).clicked() {
                        app.open(&r, true);
                    }
                }
            }
        });
    });
}

// ── dialogs ────────────────────────────────────────────────────────────────

/// Up to eight names for a many-delete confirmation, plus how many were left
/// out ("e mais N").
fn confirm_list(items: &[String]) -> (Vec<String>, usize) {
    let names: Vec<String> = items.iter().take(8).map(|it| vault::basename(it).to_string()).collect();
    (names, items.len().saturating_sub(8))
}

pub fn ask_dialog(app: &mut App, ctx: &egui::Context) {
    let p = app.palette;
    let Some(ask) = &mut app.ask else { return };
    let mut done: Option<bool> = None;
    let confirm = matches!(ask.kind, AskKind::ConfirmDelete(_) | AskKind::ConfirmDeleteMany(_));
    kit::scrim(ctx, p);
    egui::Window::new(ask.title.clone()).title_bar(false).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, [0.0, 140.0]).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.label(RichText::new(&ask.title).font(kit::medium(15.0)).color(p.text));
        ui.add_space(12.0);
        if confirm {
            ui.label(RichText::new("Os arquivos vão para a lixeira.").color(p.muted));
            if let AskKind::ConfirmDeleteMany(items) = &ask.kind {
                let (names, rest) = confirm_list(items);
                if !names.is_empty() {
                    ui.add_space(8.0);
                    for name in names {
                        ui.label(RichText::new(name).color(p.text));
                    }
                    if rest > 0 {
                        ui.label(RichText::new(format!("e mais {rest}")).color(p.muted));
                    }
                }
            }
        } else {
            let r = ui.add(egui::TextEdit::singleline(&mut ask.value).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 7)));
            r.request_focus();
        }
        ui.add_space(16.0);
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 32.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if confirm {
                // Fitts/Murphy: the safe way out is the large target at the right
                // edge; the destructive button sits to its left with 8 px of air,
                // and Enter never confirms a deletion — only the click does.
                ui.spacing_mut().item_spacing.x = 8.0;
                let cancel = ui.add(
                    egui::Button::new(RichText::new("Cancelar").color(p.text)).corner_radius(7.0).min_size(egui::vec2(96.0, 32.0)),
                );
                if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = Some(false);
                }
                if kit::danger(ui, "Excluir", p).clicked() {
                    done = Some(true);
                }
            } else {
                if kit::primary(ui, "Confirmar", p).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                }
                if kit::button(ui, None, "Cancelar", p).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = Some(false);
                }
            }
        });
    });
    if let Some(ok) = done {
        let ask = app.ask.take().unwrap();
        if !ok {
            return;
        }
        let value = ask.value.trim().to_string();
        match ask.kind {
            AskKind::Rename(from) if !value.is_empty() => app.rename(&from, &value),
            AskKind::NewFolder(parent) if !value.is_empty() => {
                let value = if cfg!(windows) { value.replace('\\', "/") } else { value };
                if let Some(problem) = crate::vault::name_problem(&value) {
                    app.toast(problem);
                } else if let Some(v) = &app.vault {
                    let path = if parent.is_empty() { value } else { format!("{parent}/{value}") };
                    if let Err(e) = std::fs::create_dir_all(v.abs(&path)) {
                        app.toast(format!("Não foi possível criar a pasta: {e}"));
                    }
                    app.vault.as_mut().unwrap().rescan();
                }
            }
            AskKind::WebCanvas if !value.is_empty() => app.open_webcanvas(&value),
            AskKind::ConfirmDelete(path) => app.delete(&path),
            AskKind::ConfirmDeleteMany(items) => {
                // a folder's contents go with it
                for it in items.iter().filter(|x| !items.iter().any(|y| y != *x && x.starts_with(&format!("{y}/")))) {
                    app.delete(it);
                }
                ctx.data_mut(|d| d.remove::<Selection>(Selection::id()));
            }
            AskKind::MoveMany(items) => {
                let folder = value.trim_matches('/').to_string();
                if let Some(v) = &app.vault {
                    let _ = std::fs::create_dir_all(v.abs(&folder));
                }
                for it in items.iter().filter(|x| !items.iter().any(|y| y != *x && x.starts_with(&format!("{y}/")))) {
                    if *it != folder && !folder.starts_with(&format!("{it}/")) {
                        move_into(app, it, &folder);
                    }
                }
                ctx.data_mut(|d| d.remove::<Selection>(Selection::id()));
            }
            _ => {}
        }
    }
}

pub fn toasts(app: &mut App, ctx: &egui::Context) {
    app.toasts.retain(|t| t.until > std::time::Instant::now());
    if app.toasts.is_empty() {
        return;
    }
    let p = app.palette;
    egui::Area::new(egui::Id::unique("toasts")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -44.0]).show(ctx, |ui| {
        for t in &app.toasts {
            let fill = if p.dark { egui::Color32::from_rgb(0xee, 0xee, 0xea) } else { egui::Color32::from_rgb(0x22, 0x22, 0x21) };
            let text = if p.dark { egui::Color32::from_rgb(0x1a, 0x1a, 0x1a) } else { egui::Color32::from_rgb(0xf4, 0xf4, 0xf1) };
            egui::Frame::new().fill(fill).corner_radius(9.0).inner_margin(egui::Margin::symmetric(14, 9)).shadow(egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: egui::Color32::from_black_alpha(40) }).show(ui, |ui| {
                ui.label(RichText::new(&t.text).color(text));
            });
            ui.add_space(6.0);
        }
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(500));
}

pub fn settings_window(app: &mut App, ctx: &egui::Context) {
    if !app.settings_open {
        return;
    }
    let p = app.palette;
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let mut retheme = false;
    let page_id = egui::Id::unique("settings-page");
    let mut page: usize = ctx.data(|d| d.get_temp(page_id)).unwrap_or(0);
    kit::scrim(ctx, p);
    let pages = [(icons::PALETTE, "Aparência"), (icons::PEN_LINE, "Editor"), (icons::CALENDAR_DAYS, "Notas diárias"), (icons::LAYOUT_TEMPLATE, "Templater"), (icons::TABLE, "Dataview"), (icons::CALENDAR, "Calendário"), (icons::FOLDER, "Arquivos e links"), (icons::COMMAND, "Atalhos"), (icons::INFO, "Sobre")];
    let frame = egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::ZERO).corner_radius(14.0);
    let win = egui::Window::new("settings").title_bar(false).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).frame(frame).show(ctx, |ui| {
        let Some(cfg) = app.cfg.clone() else { return };
        ui.set_width(760.0);
        ui.set_height(520.0);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.horizontal_top(|ui| {
            // categories
            let (side, _) = ui.allocate_exact_size(egui::vec2(200.0, 520.0), Sense::hover());
            let side_fill = p.bg_secondary;
            ui.painter().rect_filled(side, egui::CornerRadius { nw: 14, sw: 14, ne: 0, se: 0 }, side_fill);
            ui.painter().vline(side.right() - 0.5, side.y_range(), egui::Stroke::new(1.0_f32, p.border));
            ui.scope_builder(egui::UiBuilder::new().max_rect(side.shrink2(egui::vec2(10.0, 14.0))).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new("Configurações").font(kit::medium(14.0)).color(p.text));
                ui.add_space(12.0);
                for (i, (g, label)) in pages.iter().enumerate() {
                    if kit::Row::new(label).icon(g).selected(page == i).show(ui, p).clicked() {
                        page = i;
                    }
                }
            });
            // the page
            let (body, _) = ui.allocate_exact_size(egui::vec2(560.0, 520.0), Sense::hover());
            ui.scope_builder(egui::UiBuilder::new().max_rect(body.shrink2(egui::vec2(28.0, 22.0))).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(pages[page].1).font(kit::bold(18.0)).color(p.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::icon_button(ui, icons::X, "Fechar (Esc)", false, p).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(18.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let field = |ui: &mut egui::Ui, v: &mut String| ui.add(egui::TextEdit::singleline(v).desired_width(220.0).margin(egui::Margin::symmetric(8, 5))).changed();
                    match page {
                        0 if app.theme_browser.open => {
                            let cur = app.appearance.css_theme.clone();
                            if let Some(t) = app.theme_browser.ui(ui, &cfg.dir.join("themes"), &cur, p) {
                                app.appearance.css_theme = t;
                                app.appearance.load_css(&cfg);
                                retheme = true;
                            }
                        }
                        0 => {
                            crate::settings_pages::wallpaper_page(app, ui, &cfg, p);
                            ui.add_space(6.0);
                            kit::section(ui, "Cores e tipografia", p);
                            if kit::setting(ui, "Tema escuro", "Interface e notas em fundo escuro.", p, |ui| kit::toggle(ui, &mut app.appearance.dark, p).changed()) {
                                retheme = true;
                            }
                            let changed = kit::setting(ui, "Cor de destaque", "Links, seleção e botões principais.", p, |ui| {
                                let mut c = egui::Color32::from_rgb(app.appearance.accent[0], app.appearance.accent[1], app.appearance.accent[2]);
                                let r = ui.color_edit_button_srgba(&mut c);
                                if r.changed() {
                                    app.appearance.accent = [c.r(), c.g(), c.b()];
                                }
                                r.changed()
                            });
                            retheme |= changed;
                            let themes = crate::config::Appearance::themes(&cfg);
                            let cur = app.appearance.css_theme.clone();
                            let mut pick: Option<String> = None;
                            kit::setting(ui, "Tema da comunidade", "As cores do tema instalado em .anima/themes (o resto do CSS não é aplicado).", p, |ui| {
                                egui::ComboBox::from_id_salt("css-theme").width(180.0).selected_text(if cur.is_empty() { "Nenhum".to_string() } else { cur.clone() }).show_ui(ui, |ui| {
                                    if ui.selectable_label(cur.is_empty(), "Nenhum").clicked() {
                                        pick = Some(String::new());
                                    }
                                    for t in &themes {
                                        if ui.selectable_label(&cur == t, t.as_str()).clicked() {
                                            pick = Some(t.clone());
                                        }
                                    }
                                });
                            });
                            kit::setting(ui, "Explorar temas", "O catálogo de temas da comunidade do Anima, com prévias.", p, |ui| {
                                if kit::button(ui, Some(icons::PALETTE), "Explorar…", p).clicked() {
                                    app.theme_browser.open = true;
                                }
                            });
                            if let (Some(t), c) = (pick, &cfg) {
                                app.appearance.css_theme = t;
                                app.appearance.load_css(c);
                                retheme = true;
                            }
                            if kit::setting(ui, "Tamanho do texto", "O tamanho das notas; a interface não muda.", p, |ui| {
                                ui.spacing_mut().slider_width = 140.0;
                                ui.add(egui::Slider::new(&mut app.appearance.font_size, 12.0..=26.0).max_decimals(0)).changed()
                            }) {
                                retheme = true;
                            }
                        }
                        1 => {
                            if kit::setting(ui, "Largura de leitura", "Limita a largura do texto para uma leitura confortável.", p, |ui| kit::toggle(ui, &mut app.readable, p).changed()) {
                                cfg.merge("app.json", serde_json::json!({ "readableLineLength": app.readable }));
                            }
                            let mut read = app.default_mode == Mode::Read;
                            if kit::setting(ui, "Abrir em modo leitura", "Notas abrem renderizadas; Ctrl+E alterna.", p, |ui| kit::toggle(ui, &mut read, p).changed()) {
                                app.default_mode = if read { Mode::Read } else { Mode::Edit };
                                cfg.merge("app.json", serde_json::json!({ "defaultViewMode": if read { "preview" } else { "source" } }));
                            }
                            if kit::setting(ui, "Pré-visualização ao vivo", "Mostra a nota formatada, exceto o bloco em edição.", p, |ui| kit::toggle(ui, &mut app.live_preview, p).changed()) {
                                cfg.merge("app.json", serde_json::json!({ "livePreview": app.live_preview }));
                            }
                        }
                        2 => {
                            let mut changed = false;
                            changed |= kit::setting(ui, "Formato da data", "Como o nome da nota diária é escrito (ex.: YYYY-MM-DD).", p, |ui| field(ui, &mut app.daily.format));
                            changed |= kit::setting(ui, "Pasta", "Onde as notas diárias são criadas.", p, |ui| field(ui, &mut app.daily.folder));
                            changed |= kit::setting(ui, "Modelo", "Nota usada como ponto de partida.", p, |ui| field(ui, &mut app.daily.template));
                            if changed {
                                app.daily.save(&cfg);
                            }
                        }
                        3 => {
                            let mut changed = false;
                            if kit::setting(ui, "Pasta de modelos", "Onde ficam os modelos do Templater.", p, |ui| field(ui, &mut app.templater_settings.folder)) {
                                changed = true;
                            }
                            changed |= kit::setting(ui, "Rodar ao criar notas", "Uma nota nova recebe o modelo da pasta onde foi criada (a mais funda que tiver um).", p, |ui| kit::toggle(ui, &mut app.templater_settings.trigger_on_create, p).changed());
                            ui.add_space(10.0);
                            ui.label(RichText::new("Modelos por pasta").font(kit::medium(13.0)).color(p.text));
                            let mut remove = None;
                            for (i, (folder, template)) in app.templater_settings.folder_templates.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    changed |= ui.add(egui::TextEdit::singleline(folder).hint_text("pasta").desired_width(170.0)).changed();
                                    ui.label(RichText::new("→").color(p.faint));
                                    changed |= ui.add(egui::TextEdit::singleline(template).hint_text("modelo").desired_width(220.0)).changed();
                                    if kit::icon_button_sized(ui, icons::X, "Remover", false, p, 22.0, 12.0).clicked() {
                                        remove = Some(i);
                                    }
                                });
                            }
                            if let Some(i) = remove {
                                app.templater_settings.folder_templates.remove(i);
                                changed = true;
                            }
                            if kit::button(ui, Some(icons::PLUS), "Modelo para uma pasta", p).clicked() {
                                app.templater_settings.folder_templates.push((String::new(), String::new()));
                            }
                            ui.add_space(10.0);
                            ui.label(RichText::new("Modelos na paleta de comandos").font(kit::medium(13.0)).color(p.text));
                            ui.label(RichText::new("Cada um vira um comando “Templater: Inserir …”, que pode ganhar atalho em hotkeys.json.").size(12.0).color(p.faint));
                            let mut remove = None;
                            for (i, t) in app.templater_settings.hotkey_templates.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    changed |= ui.add(egui::TextEdit::singleline(t).hint_text("modelo").desired_width(400.0)).changed();
                                    if kit::icon_button_sized(ui, icons::X, "Remover", false, p, 22.0, 12.0).clicked() {
                                        remove = Some(i);
                                    }
                                });
                            }
                            if let Some(i) = remove {
                                app.templater_settings.hotkey_templates.remove(i);
                                changed = true;
                            }
                            if kit::button(ui, Some(icons::PLUS), "Modelo na paleta", p).clicked() {
                                app.templater_settings.hotkey_templates.push(String::new());
                            }
                            if changed {
                                app.templater_settings.save(&cfg);
                            }
                        }
                        4 => {
                            let mut dv_changed = false;
                            dv_changed |= kit::setting(ui, "Formato de data", "Como as datas aparecem em consultas.", p, |ui| field(ui, &mut app.dv_settings.date_format));
                            dv_changed |= kit::setting(ui, "Formato de data e hora", "", p, |ui| field(ui, &mut app.dv_settings.datetime_format));
                            if dv_changed {
                                app.caches.clear_queries();
                                let mut v = cfg.tool("dataview", "dataview");
                                if !v.is_object() {
                                    v = serde_json::json!({});
                                }
                                v["defaultDateFormat"] = serde_json::json!(app.dv_settings.date_format);
                                v["defaultDateTimeFormat"] = serde_json::json!(app.dv_settings.datetime_format);
                                cfg.merge("ateliet/dataview.json", v);
                            }
                        }
                        5 => {
                            let c = &mut app.calendar;
                            let mut wpd = c.words_per_dot as f32;
                            if kit::setting(ui, "Palavras por ponto", "Cada ponto sob um dia representa esta quantidade de palavras.", p, |ui| {
                                ui.spacing_mut().slider_width = 140.0;
                                ui.add(egui::Slider::new(&mut wpd, 50.0..=1000.0).max_decimals(0)).changed()
                            }) {
                                c.words_per_dot = wpd as u32;
                                cfg.merge("ateliet/calendar.json", serde_json::json!({ "wordsPerDot": c.words_per_dot }));
                            }
                        }
                        6 => crate::settings_pages::files_page(ui, &cfg, p),
                        7 => crate::settings_pages::hotkeys_page(app, ui, &cfg, p),
                        _ => {
                            ui.label(RichText::new("Ateliet").font(kit::bold(16.0)).color(p.text));
                            ui.add_space(4.0);
                            ui.label(RichText::new("Desenhado pelo próprio app, sem navegador embutido.").color(p.muted));
                            ui.add_space(16.0);
                            kit::section(ui, "Cofre", p);
                            ui.label(RichText::new(app.vault.as_ref().map(|v| v.root.display().to_string()).unwrap_or_default()).size(12.5).color(p.muted));
                            ui.add_space(16.0);
                            kit::section(ui, "Fontes", p);
                            ui.label(RichText::new("Inter (SIL OFL 1.1) · ícones Lucide (ISC)").size(12.5).color(p.muted));
                        }
                    }
                });
            });
        });
    });
    ctx.data_mut(|d| d.insert_temp(page_id, page));
    // a click outside closes (but not the click that opened it)
    if let Some(w) = win {
        let outside = ctx.input(|i| i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|pos| !w.response.rect.contains(pos) && pos.x > 48.0));
        if outside && !ctx.any_popup_open() {
            close = true;
        }
    }
    if retheme {
        if let Some(cfg) = &app.cfg {
            app.appearance.save(cfg);
        }
        app.palette = crate::theme::apply(ctx, &app.appearance);
        app.sync_surface();
        app.caches.clear_queries();
    }
    if close {
        app.settings_open = false;
    }
}

pub fn vault_picker(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let p = app.palette;
    egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg_secondary)).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.16).max(30.0));
            ui.label(kit::icon(icons::FEATHER, 34.0).color(p.accent_strong));
            ui.add_space(12.0);
            ui.label(RichText::new("Ateliet").font(kit::bold(30.0)).color(p.text));
            ui.add_space(4.0);
            ui.label(RichText::new("Escolha um cofre para começar.").color(p.muted));
            ui.add_space(26.0);
            let mut chosen = None;
            egui::Frame::new().fill(p.bg).stroke(egui::Stroke::new(1.0_f32, p.border)).corner_radius(12.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                ui.set_width(460.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                let vaults = config::known_vaults();
                if vaults.is_empty() {
                    ui.add_space(10.0);
                    ui.label(RichText::new("Nenhum cofre aberto ainda.").color(p.faint));
                    ui.add_space(10.0);
                }
                for v in vaults.into_iter().take(10) {
                    let name = v.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let parent = v.parent().map(|d| d.display().to_string()).unwrap_or_default();
                    let mut row = kit::Row::new(&name).icon(icons::FOLDER_CLOSED).trailing(parent);
                    row.height = 38.0;
                    if row.show(ui, p).clicked() {
                        chosen = Some(v);
                    }
                }
            });
            ui.add_space(16.0);
            if kit::primary_icon(ui, icons::FOLDER_OPEN, "Abrir pasta como cofre", p).clicked() {
                chosen = rfd::FileDialog::new().pick_folder();
            }
            if let Some(v) = chosen {
                app.open_vault(&ctx, v);
            }
        });
    });
}

/// "Atualizar o Ateliet": what changed upstream, the build's progress, restart.
pub fn update_window(app: &mut App, ctx: &egui::Context) {
    if !app.updater.open {
        return;
    }
    use crate::update::State;
    let p = app.palette;
    let mut close = false;
    let mut save_and_restart = false;
    let mut choose_source = false;
    kit::scrim(ctx, p);
    egui::Window::new("update").title_bar(false).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, -20.0]).show(ctx, |ui| {
        let u = &mut app.updater;
        ui.set_width(440.0);
        ui.label(RichText::new("Atualizações").font(kit::medium(17.0)).color(p.text));
        ui.add_space(8.0);
        let mut auto = u.auto;
        if kit::setting(ui, "Atualizar automaticamente", "Prepara novas versões em segundo plano. Você escolhe quando reiniciar.", p, |ui| kit::toggle(ui, &mut auto, p).changed()) {
            u.set_auto(auto);
        }
        ui.add_space(6.0);
        match u.state {
            State::Checking => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0));
                    ui.label(RichText::new("Procurando atualizações…").color(p.muted));
                });
            }
            State::Building => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0));
                    let texto = if u.step.is_empty() {
                        "Preparando a nova versão…".to_string()
                    } else {
                        format!("Atualizando: {}…", u.step)
                    };
                    ui.label(RichText::new(texto).color(p.muted));
                });
            }
            State::Ready => {
                let texto = if u.updates_suite() {
                    "A suíte foi atualizada (anima, ateliet e techne). Reinicie quando terminar seu trabalho."
                } else {
                    "Atualização pronta. Reinicie quando terminar seu trabalho."
                };
                ui.label(RichText::new(texto).color(p.text));
                if u.cleaned.bytes > 0 {
                    ui.label(RichText::new(format!("{} de artefatos de build antigos removidos.", crate::update::human_size(u.cleaned.bytes))).size(11.0).color(p.muted));
                }
            }
            State::Failed => {
                let texto = if u.updates_suite() {
                    "Não foi possível atualizar a suíte. Tente novamente."
                } else {
                    "Não foi possível preparar a atualização. Tente novamente."
                };
                ui.label(RichText::new(texto).color(p.error));
            }
            State::Idle => match &u.status {
                Some(s) if s.available => {
                    let texto = if u.updates_suite() {
                        "Uma nova versão da suíte (anima, ateliet e techne) está disponível."
                    } else {
                        "Uma nova versão está disponível."
                    };
                    ui.label(RichText::new(texto).color(p.text));
                }
                Some(_) => {
                    let texto = if u.updates_suite() {
                        "A suíte está atualizada."
                    } else {
                        "O Ateliet está atualizado."
                    };
                    ui.label(RichText::new(texto).color(p.muted));
                }
                None => {}
            },
        }
        if u.error.is_some() || !u.log.is_empty() || u.status.is_some() {
            ui.add_space(8.0);
            egui::CollapsingHeader::new("Detalhes da atualização").default_open(false).show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(170.0).id_salt("update-details").show(ui, |ui| {
                    if let Ok(dir) = u.source() {
                        ui.label(RichText::new(format!("Pasta: {}", dir.display())).size(10.5).color(p.faint));
                    }
                    if let Some(s) = &u.status {
                        ui.label(RichText::new(format!("{} · {} → {}", s.upstream, &s.current[..s.current.len().min(8)], &s.latest[..s.latest.len().min(8)])).size(11.0).monospace().color(p.faint));
                        for commit in &s.commits { ui.label(RichText::new(commit).size(11.0).color(p.muted)); }
                    }
                    if let Some(error) = &u.error { ui.label(RichText::new(error).size(11.0).color(p.error)); }
                    for line in &u.log { ui.label(RichText::new(line).size(11.0).monospace().color(p.muted)); }
                });
            });
        }
        ui.add_space(10.0);
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            match u.state {
                State::Ready => {
                    if kit::primary(ui, "Reiniciar agora", p).clicked() {
                        save_and_restart = true;
                    }
                }
                State::Idle if u.status.as_ref().is_some_and(|s| s.available) => {
                    if kit::primary(ui, "Atualizar", p).clicked() {
                        u.update();
                    }
                }
                State::Failed => {
                    // A failed build must be retryable without restarting the
                    // app; checking again alone would not rebuild the same commit.
                    if kit::primary(ui, "Tentar novamente", p).clicked() {
                        u.update();
                    }
                }
                State::Idle => {
                    if kit::button(ui, Some(icons::ROTATE_CW), "Procurar de novo", p).clicked() {
                        u.state = State::Idle;
                        u.check();
                    }
                }
                _ => {}
            }
            if kit::button(ui, Some(icons::FOLDER_OPEN), "Escolher pasta…", p).clicked() {
                choose_source = true;
            }
            if kit::button(ui, None, "Fechar", p).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
        });
    });
    if choose_source {
        if let Some(folder) = rfd::FileDialog::new().set_title("Pasta do repositório do Ateliet").pick_folder() {
            if let Err(e) = app.updater.set_source(folder) {
                app.updater.error = Some(e);
                app.updater.state = State::Failed;
            }
        }
    }
    if close {
        app.updater.open = false;
    }
    if save_and_restart {
        app.save_all();
        app.updater.restart();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel() -> Selection {
        Selection { order: ["A", "B", "C", "D", "E"].iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }
    const SHIFT: egui::Modifiers = egui::Modifiers { shift: true, ..egui::Modifiers::NONE };
    const CMD: egui::Modifiers = egui::Modifiers::COMMAND;

    #[test]
    fn shift_selects_a_range_from_the_last_click() {
        let mut s = sel();
        assert!(!s.click("B", egui::Modifiers::NONE, None), "a plain click opens");
        assert!(s.click("D", SHIFT, None));
        assert_eq!(s.items, ["B", "C", "D"]);
        // the anchor stays: Shift again moves the other end
        s.click("A", SHIFT, None);
        assert_eq!(s.items, ["A", "B"]);
        // with nothing clicked yet, the range starts at the open note
        let mut s = sel();
        s.click("E", SHIFT, Some("C"));
        assert_eq!(s.items, ["C", "D", "E"]);
    }

    #[test]
    fn command_adds_and_removes_one() {
        let mut s = sel();
        s.click("D", CMD, Some("A"));
        assert_eq!(s.items, ["A", "D"], "the open note starts the selection");
        s.click("A", CMD, Some("A"));
        assert_eq!(s.items, ["D"]);
        assert!(s.group("D").is_none(), "one item is not a group");
        s.click("E", CMD, None);
        assert_eq!(s.group("E").unwrap(), ["D", "E"]);
        s.click("B", egui::Modifiers::NONE, None);
        assert!(s.items.is_empty());
    }

    fn filter_tree() -> Folder {
        let mut images = Folder::default();
        images.files.insert("Capa.png".into(), "Imagens/Capa.png".into());
        let mut notes = Folder::default();
        notes.files.insert("Nota.md".into(), "Pasta/Nota.md".into());
        notes.files.insert("outra.md".into(), "Pasta/outra.md".into());
        let mut root = Folder::default();
        root.folders.insert("Imagens".into(), images);
        root.folders.insert("Pasta".into(), notes);
        root.files.insert("Rascunho.md".into(), "Rascunho.md".into());
        root
    }

    #[test]
    fn the_explorer_filter_matches_names_and_prunes_empty_folders() {
        assert!(filter_matches("Pasta/Nota.md", "nota"));
        assert!(filter_matches("Pasta/Nota.md", "pasta"));
        assert!(!filter_matches("Pasta/Nota.md", "capa"));
        let root = filter_tree();
        assert!(folder_has_match(&root, "capa"), "the folder with the match stays");
        assert!(folder_has_match(&root, "pasta"), "a folder name finds what is inside");
        assert!(folder_has_match(&root, "rascunho"));
        assert!(!folder_has_match(&root, "cinema"), "nothing leads there");
    }

    fn workspace(tag: &str) -> (crate::app::App, egui::Context, std::path::PathBuf) {
        let ctx = egui::Context::default();
        let mut app = crate::app::App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        let root = std::env::temp_dir().join(format!("ateliet-chrome-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Nota.md"), "uma duas três").unwrap();
        app.vault = Some(crate::vault::Vault::open(&root, ctx.clone()));
        app.open("Nota.md", true);
        (app, ctx, root)
    }

    #[test]
    fn a_many_delete_confirmation_lists_at_most_eight_names() {
        let items: Vec<String> = (1..=11).map(|i| format!("Pasta/Nota {i}.md")).collect();
        let (names, rest) = confirm_list(&items);
        assert_eq!(names.len(), 8);
        assert_eq!(names[0], "Nota 1");
        assert_eq!(rest, 3, "the rest is summed up as “e mais 3”");
        let (names, rest) = confirm_list(&items[..3]);
        assert_eq!(names, ["Nota 1", "Nota 2", "Nota 3"]);
        assert_eq!(rest, 0);
    }

    #[test]
    fn the_status_names_the_vault_the_mode_and_the_words() {
        let (mut app, ctx, root) = workspace("status");
        let name = root.file_name().unwrap().to_string_lossy().to_string();
        let (vault, mode, words) = status_parts(&app, &ctx);
        assert_eq!(vault.as_deref(), Some(name.as_str()));
        assert_eq!(mode, "nota");
        assert_eq!(words, Some(3));

        app.journal_mode = true;
        assert_eq!(app.mode_label(), "journal");
        assert_eq!(status_parts(&app, &ctx).2, None, "the Journal has no note count");
        app.journal_mode = false;
        app.tracker_mode = true;
        assert_eq!(app.mode_label(), "tracker");
        assert_eq!(status_parts(&app, &ctx).2, None, "the tracker has no note count");
        app.tracker_mode = false;
        app.tabs[0].reader = Some(Box::new(crate::reader_ui::Reader::new(crate::reader_ui::SHELF, false)));
        assert_eq!(app.mode_label(), "leitor");
        assert_eq!(status_parts(&app, &ctx).2, None, "a book has no word count");
        drop(app);
        drop(ctx);
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod video_panel_tests {
    use super::*;
    

    /// A note open beside the support panel, and a video in the vault.
    fn window(tag: &str) -> (crate::app::App, egui::Context, std::path::PathBuf) {
        let ctx = egui::Context::default();
        let mut app = crate::app::App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        let root = std::env::temp_dir().join(format!("ateliet-videos-panel-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Anexos")).unwrap();
        std::fs::write(root.join("Nota.md"), "# Nota\n\nPrimeiro parágrafo.\n").unwrap();
        // The list only reads the file's name and size; the player comes later.
        std::fs::write(root.join("clipe.mp4"), b"video").unwrap();
        app.vault = Some(crate::vault::Vault::open(&root, ctx.clone()));
        app.open("Nota.md", true);
        app.tabs[0].mode = crate::app::Mode::Edit;
        app.right_open = true;
        app.right_tab = crate::app::RightTab::Videos;
        (app, ctx, root)
    }

    fn frame(app: &mut crate::app::App, ctx: &egui::Context, t: f64, events: Vec<egui::Event>) {
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 820.0));
        let _ = crate::testutil::run_pass(&ctx, egui::RawInput { screen_rect: Some(bounds), time: Some(t), events, ..Default::default() }, |ctx| app.update(ctx, &mut eframe::Frame::_new_kittest()));
    }

    fn step(app: &mut crate::app::App, ctx: &egui::Context, t: &mut f64, events: Vec<egui::Event>) {
        *t += 0.01;
        frame(app, ctx, *t, events);
    }

    #[test]
    fn a_video_dragged_from_the_explorer_lands_in_the_note() {
        let (mut app, ctx, root) = window("drag");
        let mut t = 1.0;
        step(&mut app, &ctx, &mut t, vec![]);
        let target = egui::pos2(560.0, 320.0);
        let mut landed = false;
        // The explorer's rows: try each, dragging to the note's text.
        'rows: for y in (80..360).step_by(7) {
            let from = egui::pos2(110.0, y as f32);
            step(&mut app, &ctx, &mut t, vec![egui::Event::PointerMoved(from)]);
            step(&mut app, &ctx, &mut t, vec![egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
            for i in 1..=8 {
                let p = from + (target - from) * (i as f32 / 8.0);
                step(&mut app, &ctx, &mut t, vec![egui::Event::PointerMoved(p)]);
            }
            step(&mut app, &ctx, &mut t, vec![egui::Event::PointerButton { pos: target, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
            step(&mut app, &ctx, &mut t, vec![]);
            if app.tabs[0].text.contains("![[clipe.mp4]]") {
                landed = true;
                break 'rows;
            }
        }
        let text = app.tabs[0].text.clone();
        assert!(landed, "the video from the explorer goes into the note: {text}");
        drop(app);
        drop(ctx);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_support_panel_lists_videos_and_a_click_puts_one_in_the_note() {
        let (mut app, ctx, root) = window("list");
        frame(&mut app, &ctx, 1.0, vec![]);
        assert!(app.vault.as_ref().unwrap().files.iter().any(|e| e.path == "clipe.mp4"));
        // The first row sits under the panel's header, inside the last 290 points.
        let row = egui::pos2(1100.0, 112.0);
        frame(&mut app, &ctx, 1.1, vec![egui::Event::PointerMoved(row)]);
        frame(&mut app, &ctx, 1.2, vec![egui::Event::PointerButton { pos: row, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
        frame(&mut app, &ctx, 1.3, vec![egui::Event::PointerButton { pos: row, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
        let text = app.tabs[0].text.clone();
        assert!(text.contains("![[clipe.mp4]]"), "the click embeds the video: {text}");
        drop(app);
        drop(ctx);
        let _ = std::fs::remove_dir_all(&root);
    }
}
