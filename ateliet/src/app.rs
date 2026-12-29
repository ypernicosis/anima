//! The application: vault, tabs, sidebars, editor/reading view, commands.

use crate::config::{self, Appearance, VaultConfig};
use crate::daily::{self, DailySettings};
use crate::host::{Caches, RenderHost};
use crate::markdown::{self, Action, Doc, Host as _, Renderer};
use crate::panels;
use crate::templater::{self, Templater, TemplaterSettings};
use crate::theme::{self, Palette};
use crate::vault::{self, Vault};
use crate::{commands, editor};
use ateliet_core::dataview::Settings;
use eframe::egui::{self, KeyboardShortcut};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Edit,
    Read,
}

pub struct Tab {
    /// Who this tab is, for the panes (two tabs can show the same note).
    pub uid: u64,
    /// The text last copied between tabs of the same note (a hash).
    pub sync: u64,
    pub path: String,
    pub text: String,
    pub saved: String,
    pub mode: Mode,
    pub doc: Option<(u64, Arc<Doc>)>,
    pub last_edit: Option<Instant>,
    /// Cursor (char index) last seen in the editor.
    pub cursor: usize,
    pub highlight: editor::HighlightCache,
    pub find: crate::find::Find,
    /// A heading line to scroll to on the next frame.
    pub scroll_to: Option<usize>,
    /// Ask the editor for keyboard focus once, the next time it is drawn: set
    /// when the user opens a note (palette, link, ⌘O, --continue, system file),
    /// never on session restore or a split.
    pub focus_pending: bool,
    pub live: crate::live::LiveState,
    /// A Kanban board or Excalidraw drawing open in the Quadro.
    pub quadro: Option<Box<crate::quadro_ui::QuadroEditor>>,
    /// A book (EPUB, PDF, comic) open in the reader, or the shelf.
    pub reader: Option<Box<crate::reader_ui::Reader>>,
    /// Paths this tab showed before (back) and after going back (forward).
    pub back: Vec<String>,
    pub fwd: Vec<String>,
}

impl Tab {
    pub fn dirty(&self) -> bool {
        if let Some(q) = &self.quadro {
            return q.dirty;
        }
        self.text != self.saved
    }

    pub fn title(&self) -> String {
        if let Some(q) = &self.quadro {
            return q.title();
        }
        if let Some(r) = &self.reader {
            return r.title();
        }
        vault::basename(&self.path).to_string()
    }

    pub fn doc(&mut self) -> Arc<Doc> {
        let k = editor::text_hash(&self.text);
        match &self.doc {
            Some((key, d)) if *key == k => d.clone(),
            _ => {
                let d = Arc::new(markdown::parse(&self.text));
                self.doc = Some((k, d.clone()));
                d
            }
        }
    }

    /// The parsed note for what can show it a moment late (the outline):
    /// while the note is being typed, the last parse, so a long note is not
    /// parsed again at every key; parsed again once the typing pauses.
    pub fn doc_settled(&mut self, ctx: &egui::Context) -> Arc<Doc> {
        const PAUSE: Duration = Duration::from_millis(600);
        let typing = self.last_edit.is_some_and(|t| t.elapsed() < PAUSE);
        match &self.doc {
            Some((_, d)) if typing => {
                ctx.request_repaint_after(PAUSE);
                d.clone()
            }
            _ => self.doc(),
        }
    }

    /// The note's words for what shows them every frame (the status bar, the
    /// focus panel): while it is being typed, the count from before the last
    /// keys; counted again once the typing pauses.
    pub fn words(&self, ctx: &egui::Context) -> usize {
        const PAUSE: Duration = Duration::from_millis(600);
        let typing = self.last_edit.is_some_and(|t| t.elapsed() < PAUSE);
        if typing {
            ctx.request_repaint_after(PAUSE);
        }
        word_count(&self.text, self.uid, typing)
    }

    pub fn editor_id(&self) -> egui::Id {
        egui::Id::unique(("editor", self.uid, &self.path))
    }

    /// A plain note (not a drawing or a book).
    pub fn is_note(&self) -> bool {
        self.quadro.is_none() && self.reader.is_none()
    }

    fn text_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.text.hash(&mut h);
        self.saved.hash(&mut h);
        h.finish()
    }
}

/// The height of the strip on top of each pane when the centre is divided.
const PANE_HEAD: f32 = 30.0;

/// The words of a note, remembered per tab: the status bar asks every
/// frame. With `stale_ok` (the note is being typed) the last count stands.
fn word_count(text: &str, slot: u64, stale_ok: bool) -> usize {
    thread_local! {
        static SEEN: std::cell::RefCell<Vec<(u64, (usize, u64), usize)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        let at = seen.iter().position(|(s, _, _)| *s == slot);
        if stale_ok {
            if let Some(i) = at {
                return seen[i].2;
            }
        }
        let key = (text.len(), editor::text_hash(text));
        if let Some(i) = at.filter(|&i| seen[i].1 == key) {
            return seen[i].2;
        }
        let n = ateliet_core::scriptorium::count_words(text);
        if let Some(i) = at {
            seen.remove(i);
        }
        seen.insert(0, (slot, key, n));
        seen.truncate(32);
        n
    })
}

/// A new tab's `uid`.
pub fn next_uid() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeftTab {
    Files,
    Search,
    Bookmarks,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RightTab {
    Backlinks,
    Outline,
    Tags,
    Calendar,
    Videos,
}

pub struct Toast {
    pub text: String,
    pub until: Instant,
}

/// A small dialog waiting for text (rename, new note…).
pub struct Ask {
    pub title: String,
    pub value: String,
    pub kind: AskKind,
}

#[derive(Clone, Debug)]
pub enum AskKind {
    Rename(String),
    NewFolder(String),
    ConfirmDelete(String),
    /// Several explorer items: to the trash, or into a folder (typed).
    ConfirmDeleteMany(Vec<String>),
    MoveMany(Vec<String>),
    /// Nome do webcanvas a abrir ou criar.
    WebCanvas,
}

pub struct App {
    pub vault: Option<Vault>,
    pub cfg: Option<VaultConfig>,
    pub appearance: Appearance,
    pub palette: Palette,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub left_open: bool,
    pub right_open: bool,
    pub left_tab: LeftTab,
    pub right_tab: RightTab,
    /// The explorer's filter: the field is open and what it hides.
    pub files_filter: String,
    pub files_filter_open: bool,
    /// The "todas as abas" menu, open by the chevron (or by a screenshot).
    pub tabs_menu_open: bool,
    pub caches: Caches,
    pub dv_settings: Settings,
    pub daily: DailySettings,
    pub templater_settings: TemplaterSettings,
    /// The egui context (for work started outside a frame's UI code).
    pub ctx: Option<egui::Context>,
    pub theme_browser: crate::settings_pages::ThemeBrowser,
    /// The animated or still backdrop behind the paper.
    pub wallpaper: crate::wallpaper::Wallpaper,
    /// The centre divided in panes (`None`: one pane, the active tab).
    pub panes: Option<crate::panes::Node>,
    /// Tabs living in windows of their own (each one left the main window).
    pub windows: Vec<crate::windows::NoteWindow>,
    /// The OS window icon, for the windows opened later.
    #[allow(dead_code)]
    pub icon: Option<egui::IconData>,
    /// The tab being drawn in its window right now: session saves keep it
    /// with the windows although it is briefly among `tabs` for the drawing.
    pub window_in_flight: Option<u64>,
    /// The tab of the pane in use last frame.
    pane_focus: u64,
    /// A pane (or a tab from the bar) being dragged to another place.
    pub pane_drag: Option<u64>,
    pub templater: Templater,
    pub search: panels::SearchState,
    pub calendar: panels::CalendarState,
    pub palette_ui: Option<commands::Palette>,
    pub toasts: Vec<Toast>,
    pub ask: Option<Ask>,
    pub settings_open: bool,
    pub readable: bool,
    pub default_mode: Mode,
    /// Editing shows the note rendered except the block being edited (Anima's Live Preview).
    pub live_preview: bool,
    pub locale: String,
    pub hotkeys: Vec<(String, KeyboardShortcut)>,
    pub recent: Vec<String>,
    /// The Journal's notebooks fill the window (the third mode).
    pub journal_mode: bool,
    pub journal: crate::journal_ui::Journal,
    /// The tracker's habits and tasks fill the window (the fourth mode).
    pub tracker_mode: bool,
    pub tracker: crate::tracker_ui::Tracker,
    /// Filme: pré-produção (lista de planos, locações, referências, diárias).
    pub film_mode: bool,
    pub film: crate::film_mode::FilmMode,
    /// O WebCanvas: estúdio de pesquisa visual em tela cheia (não é aba).
    pub webcanvas_mode: bool,
    pub webcanvas: crate::webcanvas_ui::WebCanvasWorkspace,
    /// The reader beside the Journal or the notes ("Ler ao lado").
    pub side_reader: Option<Box<crate::reader_ui::Reader>>,
    /// The vault's pictures for the Journal's material panel.
    pub pictures: crate::pictures::Pictures,
    /// Set while going back (true) or forward (false) in a tab's history.
    nav: Option<bool>,
    /// Unlinked mentions of a note: (note, index generation, [(source, offset, line)]).
    pub unlinked: Option<(String, u64, Vec<(String, usize, String)>)>,
    /// A link hovered: its target, since when, where; and the preview's rect.
    hover: Option<(String, Instant, egui::Pos2)>,
    hover_rect: Option<egui::Rect>,
    pub updater: crate::update::Updater,
    pub video: crate::work_video::Video,
    pub video_tools: crate::video_tools::Tools,
    themed: bool,
    last_generation: u64,
    /// A screenshot requested by `ATELIET_SCREENSHOT`, for layout work.
    screenshot_started: Option<Instant>,
    screenshot_taken: bool,
}

fn normalize_locale(l: &str) -> Option<String> {
    let l = l
        .split('.')
        .next()
        .unwrap_or("")
        .replace('_', "-")
        .to_lowercase();
    (!l.is_empty() && l != "c" && l != "posix").then_some(l)
}

fn system_locale() -> String {
    // Unix shells expose the locale in the environment; Windows normally
    // does not, so ask the system when those are absent.
    std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LC_MESSAGES"))
        .or_else(|_| std::env::var("LANG"))
        .ok()
        .and_then(|l| normalize_locale(&l))
        .or_else(|| sys_locale::get_locale().and_then(|l| normalize_locale(&l)))
        .unwrap_or_else(|| "en".into())
}

impl App {
    pub fn new(cc: &eframe::CreationContext, vault: Option<PathBuf>) -> App {
        crate::fonts::install(&cc.egui_ctx);
        crate::fonts::warm_book_fonts();
        let mut app = App {
            vault: None,
            cfg: None,
            appearance: Appearance::default(),
            palette: Palette::new(&Appearance::default()),
            tabs: Vec::new(),
            active: 0,
            left_open: true,
            right_open: true,
            left_tab: LeftTab::Files,
            right_tab: RightTab::Calendar,
            files_filter: String::new(),
            files_filter_open: false,
            tabs_menu_open: false,
            caches: Caches::default(),
            dv_settings: Settings::default(),
            daily: DailySettings::default(),
            templater_settings: TemplaterSettings::default(),
            ctx: None,
            theme_browser: crate::settings_pages::ThemeBrowser::new(),
            wallpaper: Default::default(),
            panes: None,
            windows: Vec::new(),
            window_in_flight: None,
            icon: eframe::icon_data::from_png_bytes(include_bytes!("../icons/icon.png")).ok(),
            pane_focus: 0,
            pane_drag: None,
            templater: Templater::default(),
            search: Default::default(),
            calendar: panels::CalendarState::new(),
            palette_ui: None,
            toasts: Vec::new(),
            ask: None,
            settings_open: false,
            readable: true,
            default_mode: Mode::Edit,
            live_preview: true,
            locale: system_locale(),
            hotkeys: Vec::new(),
            recent: Vec::new(),
            pictures: Default::default(),
            journal_mode: false,
            journal: Default::default(),
            tracker_mode: false,
            tracker: Default::default(),
            film_mode: false,
            film: Default::default(),
            webcanvas_mode: false,
            webcanvas: Default::default(),
            side_reader: None,
            nav: None,
            unlinked: None,
            hover: None,
            hover_rect: None,
            updater: crate::update::Updater::new(),
            video: Default::default(),
            video_tools: Default::default(),
            themed: false,
            last_generation: 0,
            screenshot_started: None,
            screenshot_taken: false,
        };
        if let Some(v) = vault {
            app.open_vault(&cc.egui_ctx, v);
        }
        app
    }

    pub fn open_vault(&mut self, ctx: &egui::Context, root: PathBuf) {
        self.save_all();
        if self.tabs.iter().any(Tab::dirty)
            || self
                .windows
                .iter()
                .filter_map(|w| w.tab.as_ref())
                .any(Tab::dirty)
        {
            return;
        }
        self.windows.clear();
        self.window_in_flight = None;
        config::remember_vault(&root);
        // `VaultConfig::new` resolve a pasta de configuração e migra a legada
        // para `.anima` quando for a única existente.
        let cfg = VaultConfig::new(&root);
        self.appearance = Appearance::load(&cfg);
        self.wallpaper = crate::wallpaper::Wallpaper::load(&cfg);
        self.daily = DailySettings::load(&cfg);
        self.templater_settings = TemplaterSettings::load(&cfg);
        let dv = cfg.tool("dataview", "dataview");
        let s = |k: &str, d: &str| {
            dv[k]
                .as_str()
                .filter(|x| !x.is_empty())
                .unwrap_or(d)
                .to_string()
        };
        self.dv_settings = Settings {
            date_format: s("defaultDateFormat", "MMMM dd, yyyy"),
            datetime_format: s("defaultDateTimeFormat", "h:mm a - MMMM dd, yyyy"),
            locale: self.locale.clone(),
            null_as: s("renderNullAs", "\\-"),
            id_column: s("tableIdColumnName", "File"),
            group_column: s("tableGroupColumnName", "Group"),
            show_count: true,
        };
        let appj = cfg.read("app.json");
        self.readable = appj["readableLineLength"].as_bool().unwrap_or(true);
        self.default_mode = if appj["defaultViewMode"].as_str() == Some("preview") {
            Mode::Read
        } else {
            Mode::Edit
        };
        self.live_preview = appj["livePreview"].as_bool().unwrap_or(true);
        self.calendar.load(&cfg);
        self.hotkeys = commands::load_hotkeys(&cfg);
        let session = cfg.read("ateliet/native-session.json");
        self.tabs.clear();
        self.caches = Caches::default();
        self.pictures = Default::default();
        self.journal.save_all();
        self.journal = Default::default();
        self.journal_mode = false;
        self.tracker = Default::default();
        self.tracker_mode = false;
        self.close_film();
        self.film = Default::default();
        self.webcanvas_mode = false;
        self.webcanvas.shutdown();
        self.webcanvas = Default::default();
        self.vault = Some(Vault::open(&root, ctx.clone()));
        self.cfg = Some(cfg);
        self.themed = false;
        // Sessões antigas guardavam o webcanvas como aba `webcanvas:<nome>`.
        // Agora ele vira o modo de tela cheia, sem criar aba de nota no topo.
        let mut webcanvas_restore: Option<String> = None;
        // reopen the tabs of the last session
        if let Some(tabs) = session["tabs"].as_array() {
            // the saved tab at each place, by uid (a note open twice comes back twice)
            let mut uids: Vec<Option<u64>> = Vec::new();
            for t in tabs.iter().map(|t| t.as_str().unwrap_or("")) {
                if let Some(name) = ateliet_core::webcanvas::tab_name(t) {
                    if webcanvas_restore.is_none() {
                        webcanvas_restore = Some(name.to_string());
                    }
                    uids.push(None);
                    continue;
                }
                let mut uid = None;
                if !t.is_empty()
                    && (self.vault.as_ref().unwrap().abs(t).is_file()
                        || t == crate::reader_ui::SHELF)
                {
                    if let Some(j) = self.tabs.iter().position(|x| x.path == t && x.is_note()) {
                        uid = self.clone_tab(j).map(|k| self.tabs[k].uid);
                    } else {
                        let n = self.tabs.len();
                        self.open(t, true);
                        uid = (self.tabs.len() > n).then(|| self.tabs[self.active].uid);
                    }
                }
                uids.push(uid);
            }
            // the tabs that were in windows of their own
            let win_paths: Vec<String> = session["windows"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            for p in win_paths {
                if let Some(name) = ateliet_core::webcanvas::tab_name(&p) {
                    if webcanvas_restore.is_none() {
                        webcanvas_restore = Some(name.to_string());
                    }
                    continue;
                }
                if !p.is_empty()
                    && (self.vault.as_ref().unwrap().abs(&p).is_file()
                        || p == crate::reader_ui::SHELF)
                {
                    self.open_in_window(&p);
                }
            }
            let saved_active = session["active"].as_u64().unwrap_or(0) as usize;
            let by_uid =
                |u: Option<u64>, tabs: &[Tab]| u.and_then(|u| tabs.iter().position(|t| t.uid == u));
            self.active = by_uid(uids.get(saved_active).copied().flatten(), &self.tabs)
                .unwrap_or(self.tabs.len().saturating_sub(1));
            // the panes as they were left
            self.panes = crate::panes::Node::from_json(&session["panes"], &|v| {
                v.as_u64()
                    .and_then(|i| uids.get(i as usize).copied().flatten())
            });
            // (a session from before: two panes)
            if self.panes.is_none() {
                let other = session["split"]
                    .as_str()
                    .and_then(|sp| self.tabs.iter().position(|t| t.path == sp))
                    .filter(|&i| i != self.active);
                if let (Some(o), Some(a)) = (other, self.tabs.get(self.active)) {
                    let right = session["split_right"].as_bool().unwrap_or(true);
                    let f = session["split_frac"]
                        .as_f64()
                        .unwrap_or(0.5)
                        .clamp(0.2, 0.8) as f32;
                    let (l, r) = if right {
                        (a.uid, self.tabs[o].uid)
                    } else {
                        (self.tabs[o].uid, a.uid)
                    };
                    self.panes = Some(crate::panes::Node::Split {
                        down: false,
                        kids: vec![crate::panes::Node::Leaf(l), crate::panes::Node::Leaf(r)],
                        fracs: vec![f, 1.0 - f],
                    });
                }
            }
            self.pane_focus = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
            self.fix_panes();
        }
        // restoring the last session is not opening a note: nothing takes the focus
        for t in &mut self.tabs {
            t.focus_pending = false;
        }
        for w in &mut self.windows {
            if let Some(t) = w.tab.as_mut() {
                t.focus_pending = false;
            }
        }
        // a sessão antiga abria o webcanvas como aba: agora entra no modo.
        if let Some(name) = webcanvas_restore {
            self.open_webcanvas(&name);
        }
        // for tests and scripts: ATELIET_OPEN=<note> [ATELIET_MODE=read]
        if let Ok(p) = std::env::var("ATELIET_OPEN") {
            self.open(&p, true);
            if std::env::var("ATELIET_MODE").as_deref() == Ok("read") {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.mode = Mode::Read;
                }
            }
        }
        self.recent = session["recent"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        // reopening the tabs saved the session half restored
        self.save_session();
        // for tests and screenshots: ATELIET_TRACKER=1 opens the tracker
        if std::env::var("ATELIET_TRACKER").as_deref() == Ok("1") {
            self.open_tracker();
        }
        // for tests and screenshots: ATELIET_FILM=1 opens the film pre-production mode
        if std::env::var("ATELIET_FILM").as_deref() == Ok("1") {
            self.open_film();
        }
        // for tests and screenshots: ATELIET_WEBCANVAS=<nome> opens the studio
        if let Ok(name) = std::env::var("ATELIET_WEBCANVAS") {
            if !name.is_empty() {
                self.open_webcanvas(&name);
                if let Ok(view) = std::env::var("ATELIET_WEBCANVAS_VIEW") {
                    if let Some(w) = self.active_webcanvas() {
                        w.set_layout(match view.to_lowercase().as_str() {
                            "tiles" | "grade" => ateliet_core::webcanvas::LayoutMode::Tiles,
                            "compare" | "comparar" => ateliet_core::webcanvas::LayoutMode::Compare,
                            _ => ateliet_core::webcanvas::LayoutMode::Canvas,
                        });
                    }
                }
            }
        }
        if std::env::var("ATELIET_FOCUS").as_deref() == Ok("1") {
            self.left_open = false;
            self.right_open = false;
        }
        if std::env::var("ATELIET_SETTINGS").as_deref() == Ok("1") {
            self.settings_open = true;
        }
        if std::env::var("ATELIET_PALETTE").as_deref() == Ok("1") {
            self.palette_ui = Some(commands::Palette::commands());
        }
        // the screenshot hooks: the explorer filtered, the tabs menu open
        if let Ok(f) = std::env::var("ATELIET_FILTER") {
            self.files_filter = f;
            self.files_filter_open = true;
        }
        if std::env::var("ATELIET_TABS").as_deref() == Ok("1") {
            self.tabs_menu_open = true;
        }
    }

    pub fn save_session(&mut self) {
        let Some(dir) = self.cfg.as_ref().map(|c| c.dir.clone()) else { return };
        // the tab being drawn in a window is among `tabs` for the frame,
        // but belongs to the windows in the session
        let tabs: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| Some(t.uid) != self.window_in_flight)
            .map(|t| t.path.clone())
            .collect();
        let mut windows: Vec<String> = self
            .windows
            .iter()
            .filter_map(|w| w.tab.as_ref().map(|t| t.path.clone()))
            .collect();
        if let Some(uid) = self.window_in_flight {
            if let Some(t) = self.tabs.iter().find(|t| t.uid == uid) {
                windows.push(t.path.clone());
            }
        }
        let path = dir.join("ateliet/native-session.json");
        let panes = self
            .panes
            .as_ref()
            .map(|n| {
                n.to_json(&|u| {
                    self.tabs
                        .iter()
                        .position(|t| t.uid == u)
                        .map(|i| serde_json::json!(i))
                })
            })
            .unwrap_or(serde_json::Value::Null);
        let active = if self.window_in_flight.is_some() {
            self.active.min(tabs.len().saturating_sub(1))
        } else {
            self.active
        };
        let json = serde_json::json!({ "tabs": tabs, "windows": windows, "active": active, "recent": self.recent, "panes": panes }).to_string();
        // one rename over a sibling temp file; a failed save is not swallowed
        if let Err(e) = ateliet_core::vault::write_atomic(&path, &json) {
            self.toast_persistent(format!("Não foi possível salvar a sessão em {}: {e}", path.display()));
        }
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast {
            text: text.into(),
            until: Instant::now() + Duration::from_secs(4),
        });
    }

    /// A toast that stays on screen: for a failure the user has to act on.
    pub fn toast_persistent(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast {
            text: text.into(),
            until: Instant::now() + Duration::from_secs(24 * 60 * 60),
        });
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn active_path(&self) -> Option<String> {
        self.active_tab().map(|t| t.path.clone())
    }

    /// The mode the status bar names: the note (the default), the Journal,
    /// the tracker or a book in the reader.
    pub fn mode_label(&self) -> &'static str {
        if self.webcanvas_mode {
            "webcanvas"
        } else if self.film_mode {
            "filme"
        } else if self.journal_mode {
            "journal"
        } else if self.tracker_mode {
            "tracker"
        } else if self.active_tab().is_some_and(|t| t.reader.is_some()) {
            "leitor"
        } else {
            "nota"
        }
    }

    // ── files and tabs ─────────────────────────────────────────────────────

    /// Open a note (or focus its tab), a book, or the work-session video.
    /// A `.storyboard` or `.clip` opens in the techne's visual studio;
    /// other non-markdown files open in the system app.
    pub fn open(&mut self, path: &str, new_tab: bool) {
        if let Some(name) = ateliet_core::webcanvas::tab_name(path) {
            let name = name.to_string();
            self.open_webcanvas(&name);
            return;
        }
        if self.webcanvas_mode {
            self.close_webcanvas();
        }
        self.close_film();
        let Some(v) = &self.vault else { return };
        self.tracker_mode = false;
        if path == crate::reader_ui::SHELF || ateliet_core::reader::format_of(path).is_some() {
            self.open_book(path, None, new_tab);
            return;
        }
        let lower = path.to_lowercase();
        if ateliet_core::work_video::is_video(std::path::Path::new(path)) {
            let abs = v.abs(path);
            self.video.play_local(abs);
            return;
        }
        let is_quadro = lower.ends_with(".excalidraw")
            || (lower.ends_with(".md") && crate::quadro_ui::is_quadro(&v.abs(path)));
        if crate::techne::is_visual_file(path) {
            let (root, abs) = (v.root.clone(), v.abs(path));
            match crate::techne::open_visual(&root, &abs) {
                Ok(()) => self.toast("aberto no techne visual"),
                Err(e) => {
                    // the techne is optional: the system app is the fallback
                    self.toast(format!("{e} — abrindo no app do sistema"));
                    let _ = open::that(abs);
                }
            }
            return;
        }
        if !lower.ends_with(".md") && !is_quadro {
            let _ = open::that(v.abs(path));
            return;
        }
        if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
            self.tabs[i].focus_pending = true;
            self.focus_tab(i);
            return;
        }
        let quadro = if is_quadro {
            match crate::quadro_ui::QuadroEditor::open(path, v.abs(path)) {
                Ok(mut q) => {
                    if let Some(c) = &self.cfg {
                        q.set_backup_dir(c.dir.join("ateliet").join("quadro"));
                    }
                    Some(Box::new(q))
                }
                Err(e) => {
                    self.toast(format!("Não foi possível abrir {path}: {e}"));
                    return;
                }
            }
        } else {
            None
        };
        let text = if is_quadro {
            String::new()
        } else {
            match std::fs::read_to_string(v.abs(path)) {
                Ok(text) => text,
                Err(e) => {
                    self.toast(format!("Não foi possível abrir {path}: {e}"));
                    return;
                }
            }
        };
        let mut tab = Tab {
            uid: next_uid(),
            sync: 0,
            path: path.to_string(),
            saved: text.clone(),
            text,
            mode: self.default_mode,
            doc: None,
            last_edit: None,
            cursor: 0,
            highlight: Default::default(),
            find: Default::default(),
            scroll_to: None,
            // the user asked for this note: the editor takes the first keystroke
            focus_pending: true,
            live: Default::default(),
            quadro: None,
            reader: None,
            back: Vec::new(),
            fwd: Vec::new(),
        };
        tab.quadro = quadro;
        if new_tab || self.tabs.is_empty() {
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
        } else {
            self.replace_active(tab);
        }
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_string());
        self.recent.truncate(30);
        self.save_session();
    }

    /// Entra no WebCanvas (modo de tela cheia, não é aba) no canvas `name`
    /// (ou cria se não existir), em `.anima/ateliet/webcanvas/<nome>.json`.
    pub fn open_webcanvas(&mut self, name: &str) {
        let Some(cfg) = &self.cfg else {
            self.toast("abra um cofre para usar o webcanvas");
            return;
        };
        let dir = cfg.dir.join("ateliet").join("webcanvas");
        if self.tracker_mode {
            self.close_tracker();
        }
        self.close_film();
        self.journal_mode = false;
        self.save_all();
        self.webcanvas_mode = true;
        self.webcanvas.open(dir, Some(name));
        if self.webcanvas.active_editor().is_none() {
            self.webcanvas_mode = false;
            return;
        }
        if let Some(ctx) = &self.ctx {
            ctx.memory_mut(|m| m.stop_text_input());
        }
        self.save_session();
    }

    /// Sai do WebCanvas salvando o canvas aberto e soltando as views nativas.
    pub fn close_webcanvas(&mut self) {
        if self.webcanvas_mode {
            self.webcanvas.shutdown();
            self.webcanvas_mode = false;
        }
    }

    /// O canvas salvo mais recente, ou "pesquisa" quando ainda não há nenhum.
    pub fn webcanvas_default_name(&self) -> String {
        let Some(cfg) = &self.cfg else {
            return "pesquisa".into();
        };
        let dir = cfg.dir.join("ateliet").join("webcanvas");
        crate::webcanvas_ui::latest_canvas(&dir)
            .or_else(|| self.webcanvas_names().first().cloned())
            .unwrap_or_else(|| "pesquisa".into())
    }

    /// O botão do WebCanvas na ribbon, ao lado do Ateliê.
    pub fn webcanvas_ribbon_button(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        if crate::kit::icon_button(
            ui,
            crate::icons::GLOBE,
            "WebCanvas: pesquisa visual multi-site",
            self.webcanvas_mode,
            p,
        )
        .clicked()
        {
            self.toggle_webcanvas();
        }
    }

    pub fn toggle_webcanvas(&mut self) {
        if self.webcanvas_mode {
            self.close_webcanvas();
        } else {
            let name = self.webcanvas_default_name();
            self.open_webcanvas(&name);
        }
    }

    /// O botão do modo Filme na ribbon, ao lado do Ateliê.
    pub fn film_ribbon_button(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        if crate::kit::icon_button(
            ui,
            crate::icons::CLAPPERBOARD,
            "Filme: pré-produção (lista de planos, locações, referências, diárias e fontes)",
            self.film_mode,
            p,
        )
        .clicked()
        {
            if self.film_mode {
                self.close_film();
            } else {
                self.open_film();
            }
        }
    }

    /// Entra no modo Filme (pré-produção), fechando os outros modos imersivos.
    pub fn open_film(&mut self) {
        if self.webcanvas_mode {
            self.close_webcanvas();
        }
        if self.tracker_mode {
            self.close_tracker();
        }
        self.journal_mode = false;
        self.save_all();
        self.film_mode = true;
        if let Some(v) = &self.vault {
            self.film.open(v);
        }
        if let Some(ctx) = &self.ctx {
            ctx.memory_mut(|m| m.stop_text_input());
        }
    }

    /// Sai do modo Filme gravando o projeto aberto. Se a gravação falhar, o
    /// modo permanece aberto e o erro fica no toast (nada é descartado).
    pub fn close_film(&mut self) -> bool {
        if self.film_mode {
            if let Some(v) = &self.vault {
                if !self.film.flush(v) {
                    self.toast("Não foi possível salvar o filme; saída cancelada.");
                    return false;
                }
            }
            self.film_mode = false;
        }
        true
    }

    pub fn film_mode_ui(&mut self, ui: &mut egui::Ui) {
        if !self.film_mode {
            return;
        }
        let Some(v) = &self.vault else {
            self.film_mode = false;
            return;
        };
        // Modais do app (paleta, ask, configurações, templater) ficam acima
        // do modo: nenhum atalho do Filme deve disparar por trás deles.
        self.film.keys_enabled = self.palette_ui.is_none()
            && self.ask.is_none()
            && !self.settings_open
            && self.templater.current.is_none();
        let palette = self.palette;
        let locale = self.locale.clone();
        let outs = self.film.ui(ui, v, palette, &locale);
        for o in outs {
            match o {
                crate::film_mode::FilmOut::Toast(t) => self.toast(t),
                crate::film_mode::FilmOut::OpenUrl(u) => {
                    let _ = open::that(u);
                }
                crate::film_mode::FilmOut::Rescan => {
                    if let Some(v) = self.vault.as_mut() {
                        v.rescan();
                    }
                }
                crate::film_mode::FilmOut::Close => {
                    self.close_film();
                }
            }
        }
    }

    pub fn webcanvas_mode_ui(&mut self, ui: &mut egui::Ui) {
        if !self.webcanvas_mode {
            return;
        }
        let p = self.palette;
        let cx = crate::webcanvas_ui::Cx { palette: p };
        let outs = self.webcanvas.show(ui, &cx);
        for o in outs {
            match o {
                crate::webcanvas_ui::Out::Toast(t) => self.toast(t),
                crate::webcanvas_ui::Out::SaveNote { name, markdown } => {
                    self.save_webcanvas_note(&name, &markdown);
                }
                crate::webcanvas_ui::Out::Close => self.close_webcanvas(),
                _ => {}
            }
        }
    }

    fn save_webcanvas_note(&mut self, name: &str, markdown: &str) {
        let Some(v) = &self.vault else { return };
        let stem = ateliet_core::webcanvas::file_stem(name).unwrap_or_else(|| "webcanvas".into());
        let path = v.available_path(&format!("Web/{stem}"), "md");
        match v.write(&path, markdown) {
            Ok(()) => {
                self.toast(format!("pesquisa salva em {path}"));
                if let Some(v) = self.vault.as_mut() {
                    v.rescan();
                }
            }
            Err(e) => self.toast(format!("não foi possível salvar a nota: {e}")),
        }
    }

    /// Os webcanvases salvos (para a paleta e o seletor do modo).
    pub fn webcanvas_names(&self) -> Vec<String> {
        let Some(cfg) = &self.cfg else { return Vec::new() };
        let dir = cfg.dir.join("ateliet").join("webcanvas");
        crate::webcanvas_ui::list_canvases(&dir)
    }

    /// O editor do canvas aberto no modo WebCanvas, se houver.
    pub fn active_webcanvas(&mut self) -> Option<&mut crate::webcanvas_ui::WebCanvasEditor> {
        self.webcanvas.active_editor_mut()
    }

    /// Open the vault in a studio of the techne. The palette, the ribbon and
    /// the status bar all come through here, and every failure is a toast.
    pub fn open_techne(&mut self, studio: crate::techne::Studio) {
        let Some(v) = &self.vault else {
            self.toast("abra um cofre para usar o techne");
            return;
        };
        let root = v.root.clone();
        match crate::techne::open(&root, studio) {
            Ok(()) => self.toast(format!("aberto no techne {}", studio.label())),
            Err(e) => self.toast(e),
        }
    }

    /// Show `tab` in place of the active one; the history moves along.
    pub(crate) fn replace_active(&mut self, mut tab: Tab) {
        self.save_tab(self.active);
        if self.tabs[self.active].dirty() {
            // Keep the unsaved draft available and open the requested document beside it.
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
            self.nav = None;
            return;
        }
        let old = &mut self.tabs[self.active];
        let (mut back, mut fwd) = (std::mem::take(&mut old.back), std::mem::take(&mut old.fwd));
        match self.nav.take() {
            // going back: the page left goes to forward
            Some(true) => fwd.push(old.path.clone()),
            Some(false) => back.push(old.path.clone()),
            None => {
                back.push(old.path.clone());
                fwd.clear();
            }
        }
        back.truncate(100);
        tab.back = back;
        tab.fwd = fwd;
        // the same tab for the panes, showing something else
        tab.uid = old.uid;
        self.tabs[self.active] = tab;
    }

    /// Back (or forward) in the active tab's history.
    pub fn go_history(&mut self, back: bool) {
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        let list = if back { &mut t.back } else { &mut t.fwd };
        let Some(path) = list.pop() else { return };
        if self.tabs.iter().any(|t| t.path == path) {
            // shown in another tab already: go there
            self.open(&path, false);
            return;
        }
        self.nav = Some(back);
        self.open(&path, false);
        self.nav = None;
    }

    /// Follow a link from the active note; a missing note is created.
    pub fn open_link(&mut self, target: &str, new_tab: bool) {
        let Some(v) = &self.vault else { return };
        let source = self.active_path().unwrap_or_default();
        let (file, sub) = match target.split_once('#') {
            Some((f, s)) => (f, Some(s.to_string())),
            None => (target, None),
        };
        let path = match v.resolve(file, &source) {
            Some(p) if v.abs(&p).exists() => p,
            _ => {
                let name = if file.to_lowercase().ends_with(".md") {
                    file.to_string()
                } else {
                    format!("{file}.md")
                };
                if let Err(e) = v.write(&name, "") {
                    self.toast(format!("Não foi possível criar {name}: {e}"));
                    return;
                }
                v.index.write().unwrap().update(std::slice::from_ref(&name));
                self.vault.as_mut().unwrap().rescan();
                name
            }
        };
        self.open(&path, new_tab);
        if let Some(sub) = sub {
            if let Some(t) = self.tabs.get_mut(self.active) {
                let doc = t.doc();
                let want = sub.to_lowercase();
                if let Some((_, _, line)) = doc
                    .headings
                    .iter()
                    .find(|(_, h, _)| h.to_lowercase() == want)
                {
                    t.scroll_to = Some(*line);
                }
            }
        }
    }

    pub fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.save_tab(i);
        if self.tabs[i].dirty() {
            return;
        }
        self.remove_tab(i);
    }

    /// The tab menu's "fechar as outras": `keep` stays, unless a dirty tab
    /// refuses to close (closing never throws a draft away).
    pub fn close_other_tabs(&mut self, keep: usize) {
        let Some(uid) = self.tabs.get(keep).map(|t| t.uid) else { return };
        for j in (0..self.tabs.len()).rev() {
            if self.tabs.get(j).is_some_and(|t| t.uid != uid) {
                self.close_tab(j);
            }
        }
        if let Some(i) = self.uid_index(uid) {
            self.active = i;
        }
    }

    /// The tab menu's "fechar à direita": the tabs after `keep` go.
    pub fn close_tabs_right_of(&mut self, keep: usize) {
        if keep >= self.tabs.len() {
            return;
        }
        let active = self.tabs.get(self.active).map(|t| t.uid);
        for j in (keep + 1..self.tabs.len()).rev() {
            self.close_tab(j);
        }
        if let Some(uid) = active.and_then(|u| self.uid_index(u)) {
            self.active = uid;
        } else if let Some(uid) = self.tabs.get(keep).map(|t| t.uid) {
            if let Some(i) = self.uid_index(uid) {
                self.active = i;
            }
        }
    }

    fn remove_tab(&mut self, i: usize) {
        let closing_active = i == self.active;
        let uid = self.tabs[i].uid;
        // a pane in use closing: the one before it (or after) takes the focus
        let next = self
            .panes
            .as_ref()
            .filter(|n| closing_active && n.contains(uid))
            .and_then(|n| {
                let l = n.leaves();
                let k = l.iter().position(|u| *u == uid)?;
                l.get(k.wrapping_sub(1)).or(l.get(k + 1)).copied()
            });
        self.tabs.remove(i);
        if let Some(n) = self.panes.take() {
            self.panes = n.remove(uid);
        }
        if let Some(j) = next.and_then(|u| self.uid_index(u)) {
            self.active = j;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        } else if i < self.active {
            self.active -= 1;
        }
        if next.is_some() {
            self.pane_focus = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        }
        self.fix_panes();
        self.save_session();
    }

    /// Make tab `i` the one in use. When it is shown in another pane, the
    /// panes stay as they are and only the focus moves; else the pane in use
    /// shows it.
    pub fn focus_tab(&mut self, i: usize) {
        if i >= self.tabs.len() || i == self.active {
            return;
        }
        self.active = i;
        self.fix_panes();
    }

    /// The next (or previous) tab, wrapping at the ends: one chord to change
    /// notes without the quick switcher.
    pub fn cycle_tab(&mut self, forward: bool) {
        let n = self.tabs.len();
        if n < 2 {
            return;
        }
        let i = if forward { (self.active + 1) % n } else { (self.active + n - 1) % n };
        self.focus_tab(i);
    }

    pub fn uid_index(&self, uid: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.uid == uid)
    }

    // ── windows of their own ───────────────────────────────────────────────

    /// Move tab `i` out of the main window into a window of its own. The
    /// note (or board, book, view) keeps being saved and remembers where it
    /// was when the app reopens.
    pub fn detach_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        let uid = self.tabs[i].uid;
        if self.windows.iter().any(|w| w.key == uid) {
            return;
        }
        // the pane of that tab goes with it
        if let Some(n) = self.panes.take() {
            self.panes = n.remove(uid);
        }
        let tab = self.tabs.remove(i);
        if self.active == i {
            self.active = i.min(self.tabs.len().saturating_sub(1));
        } else if i < self.active {
            self.active -= 1;
        }
        self.pane_focus = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        self.fix_panes();
        self.windows.push(crate::windows::NoteWindow::new(tab));
        self.save_session();
    }

    /// The active tab in a window of its own.
    /// Open `path` (or another tab of the same note) in a window of its own.
    pub fn open_in_window(&mut self, path: &str) {
        // a note already open in the main window opens as its twin
        if let Some(i) = self.tabs.iter().position(|t| t.path == path && t.is_note()) {
            if let Some(j) = self.clone_tab(i) {
                self.detach_tab(j);
            }
            return;
        }
        let before = self.tabs.len();
        self.open(path, true);
        if self.tabs.len() > before || self.tabs.get(self.active).is_some_and(|t| t.path == path) {
            self.detach_tab(self.active);
        }
    }

    /// The window's tab, saved as if it were the active one. The tab is put
    /// back among `tabs` for `save_tab`, which knows every kind of tab.
    pub fn save_window_tab(&mut self, key: u64) {
        if let Err((file, why)) = self.try_save_window_tab(key) {
            self.toast(format!("Não foi possível salvar {file}: {why}"));
        }
    }

    /// Save the tab of window `key`; on failure the pair is (file, reason).
    fn try_save_window_tab(&mut self, key: u64) -> Result<(), (String, String)> {
        let Some(w) = self.windows.iter_mut().find(|w| w.key == key) else {
            return Ok(());
        };
        let Some(tab) = w.tab.take() else { return Ok(()) };
        let prev = self.active;
        self.tabs.push(tab);
        let i = self.tabs.len() - 1;
        self.active = i;
        let res = self.try_save_tab(i);
        let tab = self.tabs.remove(i);
        if let Some(w) = self.windows.iter_mut().find(|w| w.key == key) {
            w.tab = Some(tab);
        }
        self.active = prev.min(self.tabs.len().saturating_sub(1));
        res
    }

    /// The panes kept in line with the tabs: closed tabs leave their pane, the
    /// active tab is in one (in the pane in use, when it was elsewhere), and a
    /// single pane left is no division at all.
    pub fn fix_panes(&mut self) {
        let Some(mut n) = self.panes.take() else {
            self.pane_focus = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
            return;
        };
        for u in n.leaves() {
            if self.uid_index(u).is_none() {
                match n.remove(u) {
                    Some(m) => n = m,
                    None => return,
                }
            }
        }
        let Some(active) = self.tabs.get(self.active).map(|t| t.uid) else {
            return;
        };
        if !n.contains(active) {
            let target = Some(self.pane_focus)
                .filter(|u| n.contains(*u))
                .unwrap_or_else(|| n.leaves()[0]);
            n.replace(target, active);
        }
        self.pane_focus = active;
        self.panes = match n {
            crate::panes::Node::Leaf(_) => None,
            n => Some(n),
        };
    }

    /// Whether the centre is divided in panes now.
    pub fn split_shown(&self) -> bool {
        self.panes.is_some()
    }

    /// A second tab for the note of tab `i` (to show it in two panes), right
    /// after it. Only plain notes; the two keep the same text.
    pub fn clone_tab(&mut self, i: usize) -> Option<usize> {
        let t = self.tabs.get(i).filter(|t| t.is_note())?;
        let tab = Tab {
            uid: next_uid(),
            sync: t.text_hash(),
            path: t.path.clone(),
            text: t.text.clone(),
            saved: t.saved.clone(),
            mode: t.mode,
            doc: None,
            last_edit: None,
            cursor: t.cursor,
            highlight: Default::default(),
            find: Default::default(),
            scroll_to: None,
            // a split or a twin does not grab the keyboard
            focus_pending: false,
            live: Default::default(),
            quadro: None,
            reader: None,
            back: Vec::new(),
            fwd: Vec::new(),
        };
        self.tabs[i].sync = tab.sync;
        self.tabs.insert(i + 1, tab);
        if self.active > i {
            self.active += 1;
        }
        Some(i + 1)
    }

    /// Tabs of the same note keep the same text: what changed in one (typing,
    /// a template, a save) goes to the others.
    pub fn sync_clones(&mut self) {
        // (is in a window, index): the same note can live in the main window
        // and in windows of its own.
        fn get(app: &App, s: (bool, usize)) -> Option<&Tab> {
            if s.0 {
                app.windows.get(s.1).and_then(|w| w.tab.as_ref())
            } else {
                app.tabs.get(s.1)
            }
        }
        fn get_mut(app: &mut App, s: (bool, usize)) -> Option<&mut Tab> {
            if s.0 {
                app.windows.get_mut(s.1).and_then(|w| w.tab.as_mut())
            } else {
                app.tabs.get_mut(s.1)
            }
        }
        let slots: Vec<(bool, usize)> = (0..self.tabs.len())
            .filter(|&i| self.tabs[i].is_note())
            .map(|i| (false, i))
            .chain(
                (0..self.windows.len())
                    .filter(|&i| self.windows[i].tab.as_ref().is_some_and(Tab::is_note))
                    .map(|i| (true, i)),
            )
            .collect();
        let mut seen: Vec<String> = Vec::new();
        for &slot in &slots {
            let Some(first) = get(self, slot) else {
                continue;
            };
            let path = first.path.clone();
            if seen.contains(&path) {
                continue;
            }
            seen.push(path.clone());
            let group: Vec<(bool, usize)> = slots
                .iter()
                .copied()
                .filter(|&s| get(self, s).is_some_and(|t| t.path == path))
                .collect();
            if group.len() < 2 {
                continue;
            }
            let hashes: Vec<u64> = group
                .iter()
                .map(|&s| get(self, s).map(Tab::text_hash).unwrap_or(0))
                .collect();
            let changed = |app: &App, k: usize| -> bool {
                get(app, group[k]).is_none_or(|t| t.sync != hashes[k])
            };
            // the tab in use in the main window wins when several changed
            let src = group
                .iter()
                .enumerate()
                .find(|(k, s)| !s.0 && s.1 == self.active && changed(self, *k))
                .map(|(k, _)| k)
                .or_else(|| (0..group.len()).find(|&k| changed(self, k)));
            let Some(k) = src else { continue };
            let Some(src_tab) = get(self, group[k]) else {
                continue;
            };
            let text = src_tab.text.clone();
            let saved = src_tab.saved.clone();
            let last_edit = src_tab.last_edit;
            let h = hashes[k];
            for (m, &s) in group.iter().enumerate() {
                let Some(t) = get_mut(self, s) else { continue };
                if m != k {
                    t.text = text.clone();
                    t.saved = saved.clone();
                    t.last_edit = last_edit;
                    t.cursor = t.cursor.min(t.text.chars().count());
                }
                t.sync = h;
            }
        }
    }

    /// Divide the pane in use: a new pane on `side` of it, with the same note
    /// (`same`) or another one (the next tab not shown, else the last note
    /// seen). The new pane is the one in use.
    pub fn split_pane(&mut self, side: crate::panes::Side, same: bool) {
        let Some(target) = self.tabs.get(self.active).map(|t| t.uid) else {
            self.toast("Abra uma nota para dividir a tela.");
            return;
        };
        let shown = |app: &App, i: usize| {
            app.tabs[i].uid == target
                || app
                    .panes
                    .as_ref()
                    .is_some_and(|n| n.contains(app.tabs[i].uid))
        };
        let mut new = None;
        if same {
            new = self.clone_tab(self.active);
            if new.is_none() {
                self.toast("Só notas podem ser abertas duas vezes; abrindo outra ao lado.");
            }
        }
        if new.is_none() {
            // the nearest tab not shown yet, after the active one first
            let a = self.active;
            new = (a + 1..self.tabs.len())
                .chain((0..a).rev())
                .find(|&i| !shown(self, i));
        }
        if new.is_none() {
            let here = self.active_path();
            let other = self.vault.as_ref().and_then(|v| {
                self.recent
                    .iter()
                    .find(|p| {
                        Some(*p) != here.as_ref()
                            && !self.tabs.iter().any(|t| &t.path == *p)
                            && v.abs(p).is_file()
                    })
                    .cloned()
            });
            if let Some(o) = other {
                let n = self.tabs.len();
                let keep = self.panes.take();
                self.open(&o, true);
                // the note lands in the new pane, not as a user-opened note
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.focus_pending = false;
                }
                self.panes = keep;
                new = (self.tabs.len() > n).then_some(self.active);
            }
        }
        // nothing else open: the same note, when it is one
        if new.is_none() {
            new = self.uid_index(target).and_then(|i| self.clone_tab(i));
        }
        let Some(i) = new else {
            self.toast("Abra outra nota para dividir a tela.");
            return;
        };
        let uid = self.tabs[i].uid;
        let mut n = self
            .panes
            .take()
            .unwrap_or(crate::panes::Node::Leaf(target));
        n.insert(target, uid, side);
        self.panes = Some(n);
        self.active = i;
        self.pane_focus = uid;
        self.save_session();
    }

    /// Put the tab of `uid` (a pane, or a tab dragged from the bar) on `side`
    /// of the pane of `target`; in the middle, the two trade places.
    pub fn dock(&mut self, uid: u64, target: u64, side: crate::panes::Side) {
        use crate::panes::{Node, Side};
        if uid == target {
            return;
        }
        let Some(active) = self.tabs.get(self.active).map(|t| t.uid) else {
            return;
        };
        let mut n = self.panes.take().unwrap_or(Node::Leaf(active));
        if !n.contains(target) {
            self.panes = Some(n).filter(|n| !matches!(n, Node::Leaf(_)));
            return;
        }
        if side == Side::Center {
            if n.contains(uid) {
                n.swap(uid, target);
            } else {
                n.replace(target, uid);
            }
        } else {
            if n.contains(uid) {
                n = n.remove(uid).unwrap_or(Node::Leaf(target));
            }
            n.insert(target, uid, side);
        }
        self.panes = n.normalized();
        if let Some(i) = self.uid_index(uid) {
            self.active = i;
        }
        self.pane_focus = uid;
        self.fix_panes();
        self.save_session();
    }

    /// Close the pane of `uid`; its tab stays in the bar unless it was a
    /// second tab of a note shown elsewhere.
    pub fn close_pane(&mut self, uid: u64) {
        let Some(i) = self.uid_index(uid) else { return };
        let twin = self
            .tabs
            .iter()
            .any(|t| t.uid != uid && t.path == self.tabs[i].path && t.is_note());
        if twin {
            self.close_tab(i);
            return;
        }
        let Some(n) = self.panes.take() else { return };
        let l = n.leaves();
        let k = l.iter().position(|u| *u == uid);
        self.panes = n.remove(uid);
        if self.active == i {
            let next = k
                .and_then(|k| l.get(k.wrapping_sub(1)).or(l.get(k + 1)))
                .and_then(|u| self.uid_index(*u));
            if let Some(j) = next {
                self.active = j;
                self.pane_focus = self.tabs[j].uid;
            }
        }
        self.fix_panes();
        self.save_session();
    }

    /// Show tab `i` in a pane beside the one in use, which stays in use.
    pub fn show_beside(&mut self, i: usize) {
        let Some(uid) = self.tabs.get(i).map(|t| t.uid) else {
            return;
        };
        let Some(active) = self.tabs.get(self.active).map(|t| t.uid) else {
            return;
        };
        if self.panes.as_ref().is_some_and(|n| n.contains(uid)) || uid == active {
            return;
        }
        let mut n = self
            .panes
            .take()
            .unwrap_or(crate::panes::Node::Leaf(active));
        n.insert(active, uid, crate::panes::Side::Right);
        self.panes = Some(n);
        self.save_session();
    }

    /// Open a file in a pane beside the one in use (Anima's "Open to the
    /// right"); the new pane is the one in use. The note in use opens a
    /// second time.
    pub fn open_beside(&mut self, path: &str) {
        let Some(before) = self.tabs.get(self.active).map(|t| (t.uid, t.path.clone())) else {
            self.open(path, true);
            return;
        };
        if before.1 == path {
            self.split_pane(crate::panes::Side::Right, true);
            return;
        }
        // shown in another pane already: just go there
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| t.path == path && self.panes.as_ref().is_some_and(|n| n.contains(t.uid)))
        {
            self.focus_tab(i);
            return;
        }
        let keep = self.panes.take();
        self.open(path, true);
        self.panes = keep;
        // (it may have been open already, in no pane)
        let Some(new) = self
            .tabs
            .get(self.active)
            .map(|t| t.uid)
            .filter(|u| *u != before.0)
        else {
            return;
        };
        let mut n = self
            .panes
            .take()
            .unwrap_or(crate::panes::Node::Leaf(before.0));
        if !n.contains(new) {
            n.insert(before.0, new, crate::panes::Side::Right);
        }
        self.panes = Some(n);
        self.pane_focus = new;
        self.fix_panes();
        self.save_session();
    }

    /// Join every pane back into one (the one in use).
    pub fn join_panes(&mut self) {
        self.panes = None;
        self.save_session();
    }

    /// The panes side by side become stacked, and the other way round.
    pub fn flip_panes(&mut self) {
        if let Some(n) = self.panes.as_mut() {
            n.flip();
            self.save_session();
        }
    }

    /// Every pane in each row or column the same size.
    pub fn even_panes(&mut self) {
        if let Some(n) = self.panes.as_mut() {
            n.even_all();
            self.save_session();
        }
    }

    pub fn save_tab(&mut self, i: usize) {
        if let Err((file, why)) = self.try_save_tab(i) {
            self.toast(format!("Não foi possível salvar {file}: {why}"));
        }
    }

    /// Save tab `i` without the toast: on failure the tab stays dirty and the
    /// pair is (file, reason), so delete/rename can say why they stopped.
    fn try_save_tab(&mut self, i: usize) -> Result<(), (String, String)> {
        // A shortcut or a close can save between the edit and the next frame's sync.
        let has_twins = self.tabs.get(i).is_some_and(|t| {
            t.is_note()
                && self
                    .tabs
                    .iter()
                    .any(|other| other.uid != t.uid && other.is_note() && other.path == t.path)
        });
        if has_twins {
            self.sync_clones();
        }
        if self.tabs.get(i).is_none() {
            return Ok(());
        }
        if self.vault.is_none() {
            return Err((self.tabs[i].path.clone(), "o cofre não está aberto".to_string()));
        }
        let v = self.vault.as_ref().unwrap();
        let Some(t) = self.tabs.get_mut(i) else {
            return Ok(());
        };
        if let Some(q) = t.quadro.as_mut() {
            q.save();
            let err = q.error.take();
            let path = t.path.clone();
            v.index.write().unwrap().update(&[path.clone()]);
            if let Some(e) = err {
                return Err((path, e));
            }
            return Ok(());
        }
        if !t.dirty() {
            return Ok(());
        }
        match v.write(&t.path, &t.text) {
            Ok(()) => {
                t.saved = t.text.clone();
                t.last_edit = None;
                if has_twins {
                    self.sync_clones();
                }
                Ok(())
            }
            Err(e) => Err((t.path.clone(), e.to_string())),
        }
    }

    pub fn save_all(&mut self) {
        for i in 0..self.tabs.len() {
            self.save_tab(i);
        }
        let keys: Vec<u64> = self.windows.iter().map(|w| w.key).collect();
        for key in keys {
            self.save_window_tab(key);
        }
        self.journal.save_all();
        if self.film_mode {
            if let Some(v) = &self.vault {
                self.film.flush(v);
            }
        }
        if self.webcanvas_mode {
            self.webcanvas.save_now();
        }
    }

    /// Keep the palette's paper in step with the wallpaper settings.
    pub fn sync_surface(&mut self) {
        let w = &self.wallpaper.settings;
        self.palette.wallpaper = self.wallpaper.on();
        self.palette.paper = w.paper;
        self.palette.islands = self.palette.wallpaper && w.layout == "islands";
        self.palette.column = self.palette.wallpaper && w.layout == "column";
        self.palette.paper_tint = self.palette.bg;
        // Over a picture the quietest text needs a step more ink to stay legible.
        self.palette.faint = if self.palette.wallpaper {
            crate::theme::mix(self.palette.bg, self.palette.text, 0.40)
        } else {
            crate::theme::mix(self.palette.bg, self.palette.text, 0.38)
        };
    }

    /// A flat paper rectangle, with a shadow when it floats as a card.
    fn paper_rect(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        fill: egui::Color32,
        alpha: f32,
        radius: f32,
        shadow: bool,
    ) {
        let p = self.palette;
        if shadow && radius > 0.0 {
            let shadow = egui::Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: egui::Color32::from_black_alpha(if p.dark { 100 } else { 28 }),
            };
            painter.add(shadow.as_shape(rect, radius));
        }
        let color = if alpha >= 0.999 {
            fill
        } else {
            crate::theme::veil(fill, alpha)
        };
        painter.rect_filled(rect, radius, color);
        if radius > 0.0 {
            painter.rect_stroke(
                rect,
                radius,
                egui::Stroke::new(1.0_f32, p.border),
                egui::StrokeKind::Inside,
            );
        }
    }

    /// A main surface: solid paper when there is no wallpaper, a flat paper
    /// wash over it when there is one. The frame around it must not paint its
    /// own fill. `delta` makes the chrome a little more opaque than the page.
    pub fn surface_at(&mut self, ui: &egui::Ui, fill: egui::Color32, delta: f32) {
        let p = self.palette;
        if !p.wallpaper {
            ui.painter().rect_filled(ui.clip_rect(), 0.0, fill);
            return;
        }
        let (rect, radius) = if p.islands {
            (ui.clip_rect().shrink2(egui::vec2(6.0, 6.0)), 14.0)
        } else {
            (ui.clip_rect().shrink2(egui::vec2(4.0, 4.0)), 12.0)
        };
        self.paper_rect(
            ui.painter(),
            rect,
            p.paper_tint,
            (p.paper + delta).clamp(0.0, 1.0),
            radius,
            p.islands,
        );
    }

    /// A floating card: a solid paper card without a wallpaper, a flat paper
    /// card with a shadow over one.
    pub fn surface_card(
        &mut self,
        ui: &egui::Ui,
        rect: egui::Rect,
        fill: egui::Color32,
        delta: f32,
        radius: f32,
    ) {
        let p = self.palette;
        if p.wallpaper {
            self.paper_rect(
                ui.painter(),
                rect,
                p.paper_tint,
                (p.paper + delta).clamp(0.0, 1.0),
                radius,
                true,
            );
        } else {
            ui.painter().rect_filled(rect, radius, fill);
        }
    }

    pub fn new_note(&mut self, folder: &str) {
        let Some(v) = &self.vault else { return };
        let base = if folder.is_empty() {
            "Sem título".to_string()
        } else {
            format!("{folder}/Sem título")
        };
        let path = v.available_path(&base, "md");
        if let Err(e) = v.write(&path, "") {
            self.toast(format!("Não foi possível criar a nota: {e}"));
            return;
        }
        self.vault.as_mut().unwrap().rescan();
        self.open(&path, true);
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.mode = Mode::Edit;
        }
        // the folder's template fills the new note
        if let (Some(template), Some(ctx)) = (
            templater::Templater::folder_template(&self.templater_settings, &path),
            self.ctx.clone(),
        ) {
            if let Some(v) = &self.vault {
                if v.abs(&template).exists() {
                    v.index.write().unwrap().update(std::slice::from_ref(&path));
                    self.templater.run(
                        &ctx,
                        v,
                        self.dv_settings.clone(),
                        &template,
                        &path.clone(),
                        String::new(),
                        String::new(),
                        templater::Mode::NewNote { path: path.clone() },
                    );
                }
            }
        }
        self.ask = Some(Ask {
            title: "Nome da nova nota".into(),
            value: "Sem título".into(),
            kind: AskKind::Rename(path),
        });
    }

    /// A new quadro (a Kanban note the plugin also reads) or an Excalidraw
    /// drawing (`.excalidraw.md`) in `folder`, opened and named.
    pub fn new_quadro(&mut self, folder: &str, drawing: bool) {
        let Some(v) = &self.vault else { return };
        let name = if drawing { "Desenho" } else { "Quadro" };
        let base = if folder.is_empty() {
            name.to_string()
        } else {
            format!("{folder}/{name}")
        };
        let (path, text) = if drawing {
            (
                v.available_path(&base, "excalidraw.md"),
                ateliet_core::quadro::excalidraw::new_md(),
            )
        } else {
            (
                v.available_path(&base, "md"),
                crate::quadro_ui::new_board_text(),
            )
        };
        if let Err(e) = v.write(&path, &text) {
            self.toast(format!("Não foi possível criar {path}: {e}"));
            return;
        }
        v.index.write().unwrap().update(std::slice::from_ref(&path));
        self.vault.as_mut().unwrap().rescan();
        self.open(&path, true);
        let stem = path
            .rsplit('/')
            .next()
            .unwrap_or(&path)
            .trim_end_matches(".md")
            .to_string();
        self.ask = Some(Ask {
            title: if drawing {
                "Nome do desenho".into()
            } else {
                "Nome do quadro".into()
            },
            value: stem,
            kind: AskKind::Rename(path),
        });
    }

    /// Rename/move a file or folder; the open tabs and the links to it in
    /// other notes follow.
    fn follow_move(t: &mut Tab, from: &str, to: &str, prefix: &str, v: &Vault) {
        if t.path == from {
            t.path = to.to_string();
        } else if let Some(rest) = t.path.strip_prefix(prefix) {
            t.path = format!("{to}/{rest}");
        }
        if let Some(q) = t.quadro.as_mut() {
            q.moved(&t.path, v.abs(&t.path));
        }
    }

    pub fn rename(&mut self, from: &str, new_name: &str) {
        // Save everything first, as save_all does, but keep the cause: a draft
        // that cannot be saved stops the rename with a reason, never in silence.
        let mut failed: Option<(String, String)> = None;
        for i in 0..self.tabs.len() {
            if let Err(e) = self.try_save_tab(i) {
                if failed.is_none() {
                    failed = Some(e);
                }
            }
        }
        let keys: Vec<u64> = self.windows.iter().map(|w| w.key).collect();
        for key in keys {
            if let Err(e) = self.try_save_window_tab(key) {
                if failed.is_none() {
                    failed = Some(e);
                }
            }
        }
        self.journal.save_all();
        if failed.is_none() {
            let mut still_dirty: Option<String> = self.tabs.iter().find(|t| t.dirty()).map(|t| t.path.clone());
            if still_dirty.is_none() {
                still_dirty = self.windows.iter().filter_map(|w| w.tab.as_ref()).find(|t| t.dirty()).map(|t| t.path.clone());
            }
            if let Some(file) = still_dirty {
                failed = Some((file, "a gravação não foi concluída".to_string()));
            }
        }
        if let Some((file, why)) = failed {
            self.toast(format!("nada foi renomeado: não consegui salvar {file}: {why}"));
            return;
        }
        let Some(v) = &self.vault else { return };
        let dir = vault::parent(from);
        // Windows accepts `\` as a separator too; the vault always stores `/`.
        let new_name = if cfg!(windows) {
            new_name.replace('\\', "/")
        } else {
            new_name.to_string()
        };
        let ext =
            if from.to_lowercase().ends_with(".md") && !new_name.to_lowercase().ends_with(".md") {
                ".md"
            } else {
                ""
            };
        let to = if new_name.contains('/') || dir.is_empty() {
            format!("{new_name}{ext}")
        } else {
            format!("{dir}/{new_name}{ext}")
        };
        if to == from {
            return;
        }
        if let Some(problem) = vault::name_problem(&to) {
            self.toast(problem);
            return;
        }
        if v.abs(&to).exists() {
            self.toast(format!("{to} already exists"));
            return;
        }
        if let Some(d) = v.abs(&to).parent() {
            let _ = std::fs::create_dir_all(d);
        }
        // what moves: the file, or every file in the folder
        let prefix = format!("{from}/");
        let moves: Vec<(String, String)> = if v.abs(from).is_dir() {
            v.files
                .iter()
                .filter(|e| !e.folder && e.path.starts_with(&prefix))
                .map(|e| (e.path.clone(), format!("{to}/{}", &e.path[prefix.len()..])))
                .collect()
        } else {
            vec![(from.to_string(), to.clone())]
        };
        if let Err(e) = std::fs::rename(v.abs(from), v.abs(&to)) {
            self.toast(format!("Não foi possível renomear: {e}"));
            return;
        }
        // links to it, resolved with the index as it was before the move
        let mut relinked = 0;
        let update_links = self
            .cfg
            .as_ref()
            .map(|c| {
                c.read("app.json")["alwaysUpdateLinks"]
                    .as_bool()
                    .unwrap_or(true)
            })
            .unwrap_or(true);
        if let Some(ix) = v.index.read().ok().filter(|_| update_links) {
            let mut sources: Vec<String> =
                moves.iter().flat_map(|(old, _)| ix.inlinks(old)).collect();
            sources.sort();
            sources.dedup();
            for src in sources {
                // a note that moved too is read where it is now
                let now = moves
                    .iter()
                    .find(|(o, _)| *o == src)
                    .map(|(_, n)| n.clone())
                    .unwrap_or_else(|| src.clone());
                let Ok(text) = std::fs::read_to_string(v.abs(&now)) else {
                    continue;
                };
                let moved = |t: &str| -> Option<String> {
                    let r = ix.resolve(t, &src)?;
                    moves.iter().find(|(o, _)| *o == r).map(|(_, n)| n.clone())
                };
                if let Some(new_text) = ateliet_core::relink::rewrite(&text, &moved) {
                    if v.write(&now, &new_text).is_ok() {
                        relinked += 1;
                        for t in self
                            .tabs
                            .iter_mut()
                            .chain(self.windows.iter_mut().filter_map(|w| w.tab.as_mut()))
                        {
                            if t.path == now || t.path == src {
                                t.text = new_text.clone();
                                t.saved = new_text.clone();
                            }
                        }
                    }
                }
            }
        }
        for t in &mut self.tabs {
            Self::follow_move(t, from, &to, &prefix, v);
        }
        for w in &mut self.windows {
            if let Some(t) = w.tab.as_mut() {
                Self::follow_move(t, from, &to, &prefix, v);
            }
        }
        let mut touched: Vec<String> = moves
            .iter()
            .flat_map(|(a, b)| [a.clone(), b.clone()])
            .collect();
        touched.push(from.to_string());
        touched.push(to.clone());
        v.index.write().unwrap().update(&touched);
        self.vault.as_mut().unwrap().rescan();
        self.save_session();
        if relinked > 0 {
            self.toast(format!(
                "Links atualizados em {relinked} {}.",
                if relinked == 1 { "nota" } else { "notas" }
            ));
        }
    }

    pub fn delete(&mut self, path: &str) {
        let prefix = format!("{path}/");
        let open: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.path == path || t.path.starts_with(&prefix))
            .map(|(i, _)| i)
            .rev()
            .collect();
        let win_open: Vec<u64> = self
            .windows
            .iter()
            .filter(|w| {
                w.tab
                    .as_ref()
                    .is_some_and(|t| t.path == path || t.path.starts_with(&prefix))
            })
            .map(|w| w.key)
            .collect();
        // The copy in the trash should include even the last keystroke.
        for &i in &open {
            let file = self.tabs.get(i).map(|t| t.path.clone()).unwrap_or_else(|| path.to_string());
            if let Err((f, why)) = self.try_save_tab(i) {
                self.toast(format!("nada foi excluído: não consegui salvar {f}: {why}"));
                return;
            }
            if self.tabs.get(i).is_some_and(Tab::dirty) {
                self.toast(format!("nada foi excluído: não consegui salvar {file}"));
                return;
            }
        }
        for &key in &win_open {
            let file = self
                .windows
                .iter()
                .find(|w| w.key == key)
                .and_then(|w| w.tab.as_ref())
                .map(|t| t.path.clone())
                .unwrap_or_else(|| path.to_string());
            if let Err((f, why)) = self.try_save_window_tab(key) {
                self.toast(format!("nada foi excluído: não consegui salvar {f}: {why}"));
                return;
            }
            if self
                .windows
                .iter()
                .find(|w| w.key == key)
                .and_then(|w| w.tab.as_ref())
                .is_some_and(Tab::dirty)
            {
                self.toast(format!("nada foi excluído: não consegui salvar {file}"));
                return;
            }
        }
        let Some(v) = &self.vault else { return };
        let abs = v.abs(path);
        let root = v.root.clone();
        let index = v.index.clone();
        let local = self
            .cfg
            .as_ref()
            .map(|c| c.read("app.json")["trashOption"].as_str() == Some("local"))
            .unwrap_or(false);
        let res = if local {
            let trash = root.join(".trash");
            let name = abs.file_name().unwrap_or_default();
            let mut dest = trash.join(name);
            let mut n = 1;
            while dest.symlink_metadata().is_ok() {
                let stem = abs.file_stem().unwrap_or(name).to_string_lossy();
                let ext = abs
                    .extension()
                    .map(|e| format!(".{}", e.to_string_lossy()))
                    .unwrap_or_default();
                dest = trash.join(format!("{stem} {n}{ext}"));
                n += 1;
            }
            std::fs::create_dir_all(trash).and_then(|_| std::fs::rename(&abs, dest))
        } else {
            trash::delete(&abs).map_err(std::io::Error::other)
        };
        if let Err(e) = res {
            self.toast(format!("Não foi possível excluir: {e}"));
            return;
        }
        for i in open {
            self.remove_tab(i);
        }
        for key in win_open {
            self.windows.retain(|w| w.key != key);
        }
        self.save_session();
        index.write().unwrap().update(&[path.to_string()]);
        self.vault.as_mut().unwrap().rescan();
    }

    pub fn open_daily(&mut self, date: chrono::NaiveDate) {
        let Some(v) = &self.vault else { return };
        match daily::ensure(v, &self.daily, date, &self.locale) {
            Ok(p) => {
                v.index.write().unwrap().update(std::slice::from_ref(&p));
                self.vault.as_mut().unwrap().rescan();
                self.open(&p, false);
            }
            Err(e) => self.toast(format!("Não foi possível criar a nota diária: {e}")),
        }
    }

    // ── actions from rendered notes ────────────────────────────────────────

    pub fn apply(&mut self, a: Action) {
        match a {
            Action::Open(t, new_tab) => self.open_link(&t, new_tab),
            Action::Url(u) => {
                let _ = open::that(u);
            }
            Action::Tag(t) => {
                self.left_open = true;
                self.left_tab = LeftTab::Search;
                self.search.query = format!("tag:#{t}");
                self.search.run_now = true;
            }
            Action::ToggleTask(line, c) => {
                if let Some(p) = self.active_path() {
                    self.toggle_task(&p, line, c);
                }
            }
            Action::ToggleTaskIn(path, line, c) => self.toggle_task(&path, line, c),
            Action::Play(src) => {
                let source = self.active_path().unwrap_or_default();
                if let Some(v) = &self.vault {
                    let target = src
                        .trim_start_matches('!')
                        .trim_start_matches("[[")
                        .trim_end_matches("]]");
                    if let Some(p) = v.resolve(target, &source) {
                        let _ = open::that(v.abs(&p));
                    }
                }
            }
            Action::External(target) => {
                let source = self.active_path().unwrap_or_default();
                if let Some(v) = &self.vault {
                    match v.resolve(&target, &source) {
                        // books open in the reader, the rest in the system's app
                        Some(p) if ateliet_core::reader::format_of(&p).is_some() => {
                            self.open_book(&p, None, true)
                        }
                        Some(p) => {
                            let _ = open::that(v.abs(&p));
                        }
                        None => self.toast(format!("“{target}” não foi encontrado.")),
                    }
                }
            }
        }
    }

    pub(crate) fn toggle_task(&mut self, path: &str, line: usize, status: char) {
        let re = regex::Regex::new(r"^(\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+\[)(.)(\])").unwrap();
        let flip = |text: &str| -> String {
            let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
            if let Some(l) = lines.get_mut(line) {
                *l = re
                    .replace(l, |c: &regex::Captures| {
                        format!(
                            "{}{}{}",
                            &c[1],
                            if status == ' ' { 'x' } else { ' ' },
                            &c[3]
                        )
                    })
                    .into_owned();
            }
            lines.join("\n")
        };
        if let Some(t) = self.tabs.iter_mut().find(|t| t.path == path) {
            t.text = flip(&t.text);
            t.last_edit = Some(Instant::now() - Duration::from_secs(5));
        } else if let Some(v) = &self.vault {
            if let Ok(text) = std::fs::read_to_string(v.abs(path)) {
                let _ = v.write(path, &flip(&text));
                v.index.write().unwrap().update(&[path.to_string()]);
            }
        }
        let idx: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.path == path)
            .map(|(i, _)| i)
            .collect();
        for i in idx {
            self.save_tab(i);
        }
        if let Some(v) = &self.vault {
            v.index.write().unwrap().update(&[path.to_string()]);
        }
    }

    // ── Templater ──────────────────────────────────────────────────────────

    pub fn run_template(&mut self, ctx: &egui::Context, template: &str, new_note: bool) {
        let Some(v) = &self.vault else { return };
        if !new_note {
            if let Some(t) = self.tabs.get(self.active) {
                let (path, text, at) = (t.path.clone(), t.text.clone(), t.cursor);
                self.templater.run(
                    ctx,
                    v,
                    self.dv_settings.clone(),
                    template,
                    &path.clone(),
                    text,
                    String::new(),
                    templater::Mode::Insert { path, at },
                );
                return;
            }
        }
        let folder = self
            .active_path()
            .map(|p| vault::parent(&p).to_string())
            .unwrap_or_default();
        let base = if folder.is_empty() {
            "Untitled".to_string()
        } else {
            format!("{folder}/Untitled")
        };
        let path = v.available_path(&base, "md");
        if v.write(&path, "").is_err() {
            return;
        }
        v.index.write().unwrap().update(std::slice::from_ref(&path));
        self.templater.run(
            ctx,
            v,
            self.dv_settings.clone(),
            template,
            &path.clone(),
            String::new(),
            String::new(),
            templater::Mode::NewNote { path },
        );
    }

    /// Templater's "replace templates in the active file".
    pub fn replace_templates(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.get(self.active).filter(|t| t.quadro.is_none()) else {
            return;
        };
        let path = t.path.clone();
        let text = t.text.clone();
        self.save_tab(self.active);
        let Some(v) = &self.vault else { return };
        self.templater.run(
            ctx,
            v,
            self.dv_settings.clone(),
            &path.clone(),
            &path.clone(),
            text,
            String::new(),
            templater::Mode::Replace { path },
        );
    }

    fn finish_templates(&mut self) {
        for f in self.templater.poll() {
            let out = match f.result {
                Ok(o) if o.cancelled => {
                    if let templater::Mode::NewNote { path } = &f.mode {
                        if let Some(v) = &self.vault {
                            let _ = std::fs::remove_file(v.abs(path));
                        }
                    }
                    continue;
                }
                Ok(o) => o,
                Err(e) => {
                    self.toast(format!(
                        "Templater: {}",
                        e.lines().next().unwrap_or_default()
                    ));
                    continue;
                }
            };
            // the core Templates plugin's {{title}}, {{date}}, {{time}}
            let mut out = out;
            let target = match &f.mode {
                templater::Mode::Insert { path, .. }
                | templater::Mode::NewNote { path }
                | templater::Mode::Replace { path } => path.clone(),
            };
            let core = self
                .cfg
                .as_ref()
                .map(|c| c.read("templates.json"))
                .unwrap_or_default();
            let title = vault::basename(&target).trim_end_matches(".md").to_string();
            let replaced = templater::core_placeholders(&out.text, &title, &core);
            if replaced != out.text {
                // cursors keep their place only when nothing before them changed length; drop them otherwise
                out.cursors.clear();
                out.text = replaced;
            }
            let (path, start) = match &f.mode {
                templater::Mode::Insert { path, at } => {
                    if let Some(t) = self.tabs.iter_mut().find(|t| &t.path == path) {
                        let b = editor::char_to_byte(&t.text, *at);
                        t.text.insert_str(b, &out.text);
                        t.last_edit = Some(Instant::now());
                        (path.clone(), b)
                    } else {
                        continue;
                    }
                }
                templater::Mode::Replace { path } => {
                    if let Some(t) = self.tabs.iter_mut().find(|t| &t.path == path) {
                        t.text = out.text.clone();
                        t.last_edit = Some(Instant::now());
                    }
                    (path.clone(), 0)
                }
                templater::Mode::NewNote { path } => {
                    if let Some(v) = &self.vault {
                        let _ = v.write(path, &out.text);
                    }
                    self.vault.as_mut().unwrap().rescan();
                    self.open(path, true);
                    if let Some(t) = self.tabs.get_mut(self.active) {
                        t.text = out.text.clone();
                        t.saved = out.text.clone();
                        t.mode = Mode::Edit;
                    }
                    (path.clone(), 0)
                }
            };
            // the cursor of `tp.file.cursor()`
            if let (Some(&c), Some(t)) = (
                out.cursors.first(),
                self.tabs.iter_mut().find(|t| t.path == path),
            ) {
                let b = start + editor::utf16_to_byte(&out.text, c);
                let ci = editor::byte_to_char(&t.text, b);
                t.cursor = ci;
                let id = t.editor_id();
                PENDING_CURSOR.with(|p| *p.borrow_mut() = Some((id, ci)));
            }
            let mut current = path.clone();
            for op in &out.ops {
                match op["op"].as_str() {
                    Some("rename") => {
                        if let Some(to) = op["path"].as_str() {
                            if to != current {
                                let name = to.strip_suffix(".md").unwrap_or(to).to_string();
                                self.rename(&current, &name);
                                current = to.to_string();
                            }
                        }
                    }
                    Some("open") => {
                        if let Some(p) = op["path"].as_str() {
                            let p = p.to_string();
                            self.vault.as_mut().unwrap().rescan();
                            self.open(&p, true);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

thread_local! {
    /// An editor cursor to set on the next frame (after a template is inserted).
    static PENDING_CURSOR: std::cell::RefCell<Option<(egui::Id, usize)>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
impl App {
    /// The old 0.31 test entry point: one UI pass on the root `Ui`.
    pub fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        ctx.root_ui(|ui| eframe::App::ui(self, ui, frame));
        self.screenshot_if_requested(ctx);
    }
}

impl App {
    /// A layout screenshot, opt-in through `ATELIET_SCREENSHOT`. It costs
    /// nothing unless the variable is set.
    fn screenshot_if_requested(&mut self, ctx: &egui::Context) {
        let Ok(path) = std::env::var("ATELIET_SCREENSHOT") else {
            return;
        };
        if self.screenshot_taken {
            return;
        }
        if self.screenshot_started.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            eprintln!("[screenshot] waiting");
        }
        let started = *self.screenshot_started.get_or_insert_with(Instant::now);
        let delay = std::env::var("ATELIET_SCREENSHOT_DELAY")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(1600);
        if started.elapsed() < Duration::from_millis(delay) {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        self.screenshot_taken = true;
        let path = std::path::PathBuf::from(path);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        eprintln!(
            "[screenshot] requested {} screen {:?}",
            path.display(),
            ctx.content_rect()
        );
        ctx.request_screenshot(move |image| {
            let w = image.resolution()[0] as u32;
            let h = image.resolution()[1] as u32;
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for px in image.pixels().iter() {
                rgba.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
            }
            match image::save_buffer(&path, &rgba, w, h, image::ColorType::Rgba8) {
                Ok(()) => eprintln!("[screenshot] saved {} ({}x{})", path.display(), w, h),
                Err(e) => eprintln!("[screenshot] failed {}: {e}", path.display()),
            }
        });
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        self.screenshot_if_requested(ctx);
        // A mode can leave a grab/resize cursor behind when it switches;
        // start every frame from the arrow and let the widgets ask for theirs.
        ctx.set_cursor_icon(egui::CursorIcon::Default);
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        self.drops_and_paste(ctx);
        if !self.themed {
            self.palette = theme::apply(ctx, &self.appearance);
            self.themed = true;
        }
        #[cfg(target_os = "macos")]
        {
            // The native traffic lights need a little air above the cards.
            egui::Panel::top("native-top-margin")
                .show_separator_line(false)
                .exact_size(20.0)
                .frame(
                    egui::Frame::new()
                        .fill(egui::Color32::TRANSPARENT)
                        .inner_margin(egui::Margin::ZERO),
                )
                .show(ui, |_| {});
        }
        if self.vault.is_some() {
            if !self.tracker_mode && self.tracker.timer_active() {
                if let Some(v) = &self.vault {
                    self.tracker.stop_timer(v);
                }
                if let Some((text, _)) = self.tracker.notice.take() {
                    self.toast(text);
                }
            }
            self.wallpaper.tick(ctx);
            self.sync_surface();
            if self.wallpaper.dirty {
                self.wallpaper.dirty = false;
                if let Some(cfg) = &self.cfg {
                    self.wallpaper.save(cfg);
                }
            }
            self.wallpaper.paint(ctx);
        } else {
            self.palette.wallpaper = false;
            self.palette.islands = false;
            self.palette.column = false;
        }
        if self.vault.is_none() {
            self.video.tick(ctx);
            self.video.compact_bar(ui, self.palette);
            self.video.rail(ui, self.palette);
            panels::vault_picker(self, ui);
            self.video.sync(ctx, frame);
            crate::media_ui::sync(ctx, frame);
            return;
        }
        // changes on disk
        // the mouse's back and forward buttons
        let (mb, mf) = ctx.input(|i| {
            (
                i.pointer.button_pressed(egui::PointerButton::Extra1),
                i.pointer.button_pressed(egui::PointerButton::Extra2),
            )
        });
        if mb || mf {
            self.go_history(mb);
        }
        let changed = self.vault.as_mut().unwrap().poll_changes();
        if !changed.is_empty() {
            let v = self.vault.as_ref().unwrap();
            for t in &mut self.tabs {
                if t.is_note() && changed.contains(&t.path) && !t.dirty() {
                    if let Ok(text) = std::fs::read_to_string(v.abs(&t.path)) {
                        if text != t.text {
                            t.text = text.clone();
                            t.saved = text;
                        }
                    }
                }
            }
            self.caches.docs.retain(|p, _| !changed.contains(p));
            self.pictures.changed(&changed);
            self.journal.changed(&changed);
            for p in &changed {
                self.caches.images.remove(p);
            }
        }
        let generation = self
            .vault
            .as_ref()
            .unwrap()
            .index
            .read()
            .map(|ix| ix.generation)
            .unwrap_or(0);
        if generation != self.last_generation {
            self.last_generation = generation;
            ctx.request_repaint();
        }
        // tabs of the same note (one note in two panes) keep the same text
        self.sync_clones();
        // autosave a second after the last keystroke
        // the editors' spare layouts go when they have long been out of use
        for t in &mut self.tabs {
            t.highlight.trim();
        }
        let due: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.dirty()
                    && t.last_edit
                        .is_some_and(|e| e.elapsed() > Duration::from_millis(900))
            })
            .map(|(i, _)| i)
            .collect();
        for i in due {
            self.save_tab(i);
        }
        if self.tabs.iter().any(|t| t.dirty()) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.finish_templates();
        commands::shortcuts(self, ctx);
        self.video.tick(ctx);
        self.video.compact_bar(ui, self.palette);

        let reading = !self.journal_mode
            && !self.tracker_mode
            && !self.webcanvas_mode
            && !self.film_mode
            && self
                .tabs
                .get(self.active)
                .and_then(|t| t.reader.as_ref())
                .is_some_and(|r| r.immersive);
        let journal_immersive = self.journal_mode && self.journal.immersive;
        // O WebCanvas é um estúdio de tela cheia com cromo próprio: ribbon,
        // abas e barra de status do app dão lugar a ele.
        if !journal_immersive && !reading && !self.webcanvas_mode {
            panels::ribbon(self, ui);
        }
        // the status bar names the vault and the mode; it stays in the
        // Journal and the tracker, and goes with the immersive views
        if !journal_immersive && !reading && !self.webcanvas_mode {
            panels::status_bar(self, ui);
        }
        if self.webcanvas_mode {
            self.webcanvas_mode_ui(ui);
        } else if self.film_mode {
            self.film_mode_ui(ui);
        } else if self.journal_mode {
            self.journal_mode_ui(ui);
        } else if self.tracker_mode {
            self.tracker_mode_ui(ui);
        } else if reading {
            self.video.rail(ui, self.palette);
            self.central(ui);
        } else {
            // Preserve a writing column on small windows without changing the
            // user's sidebar preference; it returns when video is collapsed.
            if self.left_open
                && !(self.video.docked() && ctx.input(|i| i.viewport_rect()).width() < 960.0)
            {
                panels::left(self, ui);
            }
            if self.right_open || (self.video.docked() && self.side_reader.is_none()) {
                panels::right(self, ui);
            }
            // the reader beside the notes, as beside the Journal
            self.side_reader_ui(ui);
            panels::tab_bar(self, ui);
            self.central(ui);
        }

        self.updater.tick(ctx);
        if let Some(n) = self.updater.notice.take() {
            self.toast(n);
        }
        panels::update_window(self, ctx);
        commands::show_palette(self, ctx);
        panels::ask_dialog(self, ctx);
        panels::settings_window(self, ctx);
        self.wallpaper.adjust_ui(ctx, self.palette);
        self.templater.show_prompt(ctx, self.palette);
        let outcomes = self.video_tools.ui(ctx, self.vault.as_ref(), self.palette);
        for outcome in outcomes {
            match outcome {
                crate::video_tools::Outcome::Rename { path, to } => self.rename(&path, &to),
                crate::video_tools::Outcome::Insert(path) => {
                    if let Some(v) = self.vault.as_mut() {
                        v.rescan();
                    }
                    self.insert_pictures(&[path]);
                }
                crate::video_tools::Outcome::Toast(text) => self.toast(text),
            }
        }
        panels::toasts(self, ctx);
        self.video.sync(ctx, frame);
        crate::media_ui::sync(ctx, frame);
        // As views vivas do webcanvas (WKWebView no macOS) só aparecem no
        // modo WebCanvas, sem paleta/diálogo/configurações ou overlay interno
        // por cima; fora dele ficam ocultas.
        let covered = self.palette_ui.is_some() || self.ask.is_some() || self.settings_open;
        if self.webcanvas_mode {
            self.webcanvas.sync_native(ctx, frame, covered);
        } else {
            self.webcanvas.hide_all(ctx, frame);
        }
    }

    fn on_exit(&mut self) {
        if let Some(cfg) = &self.cfg {
            self.wallpaper.save(cfg);
        }
        self.video.shutdown();
        crate::media_ui::shutdown();
        self.webcanvas.shutdown();
        self.save_all();
        self.save_session();
        self.save_readers();
    }
}

impl App {
    /// A picture key as a vault path: one outside the vault is copied into the
    /// attachment folder (`importFolder`, or the open note's folder).
    pub fn picture_into_vault(&mut self, key: &str) -> String {
        let p = std::path::Path::new(key);
        let Some(v) = &self.vault else {
            return key.to_string();
        };
        if !p.is_absolute() {
            return key.to_string();
        }
        // already in the vault: its own path
        if let Ok(rel) = p.strip_prefix(&v.root) {
            return rel.to_string_lossy().replace('\\', "/");
        }
        let folder = self.attachment_folder();
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "anexo".into());
        let (stem, ext) = name
            .rsplit_once('.')
            .map(|(a, b)| (a.to_string(), format!(".{b}")))
            .unwrap_or((name.clone(), String::new()));
        let mut rel = if folder.is_empty() {
            name.clone()
        } else {
            format!("{folder}/{name}")
        };
        let mut n = 1;
        while v.abs(&rel).exists() {
            n += 1;
            rel = if folder.is_empty() {
                format!("{stem} {n}{ext}")
            } else {
                format!("{folder}/{stem} {n}{ext}")
            };
        }
        if let Some(d) = v.abs(&rel).parent() {
            let _ = std::fs::create_dir_all(d);
        }
        match std::fs::copy(p, v.abs(&rel)) {
            Ok(_) => rel,
            Err(_) => key.to_string(),
        }
    }

    /// Where files brought into notes go: Anima's attachment folder
    /// (`/` the root, `./` the note's folder), else the note's folder.
    pub fn attachment_folder(&self) -> String {
        let Some(_v) = &self.vault else {
            return String::new();
        };
        let here = self
            .active_path()
            .map(|a| vault::parent(&a).to_string())
            .unwrap_or_default();
        let att = self
            .cfg
            .as_ref()
            .map(|c| {
                c.read("app.json")["attachmentFolderPath"]
                    .as_str()
                    .unwrap_or("./")
                    .to_string()
            })
            .unwrap_or_else(|| "./".into());
        match att.as_str() {
            "/" | "" => String::new(),
            "./" | "." => here,
            a if a.starts_with("./") => {
                let sub = a.trim_start_matches("./").trim_matches('/');
                if here.is_empty() {
                    sub.to_string()
                } else {
                    format!("{here}/{sub}")
                }
            }
            a => a.trim_matches('/').to_string(),
        }
    }

    /// Files dropped on the window, and an image pasted into a note.
    pub(crate) fn drops_and_paste(&mut self, ctx: &egui::Context) {
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() && self.video.captures_drop(ctx) {
            return;
        }
        // in the Journal/WebCanvas, the note behind it is not where things go
        let note = !self.journal_mode
            && !self.tracker_mode
            && !self.webcanvas_mode
            && self
                .tabs
                .get(self.active)
                .is_some_and(|t| t.is_note() && t.path.to_lowercase().ends_with(".md"));
        if !dropped.is_empty() && !self.journal_mode && !self.tracker_mode && !self.webcanvas_mode {
            if note || self.tabs.is_empty() {
                let keys: Vec<String> = dropped
                    .iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect();
                self.insert_pictures(&keys);
                if let Some(v) = self.vault.as_mut() {
                    v.rescan();
                }
            }
        }
        // a picture on the clipboard (no text): saved as an attachment and embedded
        if note {
            if let Some(png) = crate::clipboard::pasted_image_png(ctx) {
                let folder = self.attachment_folder();
                let Some(v) = &self.vault else { return };
                let stamp = chrono::Local::now().format("%Y%m%d%H%M%S").to_string();
                let base = if folder.is_empty() { format!("Pasted image {stamp}") } else { format!("{folder}/Pasted image {stamp}") };
                let rel = v.available_path(&base, "png");
                if let Some(d) = v.abs(&rel).parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                if std::fs::write(v.abs(&rel), png).is_ok() {
                    self.vault.as_mut().unwrap().rescan();
                    self.insert_pictures(&[rel]);
                }
            }
        }
    }

    /// `![[picture]]` lines at the cursor of the open note (a new note when none is open).
    pub fn insert_pictures(&mut self, keys: &[String]) {
        self.insert_pictures_at(keys, None);
    }

    /// The same, before line `line` of the note when given (where a picture
    /// was dropped), else at the cursor.
    pub fn insert_pictures_at(&mut self, keys: &[String], line: Option<usize>) {
        if self.tabs.is_empty() {
            self.new_note("");
            self.ask = None;
        }
        if self
            .tabs
            .get(self.active)
            .is_none_or(|t| !t.is_note())
        {
            self.toast("Abra uma nota para pôr a imagem nela");
            return;
        }
        // pictures from outside the vault (shared library, external folders) are copied in first
        let keys: Vec<String> = keys.iter().map(|k| self.picture_into_vault(k)).collect();
        let embeds: String = keys
            .iter()
            .map(|k| format!("![[{}]]\n", k.rsplit('/').next().unwrap_or(k)))
            .collect();
        let Some(note) = self.embed_at(&embeds, line) else {
            return;
        };
        let what = match keys.as_slice() {
            [one] if crate::media_ui::is_video(one) => "Vídeo posto em".to_string(),
            [_] => "Imagem posta em".to_string(),
            _ if keys.iter().any(|k| crate::media_ui::is_video(k)) => {
                format!("{} mídias postas em", keys.len())
            }
            _ => format!("{} imagens postas em", keys.len()),
        };
        self.toast(format!("{what} {note}"));
    }

    /// Embed lines at the cursor of the note in use, as a block of their own
    /// and never inside the frontmatter. The note's name, or None when the tab
    /// in use is not a note.
    pub fn embed_at_cursor(&mut self, embeds: &str) -> Option<String> {
        self.embed_at(embeds, None)
    }

    /// Embed lines before line `line` of the note (its end past the last),
    /// or at the cursor; the same rules as `embed_at_cursor`.
    pub fn embed_at(&mut self, embeds: &str, line: Option<usize>) -> Option<String> {
        let t = self
            .tabs
            .get_mut(self.active)
            .filter(|t| t.is_note())?;
        let mut b = match line {
            Some(l) => {
                let mut at = 0;
                for _ in 0..l {
                    match t.text[at..].find('\n') {
                        Some(j) => at += j + 1,
                        None => {
                            at = t.text.len();
                            break;
                        }
                    }
                }
                at
            }
            None => editor::char_to_byte(&t.text, t.cursor.min(t.text.chars().count())),
        };
        // never inside the frontmatter: after it
        if let Some(rest) = t.text.strip_prefix("---\n") {
            if let Some(i) = rest.find("\n---") {
                let end = 4 + i + 4;
                let end = t.text[end..]
                    .find('\n')
                    .map(|j| end + j + 1)
                    .unwrap_or(t.text.len());
                if b < end {
                    b = end;
                }
            }
        }
        // a picture is a block: never split a line, go to its end
        if b > 0 && !t.text[..b].ends_with('\n') {
            b = t.text[b..]
                .find('\n')
                .map(|j| b + j)
                .unwrap_or(t.text.len());
        }
        let prefix = if b > 0 && !t.text[..b].ends_with('\n') {
            "\n"
        } else {
            ""
        };
        t.text.insert_str(b, &format!("{prefix}{embeds}"));
        t.cursor =
            editor::byte_to_char(&t.text, b) + prefix.chars().count() + embeds.chars().count();
        t.last_edit = Some(Instant::now());
        t.live.close();
        Some(vault::basename(&t.path).trim_end_matches(".md").to_string())
    }

    /// One pane of the centre: the active tab (a quadro, a book or a note).
    pub(crate) fn pane_ui(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>, centered: bool) {
        let p = self.palette;
        if self
            .tabs
            .get(self.active)
            .is_some_and(|t| t.reader.is_some())
        {
            self.reader_pane(ui);
            return;
        }
        if self
            .tabs
            .get(self.active)
            .is_some_and(|t| t.quadro.is_some())
        {
            let outs = {
                let Some(v) = self.vault.as_ref() else { return };
                let mut cx = crate::quadro_ui::Cx {
                    vault: v,
                    caches: &mut self.caches,
                    palette: p,
                };
                self.tabs[self.active]
                    .quadro
                    .as_mut()
                    .unwrap()
                    .ui(ui, &mut cx)
            };
            for o in outs {
                match o {
                    crate::quadro_ui::Out::Open(link) => self.open_link(&link, true),
                    crate::quadro_ui::Out::Toast(t) => self.toast(t),
                    crate::quadro_ui::Out::Rescan => {
                        if let Some(v) = self.vault.as_mut() {
                            v.rescan();
                        }
                    }
                }
            }
            return;
        }
        self.note_ui(ui, actions, centered);
    }

    /// Pictures dragged over the panes (from the file explorer): a note shows
    /// where they will go (the line between blocks in Live Preview, else the
    /// cursor or the end). On release: (tab, picture keys, line).
    fn picture_drop(
        &mut self,
        ui: &egui::Ui,
        panes: &[(egui::Rect, usize)],
    ) -> Option<(usize, Vec<String>, Option<usize>)> {
        let ctx = ui.ctx();
        // A picture, video or PDF dragged from the file explorer.
        let file = egui::DragAndDrop::payload::<String>(ctx).filter(|p| {
            (crate::media_ui::kind(p).is_some() || ateliet_core::images::is_image(p))
                && self.vault.as_ref().is_some_and(|v| v.abs(p).is_file())
        });
        let _file = file?;
        let pos = ctx.pointer_latest_pos()?;
        let &(rect, i) = panes.iter().find(|(r, _)| r.contains(pos))?;
        let t = self.tabs.get(i)?;
        let note = t.is_note();
        if !note {
            return None;
        }
        let p = self.palette;
        let painter = ui.painter_at(rect);
        painter.rect_stroke(
            rect.shrink(2.0),
            6.0,
            egui::Stroke::new(2.0_f32, p.accent_strong),
            egui::StrokeKind::Inside,
        );
        let spot = if note { t.live.drop_line(pos.y) } else { None };
        if let Some((_, y)) = spot {
            let y = y.clamp(rect.top() + 4.0, rect.bottom() - 4.0);
            painter.hline(
                (rect.left() + 24.0)..=(rect.right() - 24.0),
                y,
                egui::Stroke::new(2.0_f32, p.accent_strong),
            );
            painter.circle_filled(egui::pos2(rect.left() + 24.0, y), 3.5, p.accent_strong);
        }
        // the end of the note when nothing tells where (the reading view)
        let line = spot
            .map(|s| s.0)
            .or_else(|| (note && t.mode == Mode::Read).then(|| t.text.split('\n').count()));
        if !ctx.input(|inp| inp.pointer.any_released()) {
            return None;
        }
        let key = egui::DragAndDrop::take_payload::<String>(ctx)?;
        Some((i, vec![key.to_string()], line))
    }

    fn central(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        let p = self.palette;
        let frame = if p.wallpaper {
            egui::Frame::new().inner_margin(egui::Margin::same(7))
        } else {
            egui::Frame::new().inner_margin(egui::Margin::ZERO)
        };
        let column_ok = self.panes.is_none()
            && self
                .tabs
                .get(self.active)
                .is_some_and(|t| t.is_note());
        let mut actions: Vec<Action> = Vec::new();
        let mut dropped = None;
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::unique("ateliet-work-rect"), ui.max_rect()));
            let mut column = None;
            if p.wallpaper && p.column && column_ok {
                // A floating reading pane, narrower than the window, so the
                // scene keeps its margins and the paper shows its edges.
                let full = ui.max_rect();
                let w = (full.width() * 0.62)
                    .clamp(420.0, 900.0)
                    .min((full.width() - 24.0).max(120.0));
                let card = egui::Rect::from_center_size(
                    full.center(),
                    egui::vec2(w, (full.height() - 6.0).max(120.0)),
                );
                let shadow = egui::Shadow {
                    offset: [0, 16],
                    blur: 52,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(if p.dark { 150 } else { 80 }),
                };
                ui.painter().add(shadow.as_shape(card, 24.0));
                self.surface_card(ui, card, p.bg, -0.03, 24.0);
                let inner = card.shrink2(egui::vec2(34.0, 14.0));
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                child.set_clip_rect(inner.intersect(ui.clip_rect()));
                column = Some(child);
            } else if p.wallpaper {
                let card = ui.max_rect();
                let shadow = egui::Shadow {
                    offset: [0, 14],
                    blur: 48,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(if p.dark { 150 } else { 70 }),
                };
                ui.painter().add(shadow.as_shape(card, 18.0));
                self.surface_card(ui, card, p.bg, -0.03, 18.0);
            } else {
                ui.painter().rect_filled(ui.clip_rect(), 0.0, p.bg);
            }
            let ui = match column {
                Some(ref mut c) => c,
                None => ui,
            };
            if self.tabs.is_empty() {
                panels::empty_state(self, ui);
                return;
            }
            self.fix_panes();
            let full = ui.available_rect_before_wrap();
            let Some(tree) = self.panes.clone() else {
                self.pane_ui(ui, &mut actions, true);
                dropped = self.picture_drop(ui, &[(full, self.active)]);
                if let Some(uid) = self.tabs.get(self.active).map(|t| t.uid) {
                    self.dock_ui(ui, &[(uid, full)]);
                }
                return;
            };
            let mut tree = tree;
            tree.fit(full);
            let (rects, handles) = tree.layout(full);
            self.panes = Some(tree);
            let grip = |h: &crate::panes::Handle| {
                if h.down {
                    egui::Rect::from_center_size(
                        egui::pos2(h.span.center().x, h.at),
                        egui::vec2(h.span.width(), 9.0),
                    )
                } else {
                    egui::Rect::from_center_size(
                        egui::pos2(h.at, h.span.center().y),
                        egui::vec2(9.0, h.span.height()),
                    )
                }
            };
            let grips: Vec<egui::Rect> = handles.iter().map(grip).collect();
            let focused = self.active;
            let mut focus_to = None;
            let mut close = None;
            let mut bodies = Vec::new();
            for &(uid, rect) in &rects {
                let Some(i) = self.uid_index(uid) else {
                    continue;
                };
                let pressed = ui.input(|inp| {
                    inp.pointer.any_pressed()
                        && inp.pointer.interact_pos().is_some_and(|q| {
                            rect.contains(q) && !grips.iter().any(|g| g.contains(q))
                        })
                });
                if pressed && i != focused {
                    focus_to = Some(i);
                }
                let head = egui::Rect::from_min_max(
                    rect.min,
                    egui::pos2(rect.max.x, rect.min.y + PANE_HEAD),
                );
                let body = egui::Rect::from_min_max(egui::pos2(rect.min.x, head.max.y), rect.max);
                if self.pane_head(ui, head, i, i == focused) {
                    close = Some(uid);
                }
                self.active = i;
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(body).id_salt(("pane", uid)),
                    |ui| {
                        ui.set_clip_rect(body);
                        self.pane_ui(ui, &mut actions, true);
                    },
                );
                self.active = focused;
                bodies.push((body, i));
            }
            // the lines between the panes move; a double click evens the two around it
            for (h, g) in handles.iter().zip(&grips) {
                let hr = ui.interact(
                    *g,
                    ui.scope_id().with(("pane-line", &h.path, h.k)),
                    egui::Sense::click_and_drag(),
                );
                if hr.hovered() || hr.dragged() {
                    ui.ctx().set_cursor_icon(if h.down {
                        egui::CursorIcon::ResizeVertical
                    } else {
                        egui::CursorIcon::ResizeHorizontal
                    });
                }
                if hr.dragged() {
                    if let (Some(q), Some(n)) = (hr.interact_pointer_pos(), self.panes.as_mut()) {
                        n.drag(h, if h.down { q.y } else { q.x });
                    }
                }
                if hr.drag_stopped() {
                    self.save_session();
                }
                if hr.double_clicked() {
                    if let Some(n) = self.panes.as_mut() {
                        n.even(h);
                    }
                    self.save_session();
                }
                let line = if hr.hovered() || hr.dragged() {
                    egui::Stroke::new(2.0_f32, p.accent_strong)
                } else {
                    egui::Stroke::new(1.0_f32, crate::theme::mix(p.bg, p.border, 0.65))
                };
                if h.down {
                    ui.painter().hline(h.span.x_range(), h.at, line);
                } else {
                    ui.painter().vline(h.at, h.span.y_range(), line);
                }
            }
            dropped = self.picture_drop(ui, &bodies);
            self.dock_ui(ui, &rects);
            if let Some(i) = focus_to.filter(|&i| i < self.tabs.len()) {
                // the other pane becomes the one in use; the panes stay where they are
                self.active = i;
                self.pane_focus = self.tabs[i].uid;
            }
            if let Some(uid) = close {
                self.close_pane(uid);
            }
        });
        // pictures dragged from the side panel: into the pane they were dropped on
        if let Some((i, keys, line)) = dropped {
            if i != self.active && i < self.tabs.len() {
                self.active = i;
                self.pane_focus = self.tabs[i].uid;
            }
            self.insert_pictures_at(&keys, line);
        }
        self.hover_preview(ctx, &mut actions);
        for a in actions {
            self.apply(a);
        }
        self.sync_clones();
    }

    /// The strip on top of each pane when the centre is divided: what it
    /// shows, a grip to drag it elsewhere, and a button to close it. True
    /// when that button was clicked.
    fn pane_head(&mut self, ui: &mut egui::Ui, rect: egui::Rect, i: usize, focused: bool) -> bool {
        let p = self.palette;
        let t = &self.tabs[i];
        let uid = t.uid;
        let painter = ui.painter_at(rect);
        // One continuous page: focus lives in the title, not in a coloured
        // rule or a second shaded toolbar above the note. With a wallpaper the
        // head stays part of the same sheet of paper.
        if !p.wallpaper {
            painter.rect_filled(rect, 0.0, p.bg);
        }
        let xr = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 18.0, rect.center().y),
            egui::vec2(24.0, 24.0),
        );
        let drag_rect = egui::Rect::from_min_max(rect.min, egui::pos2(xr.left() - 2.0, rect.max.y));
        let r = ui.interact(
            drag_rect,
            ui.scope_id().with(("pane-head", uid)),
            egui::Sense::click_and_drag(),
        );
        if r.drag_started() {
            self.pane_drag = Some(uid);
        }
        if r.hovered() && self.pane_drag.is_none() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let cy = rect.center().y;
        let ink = if focused { p.text } else { p.muted };
        let copies = if t.is_note() {
            self.tabs
                .iter()
                .filter(|o| o.path == t.path && o.is_note())
                .count()
        } else {
            1
        };
        let twin = copies > 1;
        let title = format!(
            "{}{}{}",
            t.title(),
            if twin {
                format!("  ×{copies}")
            } else {
                String::new()
            },
            if t.dirty() { " •" } else { "" }
        );
        let mut job = egui::text::LayoutJob::single_section(
            title,
            egui::TextFormat {
                font_id: if focused {
                    crate::kit::medium(12.0)
                } else {
                    egui::FontId::proportional(12.0)
                },
                color: if focused { p.text } else { p.muted },
                ..Default::default()
            },
        );
        // Reserve the close target even while hidden so titles never jump.
        job.wrap =
            egui::text::TextWrapping::truncate_at_width((xr.left() - rect.left() - 22.0).max(0.0));
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        painter.galley(
            egui::pos2(rect.left() + 16.0, cy - galley.size().y / 2.0),
            galley,
            ink,
        );
        if twin {
            r.clone().on_hover_text("A mesma nota em outro painel: o que escrever num aparece no outro. Arraste para mudar de lugar.");
        } else {
            r.clone().on_hover_text("Arraste para mudar o painel de lugar: solte na borda de outro painel para pô-lo ao lado, acima ou abaixo, ou no meio para trocar os dois.");
        }
        let xresp = ui
            .interact(xr, ui.scope_id().with(("pane-close", uid)), egui::Sense::click())
            .on_hover_text("Fechar o painel");
        if xresp.hovered() {
            painter.rect_filled(xr, 5.0, p.bg_active);
        }
        if ui.rect_contains_pointer(rect) || xresp.has_focus() {
            painter.text(
                xr.center(),
                egui::Align2::CENTER_CENTER,
                crate::icons::X,
                crate::kit::icon_font(12.0),
                p.muted,
            );
        }
        xresp.clicked()
    }

    /// A pane (or a tab from the bar) dragged over the panes: the part of the
    /// pane under the pointer it would take is shown, and on release it goes
    /// there.
    fn dock_ui(&mut self, ui: &egui::Ui, panes: &[(u64, egui::Rect)]) {
        let Some(uid) = self.pane_drag else { return };
        let ctx = ui.ctx();
        if self.uid_index(uid).is_none() {
            self.pane_drag = None;
            return;
        }
        let pos = ctx.pointer_latest_pos();
        let released = ctx.input(|i| i.pointer.any_released() || !i.pointer.any_down());
        let spot = pos.and_then(|q| {
            panes
                .iter()
                .find(|(_, r)| r.contains(q))
                .map(|&(t, r)| (t, r, crate::panes::Side::at(r, q)))
        });
        if released {
            self.pane_drag = None;
            if let Some((target, _, side)) = spot {
                self.dock(uid, target, side);
            }
            return;
        }
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let Some((target, rect, side)) = spot else {
            return;
        };
        if target == uid {
            return;
        }
        let p = self.palette;
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("pane-dock"),
        ));
        let zone = side.preview(rect).shrink(4.0);
        painter.rect(
            zone,
            8.0,
            p.accent_strong.gamma_multiply(0.18),
            egui::Stroke::new(2.0_f32, p.accent_strong),
            egui::StrokeKind::Inside,
        );
        let hint = match side {
            crate::panes::Side::Left => "À esquerda",
            crate::panes::Side::Right => "À direita",
            crate::panes::Side::Top => "Acima",
            crate::panes::Side::Bottom => "Abaixo",
            crate::panes::Side::Center => "Neste lugar",
        };
        painter.text(
            zone.center(),
            egui::Align2::CENTER_CENTER,
            hint,
            crate::kit::medium(13.0),
            p.accent_strong,
        );
        ctx.request_repaint();
    }

    /// Hovering a note link for a moment shows the note in a small window,
    /// which stays while the pointer is over it.
    fn hover_preview(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let now_frame = ctx.cumulative_pass_nr();
        let hovered: Option<(String, egui::Pos2, u64)> =
            ctx.data(|d| d.get_temp(egui::Id::unique("md-hover-link")));
        let fresh = hovered.filter(|h| h.2 + 1 >= now_frame);
        let ptr = ctx.input(|i| i.pointer.hover_pos());
        let over_popup =
            matches!((self.hover_rect, ptr), (Some(r), Some(q)) if r.expand(8.0).contains(q));
        match (&fresh, &self.hover) {
            (Some((t, pos, _)), Some((h, _, _))) if t == h => {
                let _ = pos;
            }
            (Some((t, pos, _)), _) => self.hover = Some((t.clone(), Instant::now(), *pos)),
            (None, _) if over_popup => {}
            (None, _) => {
                self.hover = None;
                self.hover_rect = None;
            }
        }
        let Some((target, since, pos)) = self.hover.clone() else {
            return;
        };
        if since.elapsed() < Duration::from_millis(450) {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        let Some(vault) = self.vault.as_ref() else {
            return;
        };
        let source = self.active_path().unwrap_or_default();
        let p = self.palette;
        let size = self.appearance.font_size * 0.9;
        let mut host = RenderHost {
            vault,
            palette: p,
            size,
            source: &source,
            caches: &mut self.caches,
            settings: &self.dv_settings,
        };
        let Some((path, doc)) = host.embed(&target) else {
            return;
        };
        let area = egui::Area::new(egui::Id::unique("link-preview"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos + egui::vec2(12.0, 16.0))
            .constrain(true);
        let resp = area.show(ctx, |ui| {
            egui::Frame::new()
                .fill(p.bg)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .corner_radius(10.0)
                .shadow(egui::Shadow {
                    offset: [0, 6],
                    blur: 24,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(50),
                })
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(420.0);
                    ui.label(
                        egui::RichText::new(vault::basename(&path).trim_end_matches(".md"))
                            .font(crate::kit::medium(14.0))
                            .color(p.muted),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .id_salt("link-preview-scroll")
                        .show(ui, |ui| {
                            let mut r = Renderer::new(&mut host);
                            r.blocks(ui, &doc.blocks);
                            actions.append(&mut r.actions);
                        });
                });
        });
        self.hover_rect = Some(resp.response.rect);
    }

    /// The open note: title and editor / Live Preview / reading view.
    fn note_ui(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>, centered: bool) {
        let p = self.palette;
        {
            let size = self.appearance.font_size;
            let readable = self.readable;
            let active = self.active;
            let Some(vault) = self.vault.as_ref() else {
                return;
            };
            let tab = &mut self.tabs[active];
            if tab.find.bar(ui, &tab.path, &mut tab.text) {
                tab.last_edit = Some(std::time::Instant::now());
                tab.live.buf.clone_from(&tab.text);
                tab.live.buf_end = tab.text.split('\n').count().saturating_sub(1);
            }
            crate::find::set_highlight(&tab.find);
            tab.live.spots.clear();
            crate::align::set_current(crate::align::TextAlign::of_note(&tab.text));
            let max_w = if readable && centered {
                crate::typo::get().line_width.unwrap_or(46.0 * size)
            } else {
                f32::INFINITY
            };
            // a narrow pane (the centre divided) keeps its room for the text
            let pad = if centered && ui.available_width() > 420.0 {
                32.0
            } else {
                14.0
            };
            let salt = ("note", tab.path.clone(), tab.mode == Mode::Read, centered);
            // the editor's lines left for later (a long note just opened, or another width)
            let editing =
                tab.mode == Mode::Edit && (!self.live_preview || tab.live.active.is_some());
            let grown = if editing && tab.highlight.incomplete() {
                let st = if self.live_preview {
                    editor::Styles::live(size, p)
                } else {
                    editor::Styles::source(size, p)
                };
                let reveal = editor::reveal_of(ui.ctx(), tab.editor_id(), &tab.text);
                let busy = ui.input(|i| {
                    !i.events.is_empty()
                        || i.pointer.any_down()
                        || i.smooth_scroll_delta != egui::Vec2::ZERO
                });
                {
                    let ppp = ui.ctx().pixels_per_point();
                    ui.ctx()
                        .fonts_mut(|f| tab.highlight.advance(f, ppp, &tab.text, &st, reveal, busy))
                }
            } else {
                0.0
            };
            // what the rendered note measured out of view last frame moves the view with it
            let area = crate::heights::keep_view(
                ui,
                egui::ScrollArea::vertical().id_salt(&salt),
                &salt,
                &mut tab.live.heights,
                grown,
            );
            area.auto_shrink([false, false]).show(ui, |ui| {
                let avail = ui.available_width();
                let w = avail.min(max_w + 2.0 * pad);
                let side = ((avail - w) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(side + pad);
                    ui.vertical(|ui| {
                        ui.set_width((w - 2.0 * pad).max(140.0));
                        if centered {
                            ui.add_space(28.0);
                            // inline title
                            ui.label(egui::RichText::new(vault::basename(&tab.path)).size(size * 1.9).family(egui::FontFamily::Name("theme-text-bold".into())).color(p.text));
                            ui.add_space(10.0);
                        }
                        // While the note is text (source mode, or the editor
                        // opened over Live Preview), the embed is not drawn;
                        // the same video card follows the editor in its flow.
                        let video_card = |ui: &mut egui::Ui, tab: &Tab| {
                            let byte = editor::char_to_byte(&tab.text, tab.cursor.min(tab.text.chars().count()));
                            let line = tab.text[..byte].matches('\n').count();
                            if let Some((_, target)) = crate::media_ui::nearest_video_embed(&tab.text, line) {
                                if let Some(rel) = vault.resolve(&target, &tab.path) {
                                    let abs = vault.abs(&rel);
                                    if abs.is_file() {
                                        ui.add_space(18.0);
                                        let name = target.rsplit('/').next().unwrap_or(&target);
                                        crate::media_ui::video_block(ui, &abs, name, p);
                                    }
                                }
                            }
                        };
                        match tab.mode {
                            Mode::Edit if self.live_preview => {
                                let st = editor::Styles::live(size, p);
                                let path = tab.path.clone();
                                let mut host = RenderHost { vault, palette: p, size, source: &path, caches: &mut self.caches, settings: &self.dv_settings };
                                let mut acts = crate::live::show(ui, tab, &mut host, &st);
                                actions.append(&mut acts);
                                if tab.focus_pending && tab.live.active.is_some() {
                                    // a note opened by the user is ready for the
                                    // first keystroke; a resting Live Preview (no
                                    // editor drawn yet) keeps the request for when
                                    // it enters editing
                                    tab.focus_pending = false;
                                    ui.ctx().memory_mut(|m| m.request_focus(tab.editor_id()));
                                }
                                if tab.live.active.is_some() {
                                    video_card(ui, tab);
                                }
                            }
                            // the source, with Dataview results shown in place
                            Mode::Edit if !tab.find.open && !crate::live::query_blocks(&tab.text).is_empty() => {
                                let st = editor::Styles::source(size, p);
                                let blocks = crate::live::query_blocks(&tab.text);
                                let path = tab.path.clone();
                                let mut host = RenderHost { vault, palette: p, size, source: &path, caches: &mut self.caches, settings: &self.dv_settings };
                                let mut acts = crate::live::source_with_queries(ui, tab, &mut host, &st, &blocks);
                                actions.append(&mut acts);
                            }
                            Mode::Edit => {
                                let st = editor::Styles::source(size, p);
                                let id = tab.editor_id();
                                if tab.focus_pending {
                                    // opened by palette, link, ⌘O, --continue or a
                                    // system file: focus once, on the first frame
                                    tab.focus_pending = false;
                                    ui.ctx().memory_mut(|m| m.request_focus(id));
                                }
                                if let Some((pid, ci)) = PENDING_CURSOR.with(|c| c.borrow_mut().take()) {
                                    if pid == id {
                                        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                                        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(ci))));
                                        state.store(ui.ctx(), id);
                                        ui.ctx().memory_mut(|m| m.request_focus(id));
                                    } else {
                                        PENDING_CURSOR.with(|c| *c.borrow_mut() = Some((pid, ci)));
                                    }
                                }
                                if let Some(line) = tab.scroll_to.take() {
                                    let b = tab.text.split_inclusive('\n').take(line).map(str::len).sum::<usize>();
                                    let ci = editor::byte_to_char(&tab.text, b);
                                    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                                    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(ci))));
                                    state.store(ui.ctx(), id);
                                    ui.ctx().memory_mut(|m| m.request_focus(id));
                                }
                                if let Some(range) = tab.find.pending.take() {
                                    crate::find::request_scroll(ui.ctx(), id, range);
                                }
                                let before = tab.text.len();
                                let before_hash = {
                                    let mut h = DefaultHasher::new();
                                    tab.text.hash(&mut h);
                                    h.finish()
                                };
                                let resp = ui.add(editor::editor_widget(&mut tab.text, id, &mut tab.highlight, &st, 30));
                                tab.highlight.schedule_advance(ui.ctx());
                                if let Some(state) = egui::TextEdit::load_state(ui.ctx(), id) {
                                    if let Some(r) = state.cursor.char_range() {
                                        tab.cursor = r.primary.index.0;
                                    }
                                }
                                let after_hash = {
                                    let mut h = DefaultHasher::new();
                                    tab.text.hash(&mut h);
                                    h.finish()
                                };
                                if resp.changed() || before != tab.text.len() || before_hash != after_hash {
                                    tab.last_edit = Some(Instant::now());
                                }
                                video_card(ui, tab);
                            }
                            Mode::Read if tab.find.open => {
                                // Source line ranges let a match in any paragraph (not only a
                                // heading) navigate without leaving the reading view.
                                tab.live.refresh(&tab.text);
                                let target = tab.find.pending.take();
                                let line = target.as_ref().map(|r| tab.text[..r.start].bytes().filter(|b| *b == b'\n').count());
                                let mut host = RenderHost { vault, palette: p, size, source: &tab.path, caches: &mut self.caches, settings: &self.dv_settings };
                                let gap = size * crate::typo::get().gap;
                                let width = ui.available_width();
                                // only the segments in view (and the one searched for) are drawn
                                let mut heights = std::mem::take(&mut tab.live.heights);
                                let mut pass = heights.pass(ui);
                                for (i, seg) in tab.live.segs.iter().enumerate() {
                                    if i > 0 { ui.add_space(gap); }
                                    let is_target = line.is_some_and(|l| seg.start <= l && l <= seg.end);
                                    if is_target {
                                        let offset: usize = tab.text.split_inclusive('\n').take(seg.start).map(str::len).sum();
                                        if let Some(range) = &target {
                                            crate::find::begin_target(&seg.text, range.start.saturating_sub(offset).min(seg.text.len()));
                                        }
                                    }
                                    let rect = pass.piece(ui, seg.hash ^ 0x5eed_0f_f1d, || crate::heights::estimate(&seg.text, size, width), is_target, |ui| {
                                        let mut r = Renderer::new(&mut host);
                                        if seg.frontmatter {
                                            crate::find::plain(ui, &seg.text, egui::FontId::monospace(size), p.muted);
                                        } else {
                                            r.blocks(ui, &seg.doc.blocks);
                                        }
                                        actions.append(&mut r.actions);
                                    });
                                    if is_target && !crate::find::end_target() {
                                        ui.scroll_to_rect(rect, Some(egui::Align::Center));
                                    }
                                }
                                pass.finish(ui);
                                tab.live.heights = heights;
                            }
                            Mode::Read => {
                                let doc = tab.doc();
                                let doc_key = editor::text_hash(&tab.text);
                                let mut host = RenderHost { vault, palette: p, size, source: &tab.path, caches: &mut self.caches, settings: &self.dv_settings };
                                let mut r = Renderer::new(&mut host);
                                r.scroll_to = tab.scroll_to.take();
                                // only the blocks in view (and a heading scrolled to) are drawn
                                let mut heights = std::mem::take(&mut tab.live.heights);
                                let mut pass = heights.pass(ui);
                                let line = r.typo.line;
                                for (i, b) in doc.blocks.iter().enumerate() {
                                    if i > 0 {
                                        // as Renderer::blocks spaces them
                                        let gap = match b {
                                            markdown::Block::Space(_) => 0.0,
                                            markdown::Block::Heading { level, .. } => size * if *level <= 2 { 1.5 } else { 1.1 },
                                            _ => size * r.typo.gap,
                                        };
                                        ui.add_space(gap);
                                    }
                                    let target = matches!(b, markdown::Block::Heading { line, .. } if r.scroll_to == Some(*line));
                                    pass.piece(ui, doc_key ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15), || size * line * 2.0, target, |ui| r.block(ui, b));
                                }
                                pass.finish(ui);
                                tab.live.heights = heights;
                                actions.append(&mut r.actions);
                            }
                        }
                        ui.add_space(200.0);
                    });
                });
            });
            crate::find::clear_highlight();
            crate::align::set_current(crate::align::TextAlign::Left);
        }
    }
}

#[cfg(test)]
mod workflow_tests;
