//! Cinema studio: an EffectCraft-shaped dock over the compositor.
//!
//! The engine is `techne_core::compositor` (pure Rust, tiny-skia). The screen
//! keeps the grammar of the compositors we follow — a project bin, a viewer
//! with a checkerboard and a transport, properties, a searchable effects
//! panel, a timeline with keys and markers, and a render queue — in the
//! house's paper, ink and non-photographic blue.

use crate::app::App;
use crate::studios::{header, Studio};
use crate::theme::{mix, Palette};
use eframe::egui::{self, Color32, FontId, Rect, RichText, Sense, Stroke, Vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use techne_core::cinema::{CinemaPrefs, EffectLibrary, JobStatus, ProxyMode, RenderJob, RenderQueue};
use techne_core::compositor::{
    Animated, Blend, Comp, Effect, FontFace, Interp, Interpolate, Layer, LayerKind, RenderCache,
    ShapeKind, ShapeSpec, TextSpec,
};
use techne_core::motion::{
    AlignEdge, Bounds, EaseCurve, HandleSide, Response, ResponseMode, ValueCurve, PRESETS,
};
use techne_core::native::{Kind, Package};

pub struct Cinema {
    pub downloads: crate::studios::download::Downloads,
    pub comp: Comp,
    pub rel: Option<String>,
    pub projects: Vec<String>,
    pub project_rows: Vec<ProjectRow>,
    pub selected: Option<usize>,
    /// The layers the align and quick panels act on, by id: the command-click
    /// selection EDITKIT made normal.
    pub multi: Vec<u64>,
    pub tab: Tab,
    /// The sprite light shared with the dev studio's game tool.
    pub light: crate::studios::light::LightTool,
    pub keysel: Option<KeySel>,
    pub ease_clip: Option<EaseCurve>,
    pub align_to_selection: bool,
    pub align_margin: f32,
    pub align_gap: f32,
    pub quick: QuickPreset,
    pub quick_dir: QuickDir,
    pub quick_dur: f32,
    pub quick_step: f32,
    pub bpm: f32,
    pub beat_offset: f64,
    pub snap_beats: bool,
    pub time: f64,
    pub playing: bool,
    /// Fit factor of the viewer (1.0 = fit the window).
    pub zoom: f32,
    pub pan: Vec2,
    pub safe: bool,
    pub ruler: bool,
    pub workspace: Workspace,
    pub tool: Tool,
    pub snap: bool,
    pub project_search: String,
    pub effect_search: String,
    pub right_tab: RightTab,
    pub bottom_tab: BottomTab,
    pub new_name: String,
    pub new_w: u32,
    pub new_h: u32,
    pub new_fps: f64,
    pub new_dur: f64,
    pub tl_start: f64,
    pub tl_span: f64,
    pub tl_scroll: f32,
    pub last_export: Option<String>,
    pub dirty: bool,
    /// Preview and render resolution: full, half or quarter (persisted).
    pub proxy: ProxyMode,
    /// The persistent render queue (`.obsidian/techne/cinema-queue.json`).
    pub queue: RenderQueue,
    /// Named effect presets: builtins plus the user's (persisted).
    pub presets: EffectLibrary,
    /// The name typed for "save the layer's effects as a preset".
    pub preset_name: String,
    /// Which scalar property the value-curve editor is shaping.
    pub curve_prop: ScalarProp,
    /// Selected key in the value-curve editor.
    pub curve_sel: Option<usize>,
    /// Owner (layer id, property) of `curve_sel`, to reset it on a change.
    curve_owner: Option<(u64, ScalarProp)>,
    /// The vault the state above was loaded from.
    state_root: Option<PathBuf>,
    prefs_dirty: bool,
    queue_dirty: bool,
    /// Snapshots before each gesture, newest last; `redo` mirrors them.
    undo: Vec<Comp>,
    redo: Vec<Comp>,
    /// The pointer/focus that owns the current undo entry, so a drag or a
    /// typed word is one step and not one per frame.
    undo_gesture: Option<egui::Id>,
    /// What this stack tells the unified history of the suite.
    pub(crate) history: crate::studios::history::Feed,
    /// The `salvar / descartar / cancelar` dialog for leaving the studio.
    leave: Option<Leave>,
    /// "nova composição" over unsaved work is waiting for confirmation.
    new_ask: bool,
    /// Answered "descartar": the automatic save on the way out must not run.
    discard: bool,
    pub status: Option<String>,
    #[allow(dead_code)]
    pub exported: bool,
    worker: Option<Worker>,
    preview: Option<(u64, f64, egui::TextureHandle)>,
    /// The preview frame being drawn on a worker thread, if any. The UI
    /// keeps `preview` (the previous texture) on screen until this lands.
    preview_job: Option<PreviewJob>,
    cache: RenderCache,
    revision: u64,
    tick: Instant,
    draw_start: Option<[f32; 2]>,
    error: Option<String>,
}

/// Where the exit dialog wants to go when the person answers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leave {
    Home,
    Notes,
    Quit,
}

/// The three answers of the exit dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeaveChoice {
    Save,
    Discard,
    Cancel,
}

/// What the answer did: stay in the studio or leave by that door.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeaveDone {
    Stay,
    Home,
    Notes,
    Quit,
}

impl LeaveDone {
    fn from_leave(leave: Leave) -> LeaveDone {
        match leave {
            Leave::Home => LeaveDone::Home,
            Leave::Notes => LeaveDone::Notes,
            Leave::Quit => LeaveDone::Quit,
        }
    }
}

/// A composition in the project bin, with what its columns show.
#[derive(Clone, Debug)]
pub struct ProjectRow {
    pub rel: String,
    pub name: String,
    pub kind: &'static str,
    pub width: u32,
    pub height: u32,
    pub duration: f64,
}

/// What the render worker sends back while a job runs.
enum JobEvent {
    Progress(f32),
    Done(Result<PathBuf, String>),
}

/// The render thread currently running one queue job.
struct Worker {
    id: u64,
    rx: Receiver<JobEvent>,
}

/// One preview frame being drawn on a worker thread. `key` is the
/// (revision, time) it was asked for, so a result that arrives after the
/// playhead moved is discarded instead of shown; `nearest` remembers the
/// sampling the proxy asked for. Only the UI thread touches the texture.
struct PreviewJob {
    key: (u64, f64),
    nearest: bool,
    rx: Receiver<Result<egui::ColorImage, String>>,
}

/// The animated scalar properties the value-curve editor can shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarProp {
    Opacity,
    Rotation,
}

impl ScalarProp {
    pub const ALL: [ScalarProp; 2] = [ScalarProp::Opacity, ScalarProp::Rotation];

    pub fn label(self) -> &'static str {
        match self {
            ScalarProp::Opacity => "opacidade",
            ScalarProp::Rotation => "rotação",
        }
    }

    pub fn anim<'a>(self, l: &'a Layer) -> &'a Animated<f32> {
        match self {
            ScalarProp::Opacity => &l.opacity,
            ScalarProp::Rotation => &l.transform.rotation,
        }
    }

    pub fn anim_mut<'a>(self, l: &'a mut Layer) -> &'a mut Animated<f32> {
        match self {
            ScalarProp::Opacity => &mut l.opacity,
            ScalarProp::Rotation => &mut l.transform.rotation,
        }
    }
}

/// Loads the composition a queue job points at: a `.comp.json`, a `.tcinema`
/// package or an EffectCraft `.ecproj`.
fn load_comp_for(root: &Path, rel: &str) -> Result<Comp, String> {
    if rel.ends_with(".tcinema") {
        let pkg = Package::load(&root.join(rel))?;
        serde_json::from_value(pkg.content).map_err(|e| format!("{rel}: {e}"))
    } else if rel.ends_with(".ecproj") {
        let text = std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        techne_core::compositor::from_ecproj(&text)
    } else {
        Comp::load(root, rel)
    }
}

/// tiny-skia hands back premultiplied RGBA; the texture wants straight alpha.
fn preview_rgba(premul: &[u8]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(premul.len());
    for px in premul.chunks_exact(4) {
        let a = px[3] as u16;
        if a == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            rgba.extend_from_slice(&[
                ((px[0] as u16 * 255) / a).min(255) as u8,
                ((px[1] as u16 * 255) / a).min(255) as u8,
                ((px[2] as u16 * 255) / a).min(255) as u8,
                px[3],
            ]);
        }
    }
    rgba
}

impl Default for Cinema {
    fn default() -> Self {
        // A start tab for layout screenshots, the same way TECHNE_CINEMA_TIME
        // pins the playhead.
        let tab = match std::env::var("TECHNE_CINEMA_TAB").ok().as_deref() {
            Some("curva") | Some("curve") => Tab::Curve,
            Some("alinhar") | Some("align") => Tab::Align,
            Some("rapido") | Some("quick") => Tab::Quick,
            Some("luz") | Some("light") => Tab::Light,
            _ => Tab::Layer,
        };
        let mut c = Cinema {
            downloads: crate::studios::download::Downloads::default(),
            comp: Comp::default(),
            rel: None,
            projects: Vec::new(),
            project_rows: Vec::new(),
            selected: None,
            multi: Vec::new(),
            tab,
            light: crate::studios::light::LightTool::default(),
            keysel: None,
            ease_clip: None,
            align_to_selection: false,
            align_margin: 0.0,
            align_gap: 12.0,
            quick: QuickPreset::FadeIn,
            quick_dir: QuickDir::Below,
            quick_dur: 0.6,
            quick_step: 0.08,
            bpm: 120.0,
            beat_offset: 0.0,
            snap_beats: true,
            time: 0.0,
            playing: false,
            zoom: 1.0,
            pan: Vec2::ZERO,
            safe: false,
            ruler: true,
            workspace: Workspace::Inicial,
            tool: Tool::Select,
            snap: true,
            project_search: String::new(),
            effect_search: String::new(),
            right_tab: RightTab::Preview,
            bottom_tab: BottomTab::Timeline,
            new_name: String::new(),
            new_w: 1080,
            new_h: 1920,
            new_fps: 30.0,
            new_dur: 5.0,
            tl_start: 0.0,
            tl_span: 0.0,
            tl_scroll: 0.0,
            last_export: None,
            dirty: false,
            proxy: ProxyMode::Off,
            queue: RenderQueue::default(),
            presets: EffectLibrary::new(),
            preset_name: String::new(),
            curve_prop: ScalarProp::Opacity,
            curve_sel: None,
            curve_owner: None,
            state_root: None,
            prefs_dirty: false,
            queue_dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            undo_gesture: None,
            history: crate::studios::history::Feed::fresh(),
            leave: None,
            new_ask: false,
            discard: false,
            status: None,
            exported: false,
            worker: None,
            preview: None,
            preview_job: None,
            cache: RenderCache::default(),
            revision: 1,
            tick: Instant::now(),
            draw_start: None,
            error: None,
        };
        // A composition of study for layout screenshots: three layers, keys on
        // the playhead and a few markers, made through the same API a hand uses.
        if std::env::var("TECHNE_CINEMA_DEMO").is_ok() {
            c.demo();
        }
        // The exit dialog for the evidence screenshot, like the demo above.
        if std::env::var("TECHNE_CINEMA_LEAVE").is_ok() {
            c.dirty = true;
            c.leave = Some(Leave::Quit);
        }
        c
    }
}

impl Cinema {
    pub fn refresh(&mut self, root: &Path) {
        self.ensure_state_loaded(root);
        self.projects = Comp::list(root);
        self.project_rows = self
            .projects
            .iter()
            .take(400)
            .map(|rel| probe(root, rel))
            .collect();
    }

    /// Loads the queue and the preferences the first time the studio sees a
    /// vault (and again if the vault changed). Restoring the queue also
    /// resets a job that was left "rendering" so the pump resumes it.
    fn ensure_state_loaded(&mut self, root: &Path) {
        if self.state_root.as_deref() == Some(root) {
            return;
        }
        self.load_state(root);
    }

    pub fn load_state(&mut self, root: &Path) {
        let prefs = CinemaPrefs::load(root);
        self.proxy = prefs.proxy;
        self.presets = prefs.presets;
        self.queue = RenderQueue::load(root);
        self.state_root = Some(root.to_path_buf());
        self.prefs_dirty = false;
        self.queue_dirty = false;
        self.cache.clear();
        self.revision += 1;
        self.preview = None;
        self.preview_job = None;
    }

    /// Writes the preferences (proxy + presets) and the queue to the vault
    /// config.
    pub fn save_state(&mut self, root: &Path) {
        let prefs = CinemaPrefs {
            proxy: self.proxy,
            presets: self.presets.clone(),
        };
        let _ = prefs.save(root);
        let _ = self.queue.save(root);
        self.prefs_dirty = false;
        self.queue_dirty = false;
    }

    /// The automatic save of a studio switch or of the app closing. It
    /// respects an answered "descartar": the document is not written.
    pub fn save(&mut self, root: &Path) {
        if self.prefs_dirty || self.queue_dirty || self.state_root.is_some() {
            self.save_state(root);
        }
        if self.discard {
            return;
        }
        if !self.save_document(root) && self.dirty && self.error.is_none() {
            self.error = Some("não consegui salvar a composição.".into());
        }
    }

    /// Switches the preview/render proxy. Clears the preview so the next
    /// frame renders at the new scale.
    pub fn set_proxy(&mut self, mode: ProxyMode) {
        self.proxy = mode;
        self.cache.clear();
        self.revision += 1;
        self.preview = None;
        self.preview_job = None;
        self.prefs_dirty = true;
        self.status = Some(format!("qualidade: {}", mode.label()));
    }

    /// The scale the preview frame is rendered at (fit scale × proxy).
    pub fn preview_scale(&self) -> f32 {
        self.proxy.preview_scale(self.comp.width)
    }

    /// The explicit save (`⌘S`, `salvar` in the dialog): always writes, and
    /// clears a previous "descartar" choice.
    pub fn save_document(&mut self, root: &Path) -> bool {
        self.error = None;
        self.discard = false;
        let rel = self
            .rel
            .clone()
            .unwrap_or_else(|| Comp::rel(&self.comp.name));
        match self.comp.save(root, &rel) {
            Ok(()) => {
                self.rel = Some(rel);
                self.dirty = false;
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    fn clear_history(&mut self) {
        self.clear_undo();
        self.leave = None;
    }

    /// Empties the local stack and tells the unified history (new document,
    /// or the "limpar" button of the history panel).
    pub(crate) fn clear_undo(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.undo_gesture = None;
        self.history.clear();
    }

    /// One undo entry for a whole gesture. Called before the mutation, with
    /// the id of the widget (or the focused field) doing it.
    fn note_undo(&mut self, gesture: egui::Id) {
        if self.undo_gesture == Some(gesture) {
            return;
        }
        self.undo_gesture = Some(gesture);
        self.push_undo();
    }

    /// A discrete action (menu, button, shortcut): always its own step.
    fn push_undo(&mut self) {
        self.undo.push(self.comp.clone());
        if self.undo.len() > 32 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.history.push("editar composição");
    }

    /// The pointer came up (or the field lost focus): the next edit is a new
    /// undo step. Called once per frame, after the panels.
    fn settle_undo_gesture(&mut self, ctx: &egui::Context) {
        let Some(gesture) = self.undo_gesture else {
            return;
        };
        let down = ctx.input(|i| i.pointer.any_down());
        let focused = ctx.memory(|m| m.focused());
        if !down && focused != Some(gesture) {
            self.undo_gesture = None;
        }
    }

    fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.comp, previous));
        self.history.note_undo();
        self.after_history("desfeito.");
        true
    }

    pub(crate) fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.comp, next));
        if self.undo.len() > 32 {
            self.undo.remove(0);
        }
        self.history.note_redo();
        self.after_history("refeito.");
        true
    }

    fn after_history(&mut self, status: &str) {
        self.undo_gesture = None;
        let live: Vec<u64> = self.comp.layers.iter().map(|l| l.id).collect();
        self.multi.retain(|id| live.contains(id));
        if self.selected.map_or(true, |i| i >= self.comp.layers.len()) {
            self.selected = self.comp.layers.len().checked_sub(1);
        }
        if self.selected.is_none() && !self.comp.layers.is_empty() {
            self.selected = Some(self.comp.layers.len() - 1);
        }
        if self.multi.is_empty() {
            self.multi = self
                .selected
                .and_then(|i| self.comp.layers.get(i))
                .map(|l| vec![l.id])
                .unwrap_or_default();
        }
        self.keysel = None;
        self.cache.clear();
        self.revision += 1;
        self.preview = None;
        self.preview_job = None;
        self.playing = false;
        self.dirty = true;
        self.discard = false;
        self.status = Some(status.into());
    }

    fn unsaved(&self) -> bool {
        self.dirty && !self.discard
    }

    /// The answer to the exit dialog as a state machine, so a unit test can
    /// hold it: Cancel keeps everything, Save writes, Discard leaves the file
    /// alone and keeps the automatic save away.
    fn resolve_leave(&mut self, choice: LeaveChoice, root: &Path) -> LeaveDone {
        let Some(leave) = self.leave else {
            return LeaveDone::Stay;
        };
        match choice {
            LeaveChoice::Cancel => {
                self.leave = None;
                LeaveDone::Stay
            }
            LeaveChoice::Save => {
                if !self.save_document(root) {
                    // the dialog stays open, with the error in the status bar
                    return LeaveDone::Stay;
                }
                self.leave = None;
                LeaveDone::from_leave(leave)
            }
            LeaveChoice::Discard => {
                self.discard = true;
                self.dirty = false;
                self.leave = None;
                LeaveDone::from_leave(leave)
            }
        }
    }

    /// The small modal of the exit: `salvar / descartar / cancelar`.
    fn leave_dialog(&mut self, ctx: &egui::Context, p: Palette) -> Option<LeaveChoice> {
        let leave = self.leave?;
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("cinema-leave")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(
                RichText::new("salvar antes de sair?")
                    .font(crate::kit::bold(15.0))
                    .color(p.text),
            );
            ui.add_space(6.0);
            let name = if self.comp.name.trim().is_empty() {
                "a composição"
            } else {
                self.comp.name.as_str()
            };
            ui.label(
                RichText::new(format!(
                    "{name} tem alterações que ainda não foram para o disco."
                ))
                .size(11.5)
                .color(p.muted),
            );
            if let Some(rel) = &self.rel {
                ui.label(RichText::new(rel.as_str()).size(9.5).color(p.faint));
            }
            if let Some(e) = &self.error {
                ui.add_space(4.0);
                ui.label(RichText::new(e.as_str()).size(10.5).color(p.error));
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if crate::kit::primary(ui, "salvar", p).clicked() {
                    choice = Some(LeaveChoice::Save);
                }
                if crate::kit::quiet(ui, None, "descartar", p).clicked() {
                    choice = Some(LeaveChoice::Discard);
                }
                if crate::kit::quiet(ui, None, "cancelar", p).clicked() {
                    choice = Some(LeaveChoice::Cancel);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let door = match leave {
                        Leave::Home => "techne",
                        Leave::Notes => "notas",
                        Leave::Quit => "fechar",
                    };
                    ui.label(
                        RichText::new(format!("vai para {door} · esc cancela"))
                            .size(9.0)
                            .color(p.faint),
                    );
                });
            });
        });
        if choice.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(LeaveChoice::Cancel);
        }
        choice
    }

    pub fn open(&mut self, root: &Path, rel: &str) {
        self.error = None;
        let abs = root.join(rel);
        match std::fs::read_to_string(&abs) {
            Ok(text) => {
                if rel.to_lowercase().ends_with(".tcinema") {
                    let bytes = std::fs::read(&abs).unwrap_or_default();
                    match Package::from_bytes(&bytes).and_then(|p| {
                        serde_json::from_value::<Comp>(p.content).map_err(|e| e.to_string())
                    }) {
                        Ok(c) => {
                            self.comp = c;
                            self.rel = Some(Comp::rel(&self.comp.name));
                            self.dirty = true;
                            self.status = Some(format!("aberto de {rel}."));
                        }
                        Err(e) => {
                            self.error = Some(e);
                            return;
                        }
                    }
                } else if rel.to_lowercase().ends_with(".ecproj") {
                    match techne_core::compositor::from_ecproj(&text) {
                        Ok(mut c) => {
                            c.name = c.name.trim().to_string();
                            self.rel = Some(Comp::rel(&c.name));
                            self.comp = c;
                            self.dirty = true;
                            self.status = Some(format!(
                                "importado de {rel}; salve como composição do techne."
                            ));
                        }
                        Err(e) => {
                            self.error = Some(format!("não consegui importar o .ecproj: {e}"))
                        }
                    }
                } else {
                    match Comp::load(root, rel) {
                        Ok(c) => {
                            self.comp = c;
                            self.rel = Some(rel.to_string());
                            self.dirty = false;
                            self.status = None;
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                self.clear_history();
                self.discard = false;
                self.selected = self.comp.layers.last().map(|_| self.comp.layers.len() - 1);
                self.multi = self
                    .selected
                    .and_then(|i| self.comp.layers.get(i))
                    .map(|l| vec![l.id])
                    .unwrap_or_default();
                self.keysel = None;
                self.time = std::env::var("TECHNE_CINEMA_TIME")
                    .ok()
                    .and_then(|t| t.parse().ok())
                    .unwrap_or(0.0);
                self.playing = false;
                self.cache.clear();
                self.revision += 1;
                self.preview = None;
                self.preview_job = None;
                self.tl_start = 0.0;
                self.tl_span = 0.0;
                self.tl_scroll = 0.0;
                self.workspace = Workspace::Composicao;
                self.right_tab = RightTab::Properties;
            }
            Err(e) => self.error = Some(format!("{rel}: {e}")),
        }
    }

    pub fn create(
        &mut self,
        root: &Path,
        name: &str,
        width: u32,
        height: u32,
        fps: f64,
        duration: f64,
    ) {
        let name = if name.trim().is_empty() {
            "composição"
        } else {
            name.trim()
        };
        let mut c = Comp::new(
            name,
            width.clamp(16, 7680),
            height.clamp(16, 4320),
            fps.clamp(1.0, 120.0),
            duration.clamp(0.2, 3600.0),
        );
        // a compositor starts transparent: the checkerboard is the paper
        c.background = [0.0, 0.0, 0.0, 0.0];
        self.comp = c;
        self.clear_history();
        self.discard = false;
        self.rel = Some(Comp::rel(name));
        self.selected = None;
        self.multi.clear();
        self.keysel = None;
        self.time = 0.0;
        self.dirty = true;
        self.playing = false;
        self.cache.clear();
        self.revision += 1;
        self.preview = None;
        self.preview_job = None;
        self.tl_start = 0.0;
        self.tl_span = 0.0;
        self.tl_scroll = 0.0;
        self.workspace = Workspace::Composicao;
        self.right_tab = RightTab::Properties;
        self.bottom_tab = BottomTab::Timeline;
        self.save(root);
        self.refresh(root);
    }

    /// "nova composição" when there is unsaved work: asks first instead of
    /// throwing the open composition away.
    fn request_new_comp(&mut self) {
        if self.dirty && !self.discard {
            self.new_ask = true;
        } else {
            self.new_comp();
        }
    }

    /// The confirmation for "nova composição" over unsaved work. Returns true
    /// when the person chose to discard it and start fresh.
    fn new_comp_dialog(&mut self, ctx: &egui::Context, p: Palette) -> bool {
        if !self.new_ask {
            return false;
        }
        let mut choice: Option<bool> = None;
        egui::Modal::new(egui::Id::unique("cinema-new-comp")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(
                RichText::new("nova composição")
                    .font(crate::kit::bold(15.0))
                    .color(p.text),
            );
            ui.add_space(6.0);
            let name = if self.comp.name.trim().is_empty() {
                "a composição"
            } else {
                self.comp.name.as_str()
            };
            ui.label(
                RichText::new(format!(
                    "{name} tem alterações que ainda não foram para o disco."
                ))
                .size(11.5)
                .color(p.muted),
            );
            if let Some(e) = &self.error {
                ui.add_space(4.0);
                ui.label(RichText::new(e.as_str()).size(10.5).color(p.error));
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if crate::kit::primary(ui, "descartar e criar nova", p).clicked() {
                    choice = Some(true);
                }
                if crate::kit::quiet(ui, None, "cancelar", p).clicked() {
                    choice = Some(false);
                }
            });
        });
        if choice.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(false);
        }
        match choice {
            Some(true) => {
                self.new_ask = false;
                self.new_comp();
                true
            }
            Some(false) => {
                self.new_ask = false;
                false
            }
            None => false,
        }
    }

    fn new_comp(&mut self) {
        self.rel = None;
        self.comp = Comp::default();
        self.clear_history();
        self.discard = false;
        self.dirty = false;
        self.selected = None;
        self.multi.clear();
        self.keysel = None;
        self.time = 0.0;
        self.playing = false;
        self.preview = None;
        self.preview_job = None;
        self.error = None;
        self.status = None;
    }

    fn new_from_footage(&mut self, root: &Path) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "imagens e vídeos",
                &[
                    "png", "jpg", "jpeg", "webp", "gif", "mp4", "mov", "mkv", "webm", "m4v",
                ],
            )
            .pick_file()
        else {
            return;
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let video = matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "m4v");
        let (w, h) = if video {
            (1920, 1080)
        } else {
            image::image_dimensions(&path)
                .map(|(w, h)| (w, h))
                .unwrap_or((1080, 1920))
        };
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "footage".into());
        self.create(root, &name, w, h, 30.0, 5.0);
        let kind = if video {
            LayerKind::Video {
                path: path.to_string_lossy().into_owned(),
            }
        } else {
            LayerKind::Image {
                path: path.to_string_lossy().into_owned(),
            }
        };
        self.add_menu_layer(kind);
        self.save(root);
    }

    fn bump(&mut self) {
        self.revision += 1;
        self.dirty = true;
        self.discard = false;
    }

    /// The (revision, time) the viewer should be showing right now.
    fn preview_key(&self) -> Option<(u64, f64)> {
        self.rel.as_ref()?;
        let t = self.time.clamp(0.0, self.comp.duration);
        Some((self.revision, (t * 100.0).round() / 100.0))
    }

    /// Takes a finished preview frame, if there is one: a result whose key is
    /// still the current one becomes the shown texture; a stale one (the
    /// playhead or the document moved while it drew) is dropped, and the
    /// next `ensure_preview` asks for the frame the viewer is on now.
    /// The one exception is playback: the clock runs ahead of the worker, so
    /// a frame for the same document that lands one step behind the playhead
    /// is shown (it is the newest frame there is) instead of being thrown
    /// away — otherwise a render slower than a frame would freeze the viewer.
    fn poll_preview(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.preview_job else {
            return;
        };
        let got = match job.rx.try_recv() {
            Ok(res) => Some(res),
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        let (key, nearest) = (job.key, job.nearest);
        self.preview_job = None;
        let Some(Ok(img)) = got else {
            return;
        };
        let current = self.preview_key();
        let fresh = current == Some(key);
        let one_step_behind = self.playing && current.is_some_and(|(rev, _)| rev == key.0);
        if !fresh && !one_step_behind {
            return;
        }
        // proxy frames use nearest sampling: cheaper and honestly coarse
        let opts = if nearest {
            egui::TextureOptions::NEAREST
        } else {
            egui::TextureOptions::LINEAR
        };
        let tex = ctx.load_texture("cinema-frame", img, opts);
        self.preview = Some((key.0, key.1, tex));
        ctx.request_repaint();
    }

    /// Makes sure a preview frame is on its way for the current key. The
    /// render itself never runs on the UI thread: when the key changes and no
    /// job is in flight, the comp is cloned and `render` + the straight-alpha
    /// conversion run on a worker; while it draws, the previous texture stays
    /// on screen and no second job starts.
    fn ensure_preview(&mut self, ctx: &egui::Context, root: &Path) {
        self.poll_preview(ctx);
        if self.rel.is_none() {
            return;
        }
        let t = self.time.clamp(0.0, self.comp.duration);
        let key = (self.revision, (t * 100.0).round() / 100.0);
        if self
            .preview
            .as_ref()
            .is_some_and(|(r, tt, _)| *r == key.0 && (*tt - key.1).abs() < 1e-4)
        {
            return;
        }
        if self.preview_job.is_some() {
            // the worker wakes the UI when it answers; this keeps the viewer
            // moving even if the wake-up is missed
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        let comp = self.comp.clone();
        let root = root.to_path_buf();
        let scale = self.preview_scale();
        let nearest = self.proxy.nearest();
        let ctx2 = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.preview_job = Some(PreviewJob { key, nearest, rx });
        std::thread::spawn(move || {
            let mut cache = RenderCache::default();
            let res = match comp.render(&root, t, scale, &mut cache) {
                Some(p) => {
                    let (w, h) = (p.width() as usize, p.height() as usize);
                    let rgba = preview_rgba(p.data());
                    Ok(egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
                }
                None => Err("não consegui desenhar o quadro".to_string()),
            };
            let _ = tx.send(res);
            ctx2.request_repaint();
        });
    }

    /// True while the worker thread is rendering a job.
    fn busy(&self) -> bool {
        self.worker.is_some()
    }

    /// Adds the open composition to the render queue. The document is saved
    /// first so the worker renders what is on screen now.
    pub fn enqueue_current(&mut self) -> Option<u64> {
        let rel = self.rel.clone()?;
        if let Some(root) = self.state_root.clone() {
            if !self.save_document(&root) {
                return None;
            }
        }
        let out_rel = Comp::export_rel(&rel);
        let id = self.queue.enqueue(&self.comp, &rel, &out_rel, self.proxy);
        self.queue_dirty = true;
        self.status = Some(format!("{} entrou na fila (#{id}).", self.comp.name));
        Some(id)
    }

    /// Starts the next queued job when the worker is free. A job left in
    /// `Running` (restored from disk, though `load` already requeues it) is
    /// put back in the queue first.
    fn pump_queue(&mut self, root: &Path) {
        if self.worker.is_some() {
            return;
        }
        if self.queue.running().is_some() {
            self.queue.requeue_interrupted();
            self.queue_dirty = true;
        }
        let Some(job) = self.queue.next_queued().cloned() else {
            if self.queue_dirty {
                let _ = self.queue.save(root);
                self.queue_dirty = false;
            }
            return;
        };
        if !self.queue.start(job.id) {
            return;
        }
        let (dw, dh) = job.dims();
        self.status = Some(format!(
            "renderizando {} · {}×{} · {}",
            job.name,
            dw,
            dh,
            job.proxy.label()
        ));
        self.error = None;
        let root2 = root.to_path_buf();
        let (tx, rx) = mpsc::channel();
        self.worker = Some(Worker { id: job.id, rx });
        let queued = self.queue.clone();
        let _ = queued.save(root);
        self.queue_dirty = false;
        std::thread::spawn(move || {
            let out = root2.join(&job.output);
            let res = load_comp_for(&root2, &job.comp).and_then(|comp| {
                comp.export_scaled(&root2, &out, job.proxy.scale(), &mut |p| {
                    let _ = tx.send(JobEvent::Progress(p));
                })
            });
            let _ = tx.send(JobEvent::Done(res));
        });
    }

    fn poll_export(&mut self, root: &Path) {
        let Some(worker_id) = self.worker.as_ref().map(|w| w.id) else {
            return;
        };
        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(w) = &self.worker {
            loop {
                match w.rx.try_recv() {
                    Ok(ev) => events.push(ev),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        let mut progress_changed = false;
        let mut finished = false;
        for ev in events {
            match ev {
                JobEvent::Progress(p) => {
                    let rounded = (p * 100.0).round() / 100.0;
                    let due = self
                        .queue
                        .get(worker_id)
                        .is_some_and(|j| (j.progress - rounded).abs() >= 0.04);
                    if due && self.queue.set_progress(worker_id, rounded) {
                        progress_changed = true;
                    }
                }
                JobEvent::Done(res) => {
                    finished = true;
                    match res {
                        Ok(path) => {
                            self.queue.mark_done(worker_id);
                            self.last_export = Some(path.display().to_string());
                            self.status = Some(format!("filme exportado: {}", path.display()));
                            self.exported = true;
                            self.queue_dirty = true;
                        }
                        Err(e) => {
                            self.queue.mark_failed(worker_id, &e);
                            self.error = Some(e);
                            self.queue_dirty = true;
                        }
                    }
                }
            }
        }
        if finished || disconnected {
            if disconnected && !finished {
                if self.queue.get(worker_id).is_some() {
                    self.queue
                        .mark_failed(worker_id, "a exportação terminou sem resposta.");
                    self.error = Some("a exportação terminou sem resposta.".into());
                    self.queue_dirty = true;
                }
            }
            self.worker = None;
            let _ = self.queue.save(root);
            self.queue_dirty = false;
            if self.exported && self.error.is_none() {
                self.refresh(root);
            }
            self.pump_queue(root);
        } else if progress_changed {
            let _ = self.queue.save(root);
            self.queue_dirty = false;
        }
    }

    /// "exportar MP4": queues the open composition and lets the pump start
    /// it as soon as the worker is free.
    fn request_export(&mut self, root: &Path) {
        self.error = None;
        let _ = self.save_document(root);
        if self.enqueue_current().is_some() {
            let _ = self.queue.save(root);
            self.queue_dirty = false;
            self.pump_queue(root);
        }
    }

    fn save_native(&mut self, root: &Path) {
        self.error = None;
        self.discard = false;
        let content = serde_json::to_value(&self.comp).unwrap_or_default();
        let mut pkg = Package::new(Kind::Cinema, &self.comp.name, content);
        if let Some(rel) = &self.rel {
            pkg = pkg.with_source(rel);
        }
        let rel = format!(
            "Filmes/{}.tcinema",
            techne_core::techne::slug(&self.comp.name)
        );
        match pkg.save(&root.join(&rel)) {
            Ok(()) => {
                self.rel = Some(Comp::rel(&self.comp.name));
                self.status = Some(format!("salvo em {rel}"));
                self.dirty = false;
                self.refresh(root);
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn open_native(&mut self, root: &Path) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("techne cinema", &["tcinema"])
            .pick_file()
        {
            let rel = path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| path.to_string_lossy().into_owned());
            self.open(root, &rel);
        }
    }

    fn import_ecproj(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("EffectCraft", &["ecproj"])
            .pick_file()
        {
            if let Ok(text) = std::fs::read_to_string(&path) {
                match techne_core::compositor::from_ecproj(&text) {
                    Ok(c) => {
                        self.comp = c;
                        self.clear_history();
                        self.discard = false;
                        self.rel = Some(Comp::rel(&self.comp.name));
                        self.selected = self.comp.layers.len().checked_sub(1);
                        self.multi = self
                            .comp
                            .layers
                            .last()
                            .map(|l| vec![l.id])
                            .unwrap_or_default();
                        self.keysel = None;
                        self.time = 0.0;
                        self.dirty = true;
                        self.cache.clear();
                        self.revision += 1;
                        self.preview = None;
                        self.preview_job = None;
                        self.tl_start = 0.0;
                        self.tl_span = 0.0;
                        self.status = Some(format!("importado de {}", path.display()));
                    }
                    Err(e) => self.error = Some(e),
                }
            }
        }
    }

    fn export_ecproj(&mut self, root: &Path) {
        let rel = format!(
            "Filmes/{}.ecproj",
            techne_core::techne::slug(&self.comp.name)
        );
        let bytes = serde_json::to_vec_pretty(&self.comp.to_ecproj()).unwrap_or_default();
        match techne_core::vault::write_atomic_bytes(&root.join(&rel), &bytes) {
            Ok(()) => self.status = Some(format!("EffectCraft: {rel}")),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn add_menu_layer(&mut self, kind: LayerKind) {
        self.push_undo();
        if self.rel.is_none() {
            self.rel = Some(Comp::rel(&self.comp.name));
            self.workspace = Workspace::Composicao;
            self.right_tab = RightTab::Properties;
        }
        let i = self.comp.add(kind);
        if let Some(l) = self.comp.layers.get_mut(i) {
            l.transform.position =
                Animated::new([self.comp.width as f32 / 2.0, self.comp.height as f32 / 2.0]);
            l.name = format!(
                "{} {}",
                l.kind.as_ref().map(LayerKind::label).unwrap_or("camada"),
                i + 1
            );
        }
        self.selected = Some(i);
        self.multi = self
            .comp
            .layers
            .get(i)
            .map(|l| vec![l.id])
            .unwrap_or_default();
        self.keysel = None;
        self.bump();
    }

    fn add_text_at(&mut self, pos: [f32; 2]) {
        self.push_undo();
        let i = self.comp.add(LayerKind::Text {
            text: TextSpec {
                text: "texto".into(),
                ..Default::default()
            },
        });
        if let Some(l) = self.comp.layers.get_mut(i) {
            l.transform.position = Animated::new(pos);
            l.name = "texto".into();
        }
        self.selected = Some(i);
        self.multi = self
            .comp
            .layers
            .get(i)
            .map(|l| vec![l.id])
            .unwrap_or_default();
        self.keysel = None;
        self.bump();
    }

    fn add_shape_at(&mut self, kind: ShapeKind, center: [f32; 2]) {
        self.push_undo();
        let fill = [0.36, 0.58, 0.69, 1.0];
        let i = self.comp.add(LayerKind::Shape {
            shape: ShapeSpec {
                kind,
                fill,
                ..Default::default()
            },
        });
        if let Some(l) = self.comp.layers.get_mut(i) {
            l.transform.position = Animated::new(center);
            l.name = "forma".into();
        }
        self.selected = Some(i);
        self.multi = self
            .comp
            .layers
            .get(i)
            .map(|l| vec![l.id])
            .unwrap_or_default();
        self.keysel = None;
        self.bump();
    }

    fn duplicate_layer(&mut self) {
        let Some(i) = self.selected else { return };
        let Some(l) = self.comp.layers.get(i).cloned() else {
            return;
        };
        self.push_undo();
        let mut l = l;
        l.id = self.comp.next_id.max(1);
        self.comp.next_id = l.id + 1;
        l.name = format!("{} cópia", l.name);
        self.comp.layers.insert(i + 1, l);
        self.selected = Some(i + 1);
        self.multi = self
            .comp
            .layers
            .get(i + 1)
            .map(|l| vec![l.id])
            .unwrap_or_default();
        self.bump();
    }

    fn delete_selected(&mut self) {
        let Some(i) = self.selected else { return };
        if i >= self.comp.layers.len() {
            return;
        }
        self.push_undo();
        let id = self.comp.layers[i].id;
        self.comp.layers.remove(i);
        self.multi.retain(|x| *x != id);
        self.selected = if self.comp.layers.is_empty() {
            None
        } else {
            Some(i.min(self.comp.layers.len() - 1))
        };
        self.keysel = None;
        self.sync_multi();
        self.bump();
    }

    fn move_layer(&mut self, up: bool) {
        let Some(i) = self.selected else { return };
        let j = if up { i + 1 } else { i.saturating_sub(1) };
        if up && i + 1 < self.comp.layers.len() {
            self.push_undo();
            self.comp.layers.swap(i, j);
            self.selected = Some(j);
            self.bump();
        } else if !up && i > 0 {
            self.push_undo();
            self.comp.layers.swap(i, j);
            self.selected = Some(j);
            self.bump();
        }
    }

    fn mark_in(&mut self) {
        let Some(i) = self.selected else { return };
        if i >= self.comp.layers.len() {
            return;
        }
        self.push_undo();
        let Some(l) = self.comp.layers.get_mut(i) else {
            return;
        };
        let local = (self.time - l.start).max(0.0);
        l.in_point = local;
        if l.out_point > 0.0 && l.out_point <= local {
            l.out_point = local + 0.05;
        }
        self.bump();
    }

    fn mark_out(&mut self) {
        let Some(i) = self.selected else { return };
        if i >= self.comp.layers.len() {
            return;
        }
        self.push_undo();
        let Some(l) = self.comp.layers.get_mut(i) else {
            return;
        };
        let local = (self.time - l.start).max(0.0);
        l.out_point = local.max(l.in_point + 0.05);
        self.bump();
    }

    fn step_frames(&mut self, frames: i32) {
        let step = 1.0 / self.comp.fps.max(1.0);
        self.time = (self.time + frames as f64 * step).clamp(0.0, self.comp.duration);
        self.playing = false;
    }

    fn apply_effect(&mut self, effect: Effect) {
        if let Some(i) = self.selected.filter(|i| *i < self.comp.layers.len()) {
            self.push_undo();
            if let Some(l) = self.comp.layers.get_mut(i) {
                l.effects.push(effect);
                self.bump();
            }
        }
    }

    /// The rows the align and quick panels act on: the command-click set, or
    /// the inspector's layer when nothing was toggled.
    fn selection(&self) -> Vec<usize> {
        let mut out: Vec<usize> = self
            .comp
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| self.multi.contains(&l.id))
            .map(|(i, _)| i)
            .collect();
        if out.is_empty() {
            if let Some(i) = self.selected.filter(|i| *i < self.comp.layers.len()) {
                out.push(i);
            }
        }
        out.sort_unstable();
        out
    }

    fn sync_multi(&mut self) {
        let live: Vec<u64> = self.comp.layers.iter().map(|l| l.id).collect();
        self.multi.retain(|id| live.contains(id));
        if self.multi.is_empty() {
            if let Some(l) = self.selected.and_then(|i| self.comp.layers.get(i)) {
                self.multi.push(l.id);
            }
        }
        if let Some(k) = self.keysel {
            let ok = self
                .comp
                .layers
                .iter()
                .find(|l| l.id == k.layer)
                .is_some_and(|l| k.index < k.prop.len_of(l));
            if !ok {
                self.keysel = None;
            }
        }
    }

    /// Where a layer's content sits on screen; the align panel's unit.
    fn bounds_of(&self, i: usize, root: &Path) -> Option<Bounds> {
        self.comp
            .layers
            .get(i)
            .map(|l| self.comp.layer_bounds(l, self.time, root))
    }

    fn target_bounds(&self, root: &Path, idxs: &[usize]) -> Bounds {
        let m = self.align_margin.max(0.0);
        let whole = || {
            Bounds::new(
                self.comp.width as f32 / 2.0,
                self.comp.height as f32 / 2.0,
                (self.comp.width as f32 - m * 2.0).max(1.0),
                (self.comp.height as f32 - m * 2.0).max(1.0),
            )
        };
        if self.align_to_selection && idxs.len() > 1 {
            let mut min_x = f32::INFINITY;
            let mut min_y = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for &i in idxs {
                if let Some(b) = self
                    .bounds_of(i, root)
                    .filter(|b| b.w > 0.001 && b.h > 0.001)
                {
                    min_x = min_x.min(b.left());
                    min_y = min_y.min(b.top());
                    max_x = max_x.max(b.right());
                    max_y = max_y.max(b.bottom());
                }
            }
            if min_x.is_finite() && min_y.is_finite() {
                return Bounds::new(
                    (min_x + max_x) / 2.0,
                    (min_y + max_y) / 2.0,
                    (max_x - min_x).max(0.0),
                    (max_y - min_y).max(0.0),
                );
            }
        }
        whole()
    }

    fn align(&mut self, edge: AlignEdge, root: &Path) {
        let idxs = self.selection();
        if idxs.is_empty() {
            return;
        }
        self.push_undo();
        let target = self.target_bounds(root, &idxs);
        for &i in &idxs {
            let b = self
                .comp
                .layer_bounds(&self.comp.layers[i], self.time, root);
            let new_c = techne_core::motion::aligned_center(edge, target, [b.w, b.h]);
            let local = self.comp.layers[i].local(self.time);
            let pos = self.comp.layers[i].transform.position.at(local);
            set_vec2_at(
                &mut self.comp.layers[i].transform.position,
                local,
                [pos[0] + new_c[0] - b.cx, pos[1] + new_c[1] - b.cy],
            );
        }
        self.bump();
    }

    fn distribute_axis(&mut self, horizontal: bool, use_gap: bool, root: &Path) {
        let idxs = self.selection();
        if idxs.len() < 2 {
            return;
        }
        let bounds: Vec<Bounds> = idxs
            .iter()
            .filter_map(|&i| self.bounds_of(i, root))
            .collect();
        if bounds.len() != idxs.len() {
            return;
        }
        self.push_undo();
        let mut centers: Vec<f32> = bounds
            .iter()
            .map(|b| if horizontal { b.cx } else { b.cy })
            .collect();
        let sizes: Vec<f32> = bounds
            .iter()
            .map(|b| if horizontal { b.w } else { b.h })
            .collect();
        if use_gap {
            techne_core::motion::spread(&mut centers, &sizes, self.align_gap);
        } else {
            techne_core::motion::distribute(&mut centers, &sizes);
        }
        for (n, &i) in idxs.iter().enumerate() {
            let b = bounds[n];
            let local = self.comp.layers[i].local(self.time);
            let pos = self.comp.layers[i].transform.position.at(local);
            let mut v = pos;
            if horizontal {
                v[0] += centers[n] - b.cx;
            } else {
                v[1] += centers[n] - b.cy;
            }
            set_vec2_at(&mut self.comp.layers[i].transform.position, local, v);
        }
        self.bump();
    }

    fn stack(&mut self, horizontal: bool, root: &Path) {
        let idxs = self.selection();
        if idxs.len() < 2 {
            return;
        }
        let bounds: Vec<Bounds> = idxs
            .iter()
            .map(|&i| {
                self.comp
                    .layer_bounds(&self.comp.layers[i], self.time, root)
            })
            .collect();
        self.push_undo();
        let mut order: Vec<usize> = (0..idxs.len()).collect();
        order.sort_by(|&a, &b| {
            let (x, y) = if horizontal {
                (bounds[a].cx, bounds[b].cx)
            } else {
                (bounds[a].cy, bounds[b].cy)
            };
            x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut cursor = order
            .iter()
            .map(|&n| {
                if horizontal {
                    bounds[n].left()
                } else {
                    bounds[n].top()
                }
            })
            .fold(f32::INFINITY, f32::min);
        let cross = if horizontal {
            bounds[order[0]].cy
        } else {
            bounds[order[0]].cx
        };
        for n in order {
            let b = bounds[n];
            let size = if horizontal { b.w } else { b.h };
            let along = cursor + size / 2.0;
            cursor += size + self.align_gap;
            let new_center = if horizontal {
                [along, cross]
            } else {
                [cross, along]
            };
            let local = self.comp.layers[idxs[n]].local(self.time);
            let pos = self.comp.layers[idxs[n]].transform.position.at(local);
            set_vec2_at(
                &mut self.comp.layers[idxs[n]].transform.position,
                local,
                [pos[0] + new_center[0] - b.cx, pos[1] + new_center[1] - b.cy],
            );
        }
        self.bump();
    }

    fn match_size(&mut self, root: &Path) {
        let idxs = self.selection();
        if idxs.len() < 2 {
            return;
        }
        self.push_undo();
        let ref_size = {
            let r = &self.comp.layers[idxs[0]];
            let content = self.comp.content_size(r, root);
            let s = r.transform.scale.at(r.local(self.time));
            [
                content[0] * s[0].abs() / 100.0,
                content[1] * s[1].abs() / 100.0,
            ]
        };
        for &i in &idxs[1..] {
            let own = self.comp.content_size(&self.comp.layers[i], root);
            if own[0] <= 0.1 || own[1] <= 0.1 {
                continue;
            }
            let local = self.comp.layers[i].local(self.time);
            let scale = [ref_size[0] / own[0] * 100.0, ref_size[1] / own[1] * 100.0];
            set_vec2_at(&mut self.comp.layers[i].transform.scale, local, scale);
        }
        self.bump();
    }

    fn flip(&mut self, horizontal: bool) {
        let idxs = self.selection();
        if idxs.is_empty() {
            return;
        }
        self.push_undo();
        for &i in &idxs {
            let local = self.comp.layers[i].local(self.time);
            let mut s = self.comp.layers[i].transform.scale.at(local);
            if horizontal {
                s[0] = -s[0];
            } else {
                s[1] = -s[1];
            }
            set_vec2_at(&mut self.comp.layers[i].transform.scale, local, s);
        }
        self.bump();
    }

    /// BeatIt: fill the ruler with the beats of a tempo grid. The markers
    /// are guides, not keys — the snap in the ruler uses them.
    fn make_beats(&mut self) {
        self.push_undo();
        let bpm = self.bpm.clamp(20.0, 300.0) as f64;
        let step = 60.0 / bpm;
        let mut t = self.beat_offset.max(0.0);
        let mut out = Vec::new();
        while t <= self.comp.duration + 1e-6 && out.len() < 4096 {
            out.push(t);
            t += step;
        }
        self.comp.markers = out;
        self.bump();
    }

    fn apply_quick(&mut self) {
        let idxs = self.selection();
        if idxs.is_empty() {
            return;
        }
        self.push_undo();
        let dur = self.quick_dur.clamp(0.05, 30.0) as f64;
        let dir = self.quick_dir;
        let amount = (self.comp.width.min(self.comp.height) as f32 * 0.12).max(48.0);
        let base_start = idxs
            .first()
            .map(|i| self.comp.layers[*i].start)
            .unwrap_or(0.0);
        for (n, &i) in idxs.iter().enumerate() {
            let layer = &mut self.comp.layers[i];
            let base_op = layer.opacity.at(0.0);
            let base_pos = layer.transform.position.at(0.0);
            let base_scale = layer.transform.scale.at(0.0);
            let base_rot = layer.transform.rotation.at(0.0);
            match self.quick {
                QuickPreset::FadeIn => {
                    key_with_ease(
                        &mut layer.opacity,
                        0.0,
                        0.0,
                        Interp::EaseOut,
                        EaseCurve::EASE_OUT,
                    );
                    key_with_ease(
                        &mut layer.opacity,
                        dur,
                        base_op,
                        Interp::EaseInOut,
                        EaseCurve::EASE_OUT,
                    );
                }
                QuickPreset::FadeOut => {
                    let local_end = if layer.out_point > 0.0 {
                        layer.out_point
                    } else {
                        self.comp.duration - layer.start
                    };
                    let t = (local_end - dur).max(0.0);
                    key_with_ease(
                        &mut layer.opacity,
                        t,
                        base_op,
                        Interp::EaseIn,
                        EaseCurve::EASE_IN,
                    );
                    key_with_ease(
                        &mut layer.opacity,
                        t + dur,
                        0.0,
                        Interp::EaseInOut,
                        EaseCurve::EASE_IN,
                    );
                }
                QuickPreset::Pop => {
                    key_with_ease(
                        &mut layer.opacity,
                        0.0,
                        0.0,
                        Interp::EaseOut,
                        EaseCurve::EASE_OUT,
                    );
                    key_with_ease(
                        &mut layer.opacity,
                        dur,
                        base_op,
                        Interp::EaseInOut,
                        EaseCurve::EASE_OUT,
                    );
                    key_with_ease(
                        &mut layer.transform.scale,
                        0.0,
                        [base_scale[0] * 0.4, base_scale[1] * 0.4],
                        Interp::EaseOut,
                        EaseCurve::BACK_OUT,
                    );
                    key_with_ease(
                        &mut layer.transform.scale,
                        dur,
                        base_scale,
                        Interp::EaseInOut,
                        EaseCurve::BACK_OUT,
                    );
                }
                QuickPreset::Slide => {
                    let off = match dir {
                        QuickDir::Below => [0.0, amount],
                        QuickDir::Above => [0.0, -amount],
                        QuickDir::Left => [-amount, 0.0],
                        QuickDir::Right => [amount, 0.0],
                    };
                    key_with_ease(
                        &mut layer.opacity,
                        0.0,
                        0.0,
                        Interp::EaseOut,
                        EaseCurve::EASE_OUT,
                    );
                    key_with_ease(
                        &mut layer.opacity,
                        dur,
                        base_op,
                        Interp::EaseInOut,
                        EaseCurve::EASE_OUT,
                    );
                    key_with_ease(
                        &mut layer.transform.position,
                        0.0,
                        [base_pos[0] + off[0], base_pos[1] + off[1]],
                        Interp::EaseOut,
                        EaseCurve::BACK_OUT,
                    );
                    key_with_ease(
                        &mut layer.transform.position,
                        dur,
                        base_pos,
                        Interp::EaseInOut,
                        EaseCurve::BACK_OUT,
                    );
                }
                QuickPreset::Spin => {
                    key_with_ease(
                        &mut layer.opacity,
                        0.0,
                        0.0,
                        Interp::EaseOut,
                        EaseCurve::EASE_OUT,
                    );
                    key_with_ease(
                        &mut layer.opacity,
                        dur,
                        base_op,
                        Interp::EaseInOut,
                        EaseCurve::EASE_OUT,
                    );
                    key_with_ease(
                        &mut layer.transform.rotation,
                        0.0,
                        base_rot - 90.0,
                        Interp::EaseOut,
                        EaseCurve::BACK_OUT,
                    );
                    key_with_ease(
                        &mut layer.transform.rotation,
                        dur,
                        base_rot,
                        Interp::EaseInOut,
                        EaseCurve::BACK_OUT,
                    );
                }
                QuickPreset::Drop => {
                    key_with_ease(
                        &mut layer.opacity,
                        0.0,
                        0.0,
                        Interp::EaseOut,
                        EaseCurve::EASE_OUT,
                    );
                    key_with_ease(
                        &mut layer.opacity,
                        dur,
                        base_op,
                        Interp::EaseInOut,
                        EaseCurve::EASE_OUT,
                    );
                    key_with_ease(
                        &mut layer.transform.position,
                        0.0,
                        [base_pos[0], base_pos[1] - amount * 1.6],
                        Interp::EaseOut,
                        EaseCurve::BounceOut,
                    );
                    key_with_ease(
                        &mut layer.transform.position,
                        dur,
                        base_pos,
                        Interp::EaseInOut,
                        EaseCurve::BounceOut,
                    );
                }
                QuickPreset::Stagger => {
                    layer.start = base_start + n as f64 * self.quick_step as f64;
                }
                QuickPreset::Clear => {
                    layer.opacity.keys.clear();
                    layer.transform.position.keys.clear();
                    layer.transform.scale.keys.clear();
                    layer.transform.rotation.keys.clear();
                }
            }
        }
        self.bump();
    }

    fn keys(&self, i: usize) -> Vec<f64> {
        let Some(l) = self.comp.layers.get(i) else {
            return Vec::new();
        };
        let mut k = Vec::new();
        for a in [&l.transform.position.keys, &l.transform.scale.keys] {
            k.extend(a.iter().map(|x| x.time));
        }
        k.extend(l.transform.rotation.keys.iter().map(|x| x.time));
        k.extend(l.opacity.keys.iter().map(|x| x.time));
        k.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        k.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        k
    }

    fn set_workspace(&mut self, w: Workspace) {
        self.workspace = w;
        match w {
            Workspace::Inicial => {
                self.right_tab = RightTab::Preview;
                self.bottom_tab = BottomTab::Timeline;
            }
            Workspace::Composicao => {
                self.right_tab = RightTab::Properties;
                self.bottom_tab = BottomTab::Timeline;
                self.tab = Tab::Layer;
            }
            Workspace::Animacao => {
                self.right_tab = RightTab::Properties;
                self.bottom_tab = BottomTab::Timeline;
                self.tab = Tab::Curve;
                let total = self.comp.duration.max(0.1);
                if self.tl_span <= 0.0 {
                    self.tl_span = (total / 2.0).max(0.2);
                    self.tl_start = (self.time - self.tl_span / 2.0)
                        .clamp(0.0, (total - self.tl_span).max(0.0));
                }
            }
            Workspace::Render => {
                self.right_tab = RightTab::Preview;
                self.bottom_tab = BottomTab::Queue;
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context, root: &Path) {
        if ctx.egui_wants_keyboard_input() || ctx.any_popup_open() || self.rel.is_none() {
            return;
        }
        let mut toggle = false;
        let mut frames = 0;
        let mut home = false;
        let mut end = false;
        let mut delete = false;
        let mut duplicate = false;
        let mut mark_in = false;
        let mut mark_out = false;
        let mut save = false;
        let mut undo = false;
        let mut redo = false;
        ctx.input_mut(|i| {
            if i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            ) {
                redo = true;
            } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z) {
                undo = true;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Space) {
                toggle = true;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                frames -= 1;
            }
            if i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowLeft) {
                frames -= 10;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                frames += 1;
            }
            if i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowRight) {
                frames += 10;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Home) {
                home = true;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::End) {
                end = true;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
            {
                delete = true;
            }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::D) {
                duplicate = true;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::I) {
                mark_in = true;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::O) {
                mark_out = true;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::S) {
                save = true;
            }
        });
        if toggle {
            self.playing = !self.playing;
            self.tick = Instant::now();
        }
        if frames != 0 {
            self.step_frames(frames);
        }
        if home {
            self.time = 0.0;
            self.playing = false;
        }
        if end {
            self.time = self.comp.duration;
            self.playing = false;
        }
        if delete {
            self.delete_selected();
        }
        if duplicate {
            self.duplicate_layer();
        }
        if mark_in {
            self.mark_in();
        }
        if mark_out {
            self.mark_out();
        }
        if save {
            if self.save_document(root) {
                self.status = Some("composição salva.".into());
            }
        }
        if undo {
            self.undo();
        }
        if redo {
            self.redo();
        }
    }

    fn demo(&mut self) {
        let mut c = Comp::new("estudo de cinema", 1920, 1080, 30.0, 6.0);
        c.background = [0.09, 0.10, 0.12, 1.0];
        let plane = c.add(LayerKind::Shape {
            shape: ShapeSpec {
                kind: ShapeKind::Rect {
                    w: 980.0,
                    h: 540.0,
                    round: 18.0,
                },
                fill: [0.36, 0.58, 0.69, 1.0],
                ..Default::default()
            },
        });
        c.layers[plane].name = "plano azul".into();
        c.layers[plane].transform.position = Animated::new([960.0, 540.0]);
        c.layers[plane]
            .transform
            .position
            .set(0.0, [760.0, 540.0], Interp::EaseInOut);
        c.layers[plane]
            .transform
            .position
            .set(2.0, [960.0, 540.0], Interp::EaseInOut);
        c.layers[plane].opacity.set(0.0, 0.0, Interp::EaseInOut);
        c.layers[plane].opacity.set(0.8, 100.0, Interp::EaseInOut);

        let title = c.add(LayerKind::Text {
            text: TextSpec {
                text: "cinema".into(),
                size: 220.0,
                fill: [0.96, 0.94, 0.89, 1.0],
                ..Default::default()
            },
        });
        c.layers[title].name = "título".into();
        c.layers[title].transform.position = Animated::new([960.0, 520.0]);
        c.layers[title].opacity.set(0.4, 0.0, Interp::EaseInOut);
        c.layers[title].opacity.set(1.2, 100.0, Interp::EaseInOut);
        c.layers[title]
            .transform
            .scale
            .set(0.4, [72.0, 72.0], Interp::EaseInOut);
        c.layers[title]
            .transform
            .scale
            .set(1.2, [100.0, 100.0], Interp::EaseInOut);

        let line = c.add(LayerKind::Shape {
            shape: ShapeSpec {
                kind: ShapeKind::Rect {
                    w: 1080.0,
                    h: 10.0,
                    round: 5.0,
                },
                fill: [0.96, 0.94, 0.89, 0.9],
                ..Default::default()
            },
        });
        c.layers[line].name = "linha".into();
        c.layers[line].transform.position = Animated::new([960.0, 760.0]);
        c.layers[line]
            .transform
            .scale
            .set(0.0, [0.0, 100.0], Interp::EaseInOut);
        c.layers[line]
            .transform
            .scale
            .set(1.6, [100.0, 100.0], Interp::EaseInOut);

        c.markers = vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        self.comp = c;
        self.rel = Some(Comp::rel("estudo de cinema"));
        self.selected = Some(title);
        self.multi = vec![self.comp.layers[title].id];
        self.time = std::env::var("TECHNE_CINEMA_TIME")
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or(1.35);
        self.workspace = Workspace::Composicao;
        self.right_tab = RightTab::Properties;
        self.bottom_tab = BottomTab::Timeline;
        self.tab = Tab::Layer;
        self.dirty = true;
        self.status = Some("composição de estudo".into());
    }
}

fn probe(root: &Path, rel: &str) -> ProjectRow {
    let low = rel.to_lowercase();
    let file = rel.rsplit('/').next().unwrap_or(rel);
    let (kind, comp) = if low.ends_with(".tcinema") {
        (
            "tcinema",
            std::fs::read(root.join(rel))
                .ok()
                .and_then(|b| Package::from_bytes(&b).ok())
                .and_then(|p| serde_json::from_value::<Comp>(p.content).ok()),
        )
    } else if low.ends_with(".ecproj") {
        (
            "ecproj",
            std::fs::read_to_string(root.join(rel))
                .ok()
                .and_then(|t| techne_core::compositor::from_ecproj(&t).ok()),
        )
    } else {
        ("comp", Comp::load(root, rel).ok())
    };
    let (width, height, duration) = comp
        .map(|c| (c.width, c.height, c.duration))
        .unwrap_or((0, 0, 0.0));
    let name = file
        .trim_end_matches(".comp.json")
        .trim_end_matches(".tcinema")
        .trim_end_matches(".ecproj")
        .to_string();
    ProjectRow {
        rel: rel.to_string(),
        name,
        kind,
        width,
        height,
        duration,
    }
}

fn set_vec2_at(a: &mut Animated<[f32; 2]>, local: f64, v: [f32; 2]) {
    if a.animated() {
        a.set(local, v, Interp::EaseInOut);
    } else {
        a.value = v;
    }
}

fn key_with_ease<T: Copy + Interpolate>(
    a: &mut Animated<T>,
    t: f64,
    v: T,
    interp: Interp,
    ease: EaseCurve,
) {
    a.set(t, v, interp);
    if let Some(k) = a.keys.iter_mut().find(|k| (k.time - t).abs() < 1e-6) {
        k.ease = Some(ease);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Layer,
    Curve,
    Align,
    Quick,
    /// A motion-design light: the sprite rim-light tool, applied as a layer
    /// effect. It lives here because a light is a look, not a drawing.
    Light,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Layer, Tab::Curve, Tab::Align, Tab::Quick, Tab::Light];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Layer => "camada",
            Tab::Curve => "curva",
            Tab::Align => "alinhar",
            Tab::Quick => "rápido",
            Tab::Light => "luz",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workspace {
    Inicial,
    Composicao,
    Animacao,
    Render,
}

impl Workspace {
    pub const ALL: [Workspace; 4] = [
        Workspace::Inicial,
        Workspace::Composicao,
        Workspace::Animacao,
        Workspace::Render,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Workspace::Inicial => "inicial",
            Workspace::Composicao => "composição",
            Workspace::Animacao => "animação",
            Workspace::Render => "render",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Hand,
    Zoom,
    Rect,
    Ellipse,
    Pen,
    Text,
}

impl Tool {
    pub const ALL: [Tool; 7] = [
        Tool::Select,
        Tool::Hand,
        Tool::Zoom,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Pen,
        Tool::Text,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "seleção",
            Tool::Hand => "mão",
            Tool::Zoom => "zoom",
            Tool::Rect => "retângulo",
            Tool::Ellipse => "elipse",
            Tool::Pen => "caneta",
            Tool::Text => "texto",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Tool::Select => crate::icons::MOUSE_POINTER_2,
            Tool::Hand => crate::icons::HAND,
            Tool::Zoom => crate::icons::ZOOM_IN,
            Tool::Rect => crate::icons::SQUARE,
            Tool::Ellipse => crate::icons::CIRCLE,
            Tool::Pen => crate::icons::PEN_TOOL,
            Tool::Text => crate::icons::TYPE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightTab {
    Preview,
    Properties,
}

impl RightTab {
    pub const ALL: [RightTab; 2] = [RightTab::Preview, RightTab::Properties];
    pub fn label(self) -> &'static str {
        match self {
            RightTab::Preview => "prévia",
            RightTab::Properties => "propriedades",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BottomTab {
    Timeline,
    Queue,
}

impl BottomTab {
    pub const ALL: [BottomTab; 2] = [BottomTab::Timeline, BottomTab::Queue];
    pub fn label(self) -> &'static str {
        match self {
            BottomTab::Timeline => "linha do tempo",
            BottomTab::Queue => "fila de renderização",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Opacity,
    Position,
    Scale,
    Rotation,
}

impl Prop {
    pub const ALL: [Prop; 4] = [Prop::Opacity, Prop::Position, Prop::Scale, Prop::Rotation];

    pub fn label(self) -> &'static str {
        match self {
            Prop::Opacity => "opacidade",
            Prop::Position => "posição",
            Prop::Scale => "escala",
            Prop::Rotation => "rotação",
        }
    }

    pub fn len_of(self, l: &Layer) -> usize {
        match self {
            Prop::Opacity => l.opacity.keys.len(),
            Prop::Position => l.transform.position.keys.len(),
            Prop::Scale => l.transform.scale.keys.len(),
            Prop::Rotation => l.transform.rotation.keys.len(),
        }
    }

    pub fn time(self, l: &Layer, i: usize) -> Option<f64> {
        match self {
            Prop::Opacity => l.opacity.keys.get(i).map(|k| k.time),
            Prop::Position => l.transform.position.keys.get(i).map(|k| k.time),
            Prop::Scale => l.transform.scale.keys.get(i).map(|k| k.time),
            Prop::Rotation => l.transform.rotation.keys.get(i).map(|k| k.time),
        }
    }

    /// The curve the key actually eases with, including the interpolation
    /// implied by files that predate the curve editor.
    pub fn curve(self, l: &Layer, i: usize) -> EaseCurve {
        match self {
            Prop::Opacity => l.opacity.keys.get(i).map(techne_core::compositor::ease_of),
            Prop::Position => l
                .transform
                .position
                .keys
                .get(i)
                .map(techne_core::compositor::ease_of),
            Prop::Scale => l
                .transform
                .scale
                .keys
                .get(i)
                .map(techne_core::compositor::ease_of),
            Prop::Rotation => l
                .transform
                .rotation
                .keys
                .get(i)
                .map(techne_core::compositor::ease_of),
        }
        .unwrap_or(EaseCurve::EASE_IN_OUT)
    }

    pub fn response(self, l: &Layer, i: usize) -> Option<Response> {
        match self {
            Prop::Opacity => l.opacity.keys.get(i).and_then(|k| k.response),
            Prop::Position => l.transform.position.keys.get(i).and_then(|k| k.response),
            Prop::Scale => l.transform.scale.keys.get(i).and_then(|k| k.response),
            Prop::Rotation => l.transform.rotation.keys.get(i).and_then(|k| k.response),
        }
    }

    pub fn set_ease(self, l: &mut Layer, i: usize, e: Option<EaseCurve>) {
        match self {
            Prop::Opacity => {
                if let Some(k) = l.opacity.keys.get_mut(i) {
                    k.ease = e;
                }
            }
            Prop::Position => {
                if let Some(k) = l.transform.position.keys.get_mut(i) {
                    k.ease = e;
                }
            }
            Prop::Scale => {
                if let Some(k) = l.transform.scale.keys.get_mut(i) {
                    k.ease = e;
                }
            }
            Prop::Rotation => {
                if let Some(k) = l.transform.rotation.keys.get_mut(i) {
                    k.ease = e;
                }
            }
        }
    }

    pub fn set_response(self, l: &mut Layer, i: usize, r: Option<Response>) {
        match self {
            Prop::Opacity => {
                if let Some(k) = l.opacity.keys.get_mut(i) {
                    k.response = r;
                }
            }
            Prop::Position => {
                if let Some(k) = l.transform.position.keys.get_mut(i) {
                    k.response = r;
                }
            }
            Prop::Scale => {
                if let Some(k) = l.transform.scale.keys.get_mut(i) {
                    k.response = r;
                }
            }
            Prop::Rotation => {
                if let Some(k) = l.transform.rotation.keys.get_mut(i) {
                    k.response = r;
                }
            }
        }
    }

    pub fn set_all_ease(self, l: &mut Layer, e: Option<EaseCurve>) {
        match self {
            Prop::Opacity => l.opacity.keys.iter_mut().for_each(|k| k.ease = e),
            Prop::Position => l
                .transform
                .position
                .keys
                .iter_mut()
                .for_each(|k| k.ease = e),
            Prop::Scale => l.transform.scale.keys.iter_mut().for_each(|k| k.ease = e),
            Prop::Rotation => l
                .transform
                .rotation
                .keys
                .iter_mut()
                .for_each(|k| k.ease = e),
        }
    }

    pub fn set_all_response(self, l: &mut Layer, r: Option<Response>) {
        match self {
            Prop::Opacity => l.opacity.keys.iter_mut().for_each(|k| k.response = r),
            Prop::Position => l
                .transform
                .position
                .keys
                .iter_mut()
                .for_each(|k| k.response = r),
            Prop::Scale => l
                .transform
                .scale
                .keys
                .iter_mut()
                .for_each(|k| k.response = r),
            Prop::Rotation => l
                .transform
                .rotation
                .keys
                .iter_mut()
                .for_each(|k| k.response = r),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeySel {
    pub layer: u64,
    pub prop: Prop,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickPreset {
    FadeIn,
    FadeOut,
    Pop,
    Slide,
    Spin,
    Drop,
    Stagger,
    Clear,
}

impl QuickPreset {
    pub const ALL: [QuickPreset; 8] = [
        QuickPreset::FadeIn,
        QuickPreset::FadeOut,
        QuickPreset::Pop,
        QuickPreset::Slide,
        QuickPreset::Spin,
        QuickPreset::Drop,
        QuickPreset::Stagger,
        QuickPreset::Clear,
    ];
    pub fn label(self) -> &'static str {
        match self {
            QuickPreset::FadeIn => "aparecer",
            QuickPreset::FadeOut => "sumir",
            QuickPreset::Pop => "pipoca",
            QuickPreset::Slide => "deslizar",
            QuickPreset::Spin => "girar",
            QuickPreset::Drop => "cair",
            QuickPreset::Stagger => "escalonar",
            QuickPreset::Clear => "limpar animação",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            QuickPreset::FadeIn => "opacidade 0 → atual, com saída suave",
            QuickPreset::FadeOut => "opacidade atual → 0 no fim da camada",
            QuickPreset::Pop => "escala 40% → atual com volta",
            QuickPreset::Slide => "entra da direção escolhida com volta",
            QuickPreset::Spin => "rotação −90° → atual com volta",
            QuickPreset::Drop => "cai de cima e quica no lugar",
            QuickPreset::Stagger => "escalona o início das camadas",
            QuickPreset::Clear => "apaga as chaves de transform e opacidade",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickDir {
    Below,
    Above,
    Left,
    Right,
}

impl QuickDir {
    pub const ALL: [QuickDir; 4] = [
        QuickDir::Below,
        QuickDir::Above,
        QuickDir::Left,
        QuickDir::Right,
    ];
    pub fn label(self) -> &'static str {
        match self {
            QuickDir::Below => "de baixo",
            QuickDir::Above => "de cima",
            QuickDir::Left => "da esquerda",
            QuickDir::Right => "da direita",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectPreset {
    Blur,
    Glow,
    Shadow,
    RimLight,
    Halftone,
    TornEdges,
}

impl EffectPreset {
    pub const ALL: [EffectPreset; 6] = [
        EffectPreset::Blur,
        EffectPreset::Glow,
        EffectPreset::Shadow,
        EffectPreset::RimLight,
        EffectPreset::Halftone,
        EffectPreset::TornEdges,
    ];
    pub fn label(self) -> &'static str {
        match self {
            EffectPreset::Blur => "blur",
            EffectPreset::Glow => "glow",
            EffectPreset::Shadow => "sombra",
            EffectPreset::RimLight => "rim light",
            EffectPreset::Halftone => "retícula",
            EffectPreset::TornEdges => "bordas rasgadas",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            EffectPreset::Blur => "desfoque gaussiano",
            EffectPreset::Glow => "brilho somado",
            EffectPreset::Shadow => "sombra deslocada",
            EffectPreset::RimLight => "luz de borda do sprite",
            EffectPreset::Halftone => "trama de tinta e papel",
            EffectPreset::TornEdges => "borda rasgada e grão",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            EffectPreset::Blur => crate::icons::DROPLET,
            EffectPreset::Glow => crate::icons::SPARKLES,
            EffectPreset::Shadow => crate::icons::SQUARE,
            EffectPreset::RimLight => crate::icons::SUN,
            EffectPreset::Halftone | EffectPreset::TornEdges => crate::icons::FILTER,
        }
    }
    pub fn matches(self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        q.is_empty() || self.label().contains(&q) || self.hint().contains(&q)
    }
    pub fn effect(self) -> Effect {
        match self {
            EffectPreset::Blur => Effect::Blur { radius: 8.0 },
            EffectPreset::Glow => Effect::Glow {
                radius: 20.0,
                intensity: 0.8,
                color: [1.0, 1.0, 1.0, 1.0],
            },
            EffectPreset::Shadow => Effect::Shadow {
                radius: 12.0,
                dx: 8.0,
                dy: 10.0,
                color: [0.0, 0.0, 0.0, 0.7],
            },
            EffectPreset::RimLight => Effect::RimLight {
                settings: techne_core::sprite_light::Settings::default(),
            },
            EffectPreset::Halftone => Effect::Halftone {
                settings: techne_core::halftone::Halftone::default(),
            },
            EffectPreset::TornEdges => Effect::TornEdges {
                settings: techne_core::halftone::TornEdges::default(),
            },
        }
    }
}

#[derive(Default)]
struct TopAction {
    undo: bool,
    redo: bool,
    save: bool,
    import_ecproj: bool,
    export_ecproj: bool,
    open_native: bool,
    save_native: bool,
    export: bool,
    new_comp: bool,
    add: Option<LayerKind>,
    effect: Option<Effect>,
    duplicate: bool,
    delete: bool,
    motion_tab: Option<Tab>,
    align: Option<AlignEdge>,
    match_size: bool,
    flip_h: bool,
    zoom: Option<f32>,
    open_project: Option<String>,
}

fn color_edit(ui: &mut egui::Ui, rgba: &mut [f32; 4]) -> bool {
    let mut c = egui::Color32::from_rgba_unmultiplied(
        (rgba[0] * 255.0) as u8,
        (rgba[1] * 255.0) as u8,
        (rgba[2] * 255.0) as u8,
        (rgba[3] * 255.0) as u8,
    );
    let r = ui.color_edit_button_srgba(&mut c);
    if r.changed() {
        let p = c.to_srgba_unmultiplied();
        *rgba = [
            p[0] as f32 / 255.0,
            p[1] as f32 / 255.0,
            p[2] as f32 / 255.0,
            p[3] as f32 / 255.0,
        ];
    }
    r.changed()
}

fn stopwatch<T: Copy + Interpolate>(
    ui: &mut egui::Ui,
    a: &mut Animated<T>,
    local: f64,
    p: Palette,
) -> bool {
    let on = a.animated();
    if crate::kit::icon_button_sized(
        ui,
        crate::icons::TIMER,
        if on { "desligar animação" } else { "animar" },
        on,
        p,
        18.0,
        11.0,
    )
    .clicked()
    {
        if on {
            let v = a.at(local);
            *a = Animated::new(v);
        } else {
            a.set(local, a.at(local), Interp::EaseInOut);
        }
        true
    } else {
        false
    }
}

fn key_toggle<T: Copy + Interpolate>(
    ui: &mut egui::Ui,
    a: &mut Animated<T>,
    local: f64,
    p: Palette,
) -> bool {
    let has = a.key_at(local).is_some();
    if crate::kit::icon_button_sized(
        ui,
        crate::icons::DIAMOND,
        if has { "remover chave" } else { "marcar chave" },
        has,
        p,
        18.0,
        11.0,
    )
    .clicked()
    {
        if has {
            a.remove(local);
        } else {
            a.set(local, a.at(local), Interp::EaseInOut);
        }
        true
    } else {
        false
    }
}

fn prop_f32(
    ui: &mut egui::Ui,
    label: &str,
    a: &mut Animated<f32>,
    local: f64,
    p: Palette,
    speed: f64,
) -> bool {
    let mut v = a.at(local);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        changed |= stopwatch(ui, a, local, p);
        ui.add_sized(
            [52.0, 18.0],
            egui::Label::new(RichText::new(label).size(10.5).color(p.muted)),
        );
        if ui
            .add_sized([64.0, 18.0], egui::DragValue::new(&mut v).speed(speed))
            .changed()
        {
            if a.animated() {
                a.set(local, v, Interp::EaseInOut);
            } else {
                a.value = v;
            }
            changed = true;
        }
        changed |= key_toggle(ui, a, local, p);
        if a.animated() {
            ui.label(
                RichText::new(format!("{} chaves", a.keys.len()))
                    .size(9.5)
                    .color(p.faint),
            );
        }
    });
    changed
}

fn prop_vec2(
    ui: &mut egui::Ui,
    label: &str,
    a: &mut Animated<[f32; 2]>,
    local: f64,
    p: Palette,
) -> bool {
    let mut v = a.at(local);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        changed |= stopwatch(ui, a, local, p);
        ui.add_sized(
            [52.0, 18.0],
            egui::Label::new(RichText::new(label).size(10.5).color(p.muted)),
        );
        if ui
            .add_sized([56.0, 18.0], egui::DragValue::new(&mut v[0]).speed(1.0))
            .changed()
        {
            if a.animated() {
                a.set(local, v, Interp::EaseInOut);
            } else {
                a.value = v;
            }
            changed = true;
        }
        if ui
            .add_sized([56.0, 18.0], egui::DragValue::new(&mut v[1]).speed(1.0))
            .changed()
        {
            if a.animated() {
                a.set(local, v, Interp::EaseInOut);
            } else {
                a.value = v;
            }
            changed = true;
        }
        changed |= key_toggle(ui, a, local, p);
        if a.animated() {
            ui.label(
                RichText::new(format!("{} chaves", a.keys.len()))
                    .size(9.5)
                    .color(p.faint),
            );
        }
    });
    changed
}

// ── EaseIt, AlignIt, QuickIt ──────────────────────────────────────────────

/// The curve tab: the value-graph editor with handles on top, the per-key
/// ease/response editor below.
fn curve_tab(ui: &mut egui::Ui, c: &mut Cinema, p: Palette) -> bool {
    let mut changed = value_curve_panel(ui, c, p);
    ui.add_space(6.0);
    crate::kit::hairline(ui, p);
    ui.add_space(4.0);
    changed |= ease_panel(ui, c, p);
    changed
}

/// Value-graph editor for a scalar property of the selected layer: keys with
/// in/out bezier handles. Edits are applied straight back to the layer's
/// `Animated<f32>`, so the viewer and the render use the curve at once.
fn value_curve_panel(ui: &mut egui::Ui, c: &mut Cinema, p: Palette) -> bool {
    let Some(i) = c.selected.filter(|i| *i < c.comp.layers.len()) else {
        ui.label(
            RichText::new("escolha uma camada para editar a curva de valor")
                .size(11.5)
                .color(p.faint),
        );
        return false;
    };
    let mut layer = c.comp.layers[i].clone();
    let layer_id = layer.id;
    let owner = (layer_id, c.curve_prop);
    if c.curve_owner != Some(owner) {
        c.curve_owner = Some(owner);
        c.curve_sel = None;
    }

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("curva de valor · alças")
                .font(crate::kit::medium(12.0))
                .color(p.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("bezier cúbica").size(9.0).color(p.faint));
        });
    });
    ui.horizontal(|ui| {
        for prop in ScalarProp::ALL {
            if crate::kit::chip(ui, None, prop.label(), c.curve_prop == prop, p).clicked()
                && c.curve_prop != prop
            {
                c.curve_prop = prop;
                c.curve_sel = None;
            }
        }
    });
    let anim = c.curve_prop.anim(&layer);
    if anim.keys.iter().any(|k| k.interp == Interp::Hold) {
        ui.add_space(2.0);
        ui.label(
            RichText::new("esta propriedade tem chave em hold; a curva de valor trabalha com bezier e linear.")
                .size(9.5)
                .color(p.faint),
        );
        return false;
    }
    let mut curve = ValueCurve::from_animated(anim);
    if c.curve_sel.is_some_and(|s| s >= curve.len()) {
        c.curve_sel = None;
    }
    let dur = c.comp.duration.max(0.1);
    let playhead = (c.time - layer.start).clamp(0.0, dur);
    let mut sel = c.curve_sel;
    let mut changed = value_curve_widget(ui, &mut curve, &mut sel, playhead, dur, p);
    c.curve_sel = sel;

    ui.horizontal_wrapped(|ui| {
        if crate::kit::quiet(ui, Some(crate::icons::PLUS), "chave no playhead", p).clicked() {
            let v = curve.eval(playhead);
            let idx = curve.add_key(playhead, v);
            c.curve_sel = Some(idx);
            changed = true;
        }
        if let Some(s) = c.curve_sel {
            if crate::kit::quiet(ui, Some(crate::icons::X), "remover chave", p).clicked() {
                curve.remove_key(s);
                c.curve_sel = curve.len().checked_sub(1);
                changed = true;
            }
            if crate::kit::quiet(ui, None, "soltar alças", p)
                .on_hover_text("volta a chave para a reta entre as vizinhas")
                .clicked()
            {
                curve.clear_handle(s, HandleSide::In);
                curve.clear_handle(s, HandleSide::Out);
                changed = true;
            }
        }
    });
    ui.add_space(2.0);
    ui.label(
        RichText::new("arraste as alças · duplo clique no gráfico adiciona chave · arraste a chave para mover")
            .size(9.0)
            .color(p.faint),
    );

    if changed {
        c.note_undo(
            ui.ctx()
                .memory(|m| m.focused())
                .unwrap_or_else(|| ui.scope_id().with("value-curve")),
        );
        curve.apply_to(c.curve_prop.anim_mut(&mut layer));
        c.comp.layers[i] = layer;
        return true;
    }
    false
}

/// The value-graph widget: draws the cubic bezier, its keys and the in/out
/// handles of the selected key, and turns pointer gestures into edits on
/// `curve`. Returns true when the curve changed this frame.
fn value_curve_widget(
    ui: &mut egui::Ui,
    curve: &mut ValueCurve,
    sel: &mut Option<usize>,
    playhead: f64,
    duration: f64,
    p: Palette,
) -> bool {
    let height = 168.0;
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    let plot = Rect::from_min_max(
        rect.min + egui::vec2(8.0, 8.0),
        rect.max - egui::vec2(8.0, 8.0),
    );
    let (_, tmax, vmin, vmax) = curve.bounds();
    let pad = ((vmax - vmin).abs() * 0.25).max(1.0);
    let lo_y = vmin - pad;
    let hi_y = vmax + pad;
    let t0 = 0.0_f64;
    let t1 = duration.max(tmax).max(0.1);
    let map = |t: f64, v: f32| -> egui::Pos2 {
        egui::pos2(
            plot.left() + ((t - t0) / (t1 - t0)).clamp(0.0, 1.0) as f32 * plot.width(),
            plot.bottom() - ((v - lo_y) / (hi_y - lo_y).max(1e-4)).clamp(0.0, 1.0) * plot.height(),
        )
    };
    let unmap = |pos: egui::Pos2| -> (f64, f32) {
        let t =
            t0 + ((pos.x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0) as f64 * (t1 - t0);
        let v = lo_y
            + (1.0 - ((pos.y - plot.top()) / plot.height().max(1.0)).clamp(0.0, 1.0))
                * (hi_y - lo_y);
        (t, v)
    };

    // ── interactions first, so the painting below shows the new curve ──
    let mut changed = false;
    let mut key_drag: Option<(usize, f64, f32)> = None;
    let mut handle_drag: Option<(HandleSide, f64, f32)> = None;
    let mut select: Option<usize> = None;
    let mut add_at: Option<(f64, f32)> = None;
    let mut clear = false;

    let plot_resp = ui.interact(plot, ui.scope_id().with("vc-plot"), Sense::click());
    if plot_resp.double_clicked() {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            add_at = Some(unmap(pos));
        }
    } else if plot_resp.clicked() {
        clear = true;
    }
    let n = curve.len();
    for i in 0..n {
        let k = curve.keys[i];
        let pos = map(k.time, k.value);
        let r = ui.interact(
            Rect::from_center_size(pos, egui::vec2(16.0, 16.0)),
            ui.scope_id().with(("vc-key", i)),
            Sense::click_and_drag(),
        );
        if r.clicked() {
            select = Some(i);
        }
        if r.dragged() {
            if let Some(pp) = r.interact_pointer_pos() {
                let (t, v) = unmap(pp);
                key_drag = Some((i, t, v));
                select = Some(i);
            }
        }
    }
    if let Some(s) = *sel {
        if s < n {
            for side in [HandleSide::In, HandleSide::Out] {
                let at = curve
                    .handle_position(s, side)
                    .or_else(|| curve.default_handle_position(s, side));
                if let Some((ht, hv)) = at {
                    let pos = map(ht, hv);
                    let r = ui.interact(
                        Rect::from_center_size(pos, egui::vec2(18.0, 18.0)),
                        ui.scope_id().with(("vc-handle", side == HandleSide::In)),
                        Sense::drag(),
                    );
                    if r.dragged() {
                        if let Some(pp) = r.interact_pointer_pos() {
                            let (t, v) = unmap(pp);
                            handle_drag = Some((side, t, v));
                        }
                    }
                }
            }
        }
    }
    if let Some(i) = select {
        *sel = Some(i);
    }
    if clear && key_drag.is_none() && handle_drag.is_none() {
        *sel = None;
    }
    if let Some((t, v)) = add_at {
        let i = curve.add_key(t, v);
        *sel = Some(i);
        changed = true;
    }
    if let Some((i, t, v)) = key_drag {
        if let Some(k) = curve.keys.get(i).copied() {
            if (k.time - t).abs() > 1e-9 || (k.value - v).abs() > 1e-6 {
                curve.move_key(i, t, v);
                changed = true;
            }
        }
    }
    if let Some((side, t, v)) = handle_drag {
        if let Some(s) = *sel {
            if curve.keys.get(s).is_some() && curve.drag_handle(s, side, t, v) {
                changed = true;
            }
        }
    }

    // ── painting ──
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 6.0, p.bg_secondary);
    for k in 0..=4 {
        let t = t0 + (t1 - t0) * k as f64 / 4.0;
        let x = map(t, lo_y).x;
        painter.line_segment(
            [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
            Stroke::new(0.6_f32, p.border.linear_multiply(0.7)),
        );
    }
    for k in 0..=2 {
        let v = lo_y + (hi_y - lo_y) * k as f32 / 2.0;
        let y = map(t0, v).y;
        painter.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            Stroke::new(0.6_f32, p.border.linear_multiply(0.7)),
        );
    }
    let ph = map(playhead.clamp(t0, t1), lo_y);
    painter.line_segment(
        [
            egui::pos2(ph.x, plot.top()),
            egui::pos2(ph.x, plot.bottom()),
        ],
        Stroke::new(0.9_f32, p.accent_soft),
    );
    let mut pts = Vec::with_capacity(161);
    for k in 0..=160 {
        let t = t0 + (t1 - t0) * k as f64 / 160.0;
        pts.push(map(t, curve.eval(t)));
    }
    painter.add(egui::epaint::PathShape::line(
        pts,
        Stroke::new(1.7_f32, p.accent_strong),
    ));
    if let Some(s) = *sel {
        if let Some(k) = curve.keys.get(s).copied() {
            let kp = map(k.time, k.value);
            for side in [HandleSide::In, HandleSide::Out] {
                let explicit = curve.handle_position(s, side);
                let at = explicit.or_else(|| curve.default_handle_position(s, side));
                if let Some((ht, hv)) = at {
                    let hp = map(ht, hv);
                    painter.line_segment([kp, hp], Stroke::new(0.9_f32, p.faint));
                    if explicit.is_some() {
                        painter.circle_filled(hp, 4.0, p.accent_strong);
                        painter.circle_stroke(hp, 4.0, Stroke::new(1.0_f32, p.bg));
                    } else {
                        painter.circle_stroke(hp, 3.5, Stroke::new(1.0_f32, p.faint));
                    }
                }
            }
        }
    }
    for (i, k) in curve.keys.iter().enumerate() {
        let pos = map(k.time, k.value);
        if *sel == Some(i) {
            painter.circle_filled(pos, 4.5, p.accent_strong);
            painter.circle_stroke(pos, 4.5, Stroke::new(1.0_f32, p.bg));
        } else {
            painter.circle_filled(pos, 3.5, p.text);
        }
    }
    if curve.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "duplo clique adiciona a primeira chave",
            FontId::proportional(9.5),
            p.faint,
        );
    }
    changed
}

fn ease_panel(ui: &mut egui::Ui, c: &mut Cinema, p: Palette) -> bool {
    let Some(i) = c.selected.filter(|i| *i < c.comp.layers.len()) else {
        ui.label(
            RichText::new("escolha uma camada para editar as curvas")
                .size(11.5)
                .color(p.faint),
        );
        return false;
    };
    let mut layer = c.comp.layers[i].clone();
    let layer_id = layer.id;

    // Open on the first key of the layer, the way EaseIt opens on the key
    // under the playhead: the panel should never be an empty room.
    if c.keysel.map_or(true, |k| k.layer != layer_id) {
        if let Some(prop) = Prop::ALL.into_iter().find(|p| p.len_of(&layer) > 0) {
            c.keysel = Some(KeySel {
                layer: layer_id,
                prop,
                index: 0,
            });
        }
    }

    ui.label(
        RichText::new("chaves da camada")
            .font(crate::kit::medium(12.0))
            .color(p.text),
    );
    ui.add_space(2.0);
    let mut any = false;
    for prop in Prop::ALL {
        let n = prop.len_of(&layer);
        if n == 0 {
            continue;
        }
        any = true;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(prop.label()).size(10.5).color(p.muted));
            for ki in 0..n {
                let t = prop.time(&layer, ki).unwrap_or(0.0);
                let active = c.keysel
                    == Some(KeySel {
                        layer: layer_id,
                        prop,
                        index: ki,
                    });
                if ui
                    .selectable_label(active, RichText::new(format!("{t:.2}")).size(10.0))
                    .on_hover_text(format!("{} em {t:.3}s", prop.label()))
                    .clicked()
                {
                    c.keysel = Some(KeySel {
                        layer: layer_id,
                        prop,
                        index: ki,
                    });
                    c.time = (layer.start + t).clamp(0.0, c.comp.duration);
                }
            }
        });
    }
    if !any {
        ui.add_space(4.0);
        ui.label(RichText::new("esta camada não tem chaves. marque uma no inspector ou use um preset no painel rápido.").size(11.0).color(p.faint));
    }

    let Some(sel) = c
        .keysel
        .filter(|k| k.layer == layer_id && k.prop.len_of(&layer) > k.index)
    else {
        ui.add_space(6.0);
        ui.label(
            RichText::new("escolha uma chave acima para desenhar a curva dela.")
                .size(11.0)
                .color(p.faint),
        );
        return false;
    };

    ui.add_space(6.0);
    crate::kit::hairline(ui, p);
    let time = sel.prop.time(&layer, sel.index).unwrap_or(0.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{} · {:.2}s", sel.prop.label(), time))
                .font(crate::kit::medium(11.5))
                .color(p.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("chave de saída").size(9.5).color(p.faint));
        });
    });

    let mut ease_now = sel.prop.curve(&layer, sel.index);
    let mut resp_now = sel.prop.response(&layer, sel.index);
    let mut touched = false;
    touched |= curve_widget(ui, &mut ease_now, resp_now, p);

    ui.add_space(4.0);
    ui.label(RichText::new("presets").size(10.0).color(p.faint));
    ui.horizontal_wrapped(|ui| {
        for preset in PRESETS {
            if crate::kit::chip(ui, None, preset.name, ease_now == preset.curve, p).clicked() {
                ease_now = preset.curve;
                touched = true;
            }
        }
    });
    if ease_now.is_bezier() {
        ui.label(
            RichText::new("puxe os dois pontos para desenhar a curva")
                .size(9.5)
                .color(p.faint),
        );
    } else if crate::kit::quiet(ui, None, "puxar à mão", p).clicked() {
        ease_now = EaseCurve::EASE_IN_OUT;
        touched = true;
    }

    ui.horizontal_wrapped(|ui| {
        if crate::kit::quiet(ui, Some(crate::icons::COPY), "copiar", p).clicked() {
            c.ease_clip = Some(ease_now);
        }
        if let Some(clip) = c.ease_clip {
            if crate::kit::quiet(ui, None, "colar", p).clicked() {
                ease_now = clip;
                touched = true;
            }
        }
        if crate::kit::quiet(ui, None, "inverter", p).clicked() {
            ease_now = ease_now.reverse();
            touched = true;
        }
    });

    ui.add_space(2.0);
    crate::kit::hairline(ui, p);
    let mut has = resp_now.is_some();
    if ui
        .checkbox(
            &mut has,
            RichText::new("resposta elástica").size(11.5).color(p.text),
        )
        .changed()
    {
        resp_now = if has {
            Some(resp_now.unwrap_or_default())
        } else {
            None
        };
        touched = true;
    }
    if let Some(r) = resp_now.as_mut() {
        ui.label(
            RichText::new("a cauda carrega a velocidade de chegada para além da chave.")
                .size(9.5)
                .color(p.faint),
        );
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("ease-response")
                .width(88.0)
                .selected_text(r.mode.label())
                .show_ui(ui, |ui| {
                    for m in ResponseMode::ALL {
                        if ui.selectable_label(r.mode == m, m.label()).clicked() {
                            r.mode = m;
                            touched = true;
                        }
                    }
                });
            ui.label(RichText::new("força").size(10.0).color(p.faint));
            if ui
                .add(
                    egui::DragValue::new(&mut r.amount)
                        .range(0.0..=100.0)
                        .speed(0.5)
                        .suffix("%"),
                )
                .changed()
            {
                touched = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("freq").size(10.0).color(p.faint));
            if ui
                .add(
                    egui::DragValue::new(&mut r.frequency)
                        .range(0.1..=12.0)
                        .speed(0.02),
                )
                .changed()
            {
                touched = true;
            }
            ui.label(RichText::new("decai").size(10.0).color(p.faint));
            if ui
                .add(
                    egui::DragValue::new(&mut r.decay)
                        .range(0.1..=30.0)
                        .speed(0.05),
                )
                .changed()
            {
                touched = true;
            }
            ui.label(RichText::new("dura").size(10.0).color(p.faint));
            if ui
                .add(
                    egui::DragValue::new(&mut r.duration)
                        .range(0.1..=10.0)
                        .speed(0.02)
                        .suffix(" s"),
                )
                .on_hover_text("10 s significa sem fim")
                .changed()
            {
                touched = true;
            }
        });
    }

    if crate::kit::button(ui, None, "aplicar a todas as chaves", p)
        .on_hover_text("desta propriedade, nesta camada")
        .clicked()
    {
        c.note_undo(
            ui.ctx()
                .memory(|m| m.focused())
                .unwrap_or_else(|| ui.scope_id().with("ease-panel")),
        );
        sel.prop.set_all_ease(&mut layer, Some(ease_now));
        sel.prop.set_all_response(&mut layer, resp_now);
        c.comp.layers[i] = layer;
        return true;
    }

    if touched {
        c.note_undo(
            ui.ctx()
                .memory(|m| m.focused())
                .unwrap_or_else(|| ui.scope_id().with("ease-panel")),
        );
        sel.prop.set_ease(&mut layer, sel.index, Some(ease_now));
        sel.prop.set_response(&mut layer, sel.index, resp_now);
        c.comp.layers[i] = layer;
        return true;
    }
    false
}

/// The curve editor: the bezier under the hand, the response tail beyond the
/// key, and the grid the whole thing lives on.
fn curve_widget(
    ui: &mut egui::Ui,
    ease: &mut EaseCurve,
    response: Option<Response>,
    p: Palette,
) -> bool {
    let height = 138.0;
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    let plot = Rect::from_min_max(
        rect.min + egui::vec2(10.0, 8.0),
        rect.max - egui::vec2(10.0, 8.0),
    );
    ui.painter().rect_filled(rect, 6.0, p.bg_secondary);
    let tail = response
        .map(|r| r.duration.clamp(0.15, 1.0) as f32)
        .unwrap_or(0.0);
    let span = 1.0 + tail;
    let lo_y = -0.7_f32;
    let hi_y = 1.7_f32;
    let map = |x: f32, y: f32| {
        egui::pos2(
            plot.left() + (x / span).clamp(0.0, 1.0) * plot.width(),
            plot.bottom() - ((y - lo_y) / (hi_y - lo_y)).clamp(0.0, 1.0) * plot.height(),
        )
    };
    let unmap = |pos: egui::Pos2| {
        let x = ((pos.x - plot.left()) / plot.width().max(1.0) * span).clamp(0.0, 1.0);
        let y = lo_y
            + (1.0 - ((pos.y - plot.top()) / plot.height().max(1.0)).clamp(0.0, 1.0))
                * (hi_y - lo_y);
        [x, y.clamp(-2.0, 3.0)]
    };

    // the response's stretch of time, washed so it reads as after the key
    if tail > 0.0 {
        let wash = Rect::from_min_max(map(1.0, hi_y), map(1.0 + tail, lo_y));
        ui.painter()
            .rect_filled(wash, 3.0, crate::theme::veil(p.accent_soft, 0.35));
        ui.painter().text(
            wash.center_top() + egui::vec2(0.0, 3.0),
            egui::Align2::CENTER_TOP,
            "resposta",
            egui::FontId::proportional(8.0),
            p.faint,
        );
    }
    for k in 0..=4 {
        let x = k as f32 / 4.0;
        let a = map(x, lo_y);
        let b = map(x, hi_y);
        ui.painter().line_segment(
            [a, b],
            Stroke::new(
                0.6_f32,
                if k == 0 || k == 4 {
                    p.border
                } else {
                    p.border.linear_multiply(0.6)
                },
            ),
        );
    }
    for y in [0.0, 0.5, 1.0] {
        let a = map(0.0, y);
        let b = map(span, y);
        ui.painter().line_segment(
            [a, b],
            Stroke::new(
                0.7_f32,
                if y == 0.0 || y == 1.0 {
                    p.border
                } else {
                    p.border.linear_multiply(0.6)
                },
            ),
        );
    }
    ui.painter().line_segment(
        [map(0.0, 0.0), map(1.0, 1.0)],
        Stroke::new(0.6_f32, p.faint.linear_multiply(0.35)),
    );

    let mut changed = false;
    if let EaseCurve::Bezier { x1, y1, x2, y2 } = ease {
        let h1 = map(*x1, *y1);
        let h2 = map(*x2, *y2);
        let start = map(0.0, 0.0);
        let end = map(1.0, 1.0);
        ui.painter()
            .line_segment([start, h1], Stroke::new(0.8_f32, p.faint));
        ui.painter()
            .line_segment([end, h2], Stroke::new(0.8_f32, p.faint));
        let drag = |id: &str, at: egui::Pos2| -> Option<[f32; 2]> {
            let r = ui.interact(
                Rect::from_center_size(at, egui::vec2(18.0, 18.0)),
                ui.scope_id().with(id),
                Sense::drag(),
            );
            if r.dragged() || r.clicked() {
                return r.interact_pointer_pos().map(unmap);
            }
            None
        };
        // The closure borrows `ui` mutably; run the two interactions in
        // sequence, then paint.
        let d1 = drag("ease-handle-1", h1);
        let d2 = drag("ease-handle-2", h2);
        if let Some(v) = d1 {
            *x1 = v[0];
            *y1 = v[1];
            changed = true;
        }
        if let Some(v) = d2 {
            *x2 = v[0];
            *y2 = v[1];
            changed = true;
        }
        let h1 = map(*x1, *y1);
        let h2 = map(*x2, *y2);
        let start = map(0.0, 0.0);
        let end = map(1.0, 1.0);
        ui.painter()
            .line_segment([start, h1], Stroke::new(0.8_f32, p.faint));
        ui.painter()
            .line_segment([end, h2], Stroke::new(0.8_f32, p.faint));
        for pt in [h1, h2] {
            ui.painter().circle_filled(pt, 4.0, p.accent_strong);
            ui.painter()
                .circle_stroke(pt, 4.0, Stroke::new(1.0_f32, p.bg));
        }
    }

    // the curve itself, sampled
    let mut pts = Vec::with_capacity(161);
    for k in 0..=160 {
        let x = k as f32 / 160.0;
        pts.push(map(x, ease.eval(x)));
    }
    ui.painter().add(egui::epaint::PathShape::line(
        pts,
        Stroke::new(1.7_f32, p.accent_strong),
    ));

    // the tail, drawn at unit velocity
    if let Some(r) = response {
        let mut pts = Vec::with_capacity(97);
        for k in 0..=96 {
            let t = k as f32 / 96.0 * tail.max(0.01);
            let y = 1.0 + (r.wave(t) * r.amount / 100.0).clamp(-0.6, 0.6);
            pts.push(map(1.0 + t, y));
        }
        ui.painter().add(egui::epaint::PathShape::line(
            pts,
            Stroke::new(1.2_f32, p.muted),
        ));
    }
    for pt in [map(0.0, 0.0), map(1.0, 1.0)] {
        ui.painter().circle_filled(pt, 2.5, p.text);
    }
    changed
}

fn align_panel(ui: &mut egui::Ui, c: &mut Cinema, root: &Path, p: Palette) -> bool {
    let mut changed = false;
    let idxs = c.selection();
    ui.horizontal(|ui| {
        if crate::kit::chip(ui, None, "composição", !c.align_to_selection, p).clicked() {
            c.align_to_selection = false;
        }
        if crate::kit::chip(ui, None, "seleção", c.align_to_selection, p).clicked() {
            c.align_to_selection = true;
        }
    });
    ui.label(
        RichText::new(if c.align_to_selection {
            "alinha pela caixa de todas as camadas escolhidas"
        } else {
            "alinha pela composição, descontada a margem"
        })
        .size(9.5)
        .color(p.faint),
    );
    ui.add_space(4.0);

    for row in AlignEdge::GRID {
        ui.horizontal(|ui| {
            for edge in row.into_iter().flatten() {
                if align_grid_button(ui, edge, p).clicked() {
                    c.align(edge, root);
                    changed = true;
                }
            }
        });
    }
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("margem").size(10.5).color(p.faint));
        // A UI preference, not a document edit: the next align reads it.
        ui.add(
            egui::DragValue::new(&mut c.align_margin)
                .range(0.0..=600.0)
                .speed(0.5)
                .suffix(" px"),
        );
    });

    ui.add_space(4.0);
    crate::kit::hairline(ui, p);
    ui.label(
        RichText::new(format!(
            "{} {} na seleção",
            idxs.len(),
            if idxs.len() == 1 { "camada" } else { "camadas" }
        ))
        .size(10.0)
        .color(p.faint),
    );
    ui.horizontal(|ui| {
        if crate::kit::button(ui, Some(crate::icons::ALIGN_JUSTIFY), "distribuir h", p).clicked() {
            c.distribute_axis(true, false, root);
            changed = true;
        }
        if crate::kit::button(ui, Some(crate::icons::LAYOUT_LIST), "distribuir v", p).clicked() {
            c.distribute_axis(false, false, root);
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("vão").size(10.5).color(p.faint));
        if ui
            .add(
                egui::DragValue::new(&mut c.align_gap)
                    .range(0.0..=400.0)
                    .speed(0.5)
                    .suffix(" px"),
            )
            .changed()
        {}
        if crate::kit::quiet(ui, None, "empilhar h", p).clicked() {
            c.stack(true, root);
            changed = true;
        }
        if crate::kit::quiet(ui, None, "empilhar v", p).clicked() {
            c.stack(false, root);
            changed = true;
        }
    });

    ui.add_space(4.0);
    crate::kit::hairline(ui, p);
    ui.horizontal_wrapped(|ui| {
        if crate::kit::quiet(ui, None, "centralizar", p).clicked() {
            c.align(AlignEdge::Center, root);
            changed = true;
        }
        if crate::kit::quiet(ui, None, "mesmo tamanho", p).clicked() {
            c.match_size(root);
            changed = true;
        }
    });
    ui.horizontal_wrapped(|ui| {
        if crate::kit::quiet(ui, Some(crate::icons::FLIP_HORIZONTAL_2), "espelhar h", p).clicked() {
            c.flip(true);
            changed = true;
        }
        if crate::kit::quiet(ui, None, "espelhar v", p).clicked() {
            c.flip(false);
            changed = true;
        }
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new("arraste camadas na lista com ⌘ para alinhar várias.")
            .size(9.5)
            .color(p.faint),
    );
    changed
}

/// A grid button painted as the thing it does: a frame with a chip on the edge.
fn align_grid_button(ui: &mut egui::Ui, edge: AlignEdge, p: Palette) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(50.0, 34.0), Sense::click());
    if r.hovered() || r.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, 5.0, p.bg_hover);
    }
    let frame = Rect::from_center_size(rect.center(), egui::vec2(30.0, 22.0));
    ui.painter().rect_stroke(
        frame,
        2.0,
        Stroke::new(0.8_f32, p.faint),
        egui::StrokeKind::Inside,
    );
    let chip = egui::vec2(9.0, 6.0);
    let inset = 3.0;
    let x = match edge {
        AlignEdge::TopLeft | AlignEdge::Left | AlignEdge::BottomLeft => {
            frame.left() + chip.x / 2.0 + inset
        }
        AlignEdge::Top
        | AlignEdge::Center
        | AlignEdge::Bottom
        | AlignEdge::CenterH
        | AlignEdge::CenterV => frame.center().x,
        AlignEdge::TopRight | AlignEdge::Right | AlignEdge::BottomRight => {
            frame.right() - chip.x / 2.0 - inset
        }
    };
    let y = match edge {
        AlignEdge::TopLeft | AlignEdge::Top | AlignEdge::TopRight => {
            frame.top() + chip.y / 2.0 + inset
        }
        AlignEdge::Left
        | AlignEdge::Center
        | AlignEdge::Right
        | AlignEdge::CenterH
        | AlignEdge::CenterV => frame.center().y,
        AlignEdge::BottomLeft | AlignEdge::Bottom | AlignEdge::BottomRight => {
            frame.bottom() - chip.y / 2.0 - inset
        }
    };
    let color = if r.hovered() {
        p.accent_strong
    } else {
        p.muted
    };
    ui.painter()
        .rect_filled(Rect::from_center_size(egui::pos2(x, y), chip), 1.0, color);
    r.on_hover_text(edge.label())
}

fn quick_panel(ui: &mut egui::Ui, c: &mut Cinema, p: Palette) -> bool {
    let idxs = c.selection();
    let mut changed = false;
    ui.label(
        RichText::new("presets de movimento")
            .font(crate::kit::medium(12.0))
            .color(p.text),
    );
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        for preset in QuickPreset::ALL {
            if crate::kit::chip(ui, None, preset.label(), c.quick == preset, p).clicked() {
                c.quick = preset;
            }
        }
    });
    ui.label(RichText::new(c.quick.hint()).size(9.5).color(p.faint));
    ui.add_space(4.0);

    match c.quick {
        QuickPreset::Slide => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("de").size(10.0).color(p.faint));
                for d in QuickDir::ALL {
                    if crate::kit::chip(ui, None, d.label(), c.quick_dir == d, p).clicked() {
                        c.quick_dir = d;
                    }
                }
            });
        }
        QuickPreset::Stagger => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("passo").size(10.5).color(p.faint));
                ui.add(
                    egui::DragValue::new(&mut c.quick_step)
                        .range(0.0..=5.0)
                        .speed(0.005)
                        .suffix(" s"),
                );
            });
        }
        _ => {}
    }
    if !matches!(c.quick, QuickPreset::Stagger | QuickPreset::Clear) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("duração").size(10.5).color(p.faint));
            ui.add(
                egui::DragValue::new(&mut c.quick_dur)
                    .range(0.05..=10.0)
                    .speed(0.01)
                    .suffix(" s"),
            );
        });
    }

    ui.add_space(4.0);
    let verb = if c.quick == QuickPreset::Clear {
        "limpar"
    } else {
        "aplicar"
    };
    let label = if idxs.is_empty() {
        verb.to_string()
    } else {
        format!(
            "{verb} {} {}",
            idxs.len(),
            if idxs.len() == 1 { "camada" } else { "camadas" }
        )
    };
    if crate::kit::primary(ui, &label, p).clicked() && !idxs.is_empty() {
        c.apply_quick();
        changed = true;
    }
    ui.add_space(6.0);
    crate::kit::hairline(ui, p);
    crate::kit::section(ui, "tempo", p);
    let mut begin = false;
    let mut end = false;
    ui.horizontal(|ui| {
        if crate::kit::button(ui, None, "início no playhead", p).clicked() {
            begin = true;
        }
        if crate::kit::button(ui, None, "fim no playhead", p).clicked() {
            end = true;
        }
    });
    if begin || end {
        c.push_undo();
        for &i in &idxs {
            let l = &mut c.comp.layers[i];
            if begin {
                l.start = c.time;
            } else {
                l.out_point = (c.time - l.start).max(0.0);
            }
        }
        c.bump();
        changed = true;
    }
    ui.add_space(6.0);
    crate::kit::hairline(ui, p);
    crate::kit::section(ui, "batida", p);
    let total = c.comp.duration;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("bpm").size(10.0).color(p.faint));
        ui.add(
            egui::DragValue::new(&mut c.bpm)
                .range(20.0..=300.0)
                .speed(0.5),
        );
        ui.label(RichText::new("início").size(10.0).color(p.faint));
        ui.add(
            egui::DragValue::new(&mut c.beat_offset)
                .range(0.0..=total)
                .speed(0.01)
                .suffix(" s"),
        );
    });
    let mut beat = false;
    let mut clear = false;
    ui.horizontal_wrapped(|ui| {
        if crate::kit::quiet(ui, None, "marcar batidas", p).clicked() {
            beat = true;
        }
        if crate::kit::quiet(ui, None, "limpar", p).clicked() {
            clear = true;
        }
        if crate::kit::chip(ui, None, "ímã", c.snap_beats, p).clicked() {
            c.snap_beats = !c.snap_beats;
        }
        ui.label(
            RichText::new(format!("{} marcas", c.comp.markers.len()))
                .size(9.5)
                .color(p.faint),
        );
    });
    if beat {
        c.make_beats();
        changed = true;
    }
    if clear {
        c.push_undo();
        c.comp.markers.clear();
        c.bump();
        changed = true;
    }
    ui.label(
        RichText::new("com o ímã, clicar na régua encosta na batida mais próxima.")
            .size(9.5)
            .color(p.faint),
    );

    ui.add_space(4.0);
    ui.label(RichText::new("para uma entrada limpa: escolha a camada, marque as chaves no inspector e abra a curva.").size(9.5).color(p.faint));
    changed
}

// ── the dock ─────────────────────────────────────────────────────────────

fn panel_frame(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg_secondary)
        .inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 6,
            bottom: 6,
        })
}

/// The end of an export: a quiet band in the accent tone naming the file and
/// its size, with the two ways to go and look at it.
fn export_done_band(ui: &mut egui::Ui, path: &str, p: Palette) {
    let file = Path::new(path);
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    let size = std::fs::metadata(file)
        .ok()
        .map(|m| crate::update::human_size(m.len()));
    let detail = match size {
        Some(s) => format!("{name} · {s}"),
        None => name,
    };
    crate::kit::done_row(ui, crate::icons::CHECK, "filme exportado", &detail, p)
        .on_hover_text(path);
    let mut open_it = false;
    let mut reveal = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::kit::quiet(ui, Some(crate::icons::EXTERNAL_LINK), "abrir", p).clicked() {
                open_it = true;
            }
            if crate::kit::quiet(ui, Some(crate::icons::FOLDER_OPEN), "mostrar na pasta", p)
                .clicked()
            {
                reveal = true;
            }
        });
    });
    if open_it {
        let _ = open::that(file);
    }
    if reveal {
        let _ = open::that(file.parent().unwrap_or(file));
    }
}

fn bar_frame(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg_secondary)
        .inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 2,
            bottom: 2,
        })
}

fn text_tab(ui: &mut egui::Ui, label: &str, on: bool, p: Palette) -> egui::Response {
    let font = if on {
        crate::kit::medium(11.5)
    } else {
        FontId::proportional(11.5)
    };
    let g = ui.fonts_mut(|f| {
        f.layout_no_wrap(label.to_string(), font, if on { p.text } else { p.muted })
    });
    let w = g.size().x + 16.0;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 22.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return r;
    }
    if r.hovered() && !on {
        ui.painter()
            .rect_filled(rect.shrink2(egui::vec2(0.0, 2.0)), 5.0, p.bg_hover);
    }
    let pos = egui::pos2(
        rect.center().x - g.size().x / 2.0,
        rect.center().y - g.size().y / 2.0 - 1.0,
    );
    ui.painter()
        .galley(pos, g, if on { p.text } else { p.muted });
    if on {
        let u = Rect::from_min_max(
            egui::pos2(rect.left() + 4.0, rect.bottom() - 2.0),
            egui::pos2(rect.right() - 4.0, rect.bottom()),
        );
        ui.painter().rect_filled(u, 1.0, p.accent);
    }
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// The checkerboard of a compositor: two quiet paper greys under the picture.
fn checker(painter: &egui::Painter, rect: Rect, p: Palette) {
    let cell = 16.0;
    let a = mix(p.bg, p.text, 0.035);
    let b = mix(p.bg, p.text, 0.075);
    painter.rect_filled(rect, 0.0, a);
    let cols = (rect.width() / cell).ceil() as i32;
    let rows = (rect.height() / cell).ceil() as i32;
    for y in 0..rows {
        for x in 0..cols {
            if (x + y) % 2 == 0 {
                continue;
            }
            let min = rect.min + egui::vec2(x as f32 * cell, y as f32 * cell);
            let c = Rect::from_min_size(min, egui::vec2(cell, cell));
            painter.rect_filled(c.intersect(rect), 0.0, b);
        }
    }
}

fn draw_texture(painter: &egui::Painter, rect: Rect, tex: &egui::TextureHandle) {
    painter.add(
        egui::epaint::RectShape::filled(rect, 0.0, Color32::WHITE).with_texture(
            tex.id(),
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        ),
    );
}

fn to_comp(pos: egui::Pos2, frame: Rect, w: f32, h: f32) -> [f32; 2] {
    let x = ((pos.x - frame.left()) / frame.width().max(1.0)).clamp(0.0, 1.0) * w;
    let y = ((pos.y - frame.top()) / frame.height().max(1.0)).clamp(0.0, 1.0) * h;
    [x, y]
}

fn to_screen(pt: [f32; 2], frame: Rect, w: f32, h: f32) -> egui::Pos2 {
    egui::pos2(
        frame.left() + pt[0] / w.max(1.0) * frame.width(),
        frame.top() + pt[1] / h.max(1.0) * frame.height(),
    )
}

fn nice_step(raw: f64) -> f64 {
    let raw = raw.max(1e-3);
    let mag = 10f64.powf(raw.log10().floor());
    let n = raw / mag;
    let m = if n <= 1.0 {
        1.0
    } else if n <= 2.0 {
        2.0
    } else if n <= 5.0 {
        5.0
    } else {
        10.0
    };
    (m * mag).max(1e-3)
}

fn tc(t: f64) -> String {
    let m = (t.max(0.0) / 60.0).floor() as i64;
    let s = t.max(0.0) - m as f64 * 60.0;
    format!("{m:02}:{s:05.2}")
}

fn push_preset(layer: &mut Layer, preset: EffectPreset) {
    let mut effect = preset.effect();
    if let Effect::TornEdges { settings } = &mut effect {
        if let Some((ink, paper)) = layer.effects.iter().find_map(|e| match e {
            Effect::Halftone { settings } => Some((settings.ink, settings.paper)),
            _ => None,
        }) {
            settings.ink = ink;
            settings.paper = paper;
        }
    }
    layer.effects.push(effect);
}

fn blend_label(b: Blend) -> &'static str {
    match b {
        Blend::Normal => "normal",
        Blend::Add => "somar",
        Blend::Screen => "tela",
        Blend::Multiply => "multiplicar",
        Blend::Overlay => "sobrepor",
    }
}

fn effect_controls(ui: &mut egui::Ui, e: &mut Effect, salt: usize, p: Palette) -> bool {
    let mut changed = false;
    match e {
        Effect::Blur { radius } => {
            if ui
                .add(egui::DragValue::new(radius).range(0.0..=80.0).suffix(" px"))
                .changed()
            {
                changed = true;
            }
        }
        Effect::Glow {
            radius, intensity, ..
        } => {
            if ui
                .add(egui::DragValue::new(radius).range(0.0..=80.0).suffix(" px"))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::DragValue::new(intensity).range(0.0..=3.0).speed(0.02))
                .changed()
            {
                changed = true;
            }
        }
        Effect::Shadow { radius, dx, dy, .. } => {
            if ui
                .add(egui::DragValue::new(radius).range(0.0..=80.0).suffix(" px"))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::DragValue::new(dx).range(-200.0..=200.0).prefix("x "))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::DragValue::new(dy).range(-200.0..=200.0).prefix("y "))
                .changed()
            {
                changed = true;
            }
        }
        Effect::RimLight { settings } => {
            ui.label(
                RichText::new(format!(
                    "{:.0}° / {:.0}°",
                    settings.angle, settings.elevation
                ))
                .size(9.5)
                .color(p.faint),
            );
            if ui
                .add(
                    egui::DragValue::new(&mut settings.angle)
                        .range(0.0..=360.0)
                        .suffix("°"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::DragValue::new(&mut settings.elevation)
                        .range(-90.0..=90.0)
                        .suffix("°"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::DragValue::new(&mut settings.rim_width)
                        .range(1.0..=80.0)
                        .prefix("w ")
                        .suffix(" px"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::DragValue::new(&mut settings.intensity)
                        .range(0.0..=3.0)
                        .speed(0.02),
                )
                .changed()
            {
                changed = true;
            }
            let mut c = settings.rim_color;
            if color_edit(ui, &mut c) {
                settings.rim_color = c;
                changed = true;
            }
            if ui
                .checkbox(&mut settings.flip_green, "normal DirectX")
                .on_hover_text("verde para baixo, como nos normal maps DirectX")
                .changed()
            {
                changed = true;
            }
            if ui.checkbox(&mut settings.flip, "inverter lado").changed() {
                changed = true;
            }
            if ui.checkbox(&mut settings.shadow, "sombra").changed() {
                changed = true;
            }
        }
        Effect::Halftone { settings } => {
            if ui
                .add(
                    egui::DragValue::new(&mut settings.size)
                        .range(1.0..=80.0)
                        .prefix("tam "),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::DragValue::new(&mut settings.contrast)
                        .range(0.0..=100.0)
                        .prefix("cont "),
                )
                .changed()
            {
                changed = true;
            }
        }
        Effect::TornEdges { .. } => {}
    }
    // the two print filters carry their ink and paper below the numbers, so
    // the row above stays readable
    match e {
        Effect::Halftone { settings } => {
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt(("cinema-pattern", salt))
                    .width(78.0)
                    .selected_text(settings.pattern.label())
                    .show_ui(ui, |ui| {
                        for pattern in techne_core::halftone::Pattern::ALL {
                            if ui
                                .selectable_label(settings.pattern == pattern, pattern.label())
                                .clicked()
                            {
                                settings.pattern = pattern;
                                changed = true;
                            }
                        }
                    });
                let mut ink = settings.ink;
                if color_edit(ui, &mut ink) {
                    settings.ink = ink;
                    changed = true;
                }
                let mut paper = settings.paper;
                if color_edit(ui, &mut paper) {
                    settings.paper = paper;
                    changed = true;
                }
                ui.label(RichText::new("tinta / papel").size(9.5).color(p.faint));
            });
        }
        Effect::TornEdges { settings } => {
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::DragValue::new(&mut settings.balance)
                            .range(0.0..=100.0)
                            .prefix("bal ")
                            .speed(0.5),
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .add(
                        egui::DragValue::new(&mut settings.smoothness)
                            .range(0.0..=50.0)
                            .prefix("suav ")
                            .speed(0.3),
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .add(
                        egui::DragValue::new(&mut settings.contrast)
                            .range(0.0..=50.0)
                            .prefix("cont ")
                            .speed(0.3),
                    )
                    .changed()
                {
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("cores").size(10.0).color(p.faint));
                let mut ink = settings.ink;
                if color_edit(ui, &mut ink) {
                    settings.ink = ink;
                    changed = true;
                }
                let mut paper = settings.paper;
                if color_edit(ui, &mut paper) {
                    settings.paper = paper;
                    changed = true;
                }
                ui.label(RichText::new("tinta / papel").size(9.5).color(p.faint));
            });
        }
        _ => {}
    }
    changed
}

impl Cinema {
    fn top_bar(&mut self, ui: &mut egui::Ui, p: Palette) -> TopAction {
        let mut act = TopAction::default();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            crate::studios::chrome::menu(ui, "arquivo", p, |ui| {
                if crate::kit::menu_item(ui, crate::icons::PLUS, "nova composição", p) {
                    act.new_comp = true;
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(
                    ui,
                    crate::icons::UPLOAD,
                    "importar .ecproj (EffectCraft)",
                    p,
                ) {
                    act.import_ecproj = true;
                }
                if crate::kit::menu_item(
                    ui,
                    crate::icons::EXTERNAL_LINK,
                    "exportar .ecproj (EffectCraft)",
                    p,
                ) {
                    act.export_ecproj = true;
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(ui, crate::icons::FOLDER_OPEN, "abrir .tcinema", p) {
                    act.open_native = true;
                }
                if crate::kit::menu_item(ui, crate::icons::SAVE, "salvar .tcinema", p) {
                    act.save_native = true;
                }
                if self.rel.is_some()
                    && crate::kit::menu_item(ui, crate::icons::SAVE, "salvar composição", p)
                {
                    act.save = true;
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(ui, crate::icons::DOWNLOAD, "baixar vídeo…", p) {
                    self.downloads.open_video();
                }
                if !self.project_rows.is_empty() {
                    crate::kit::menu_sep(ui, p);
                    for row in &self.project_rows {
                        if ui
                            .selectable_label(
                                self.rel.as_deref() == Some(row.rel.as_str()),
                                &row.name,
                            )
                            .clicked()
                        {
                            act.open_project = Some(row.rel.clone());
                        }
                    }
                }
            });
            crate::studios::chrome::menu(ui, "editar", p, |ui| {
                if crate::kit::menu_entry(
                    ui,
                    crate::icons::UNDO_2,
                    "desfazer",
                    "⌘Z",
                    self.can_undo(),
                    false,
                    p,
                ) {
                    act.undo = true;
                }
                if crate::kit::menu_entry(
                    ui,
                    crate::icons::REDO_2,
                    "refazer",
                    "⌘⇧Z",
                    self.can_redo(),
                    false,
                    p,
                ) {
                    act.redo = true;
                }
            });
            crate::studios::chrome::menu(ui, "camada", p, |ui| {
                if crate::kit::menu_item(ui, crate::icons::TYPE, "texto", p) {
                    act.add = Some(LayerKind::Text {
                        text: TextSpec::default(),
                    });
                }
                if crate::kit::menu_item(ui, crate::icons::SQUARE, "sólido", p) {
                    act.add = Some(LayerKind::Solid {
                        color: [0.1, 0.1, 0.12],
                    });
                }
                if crate::kit::menu_item(ui, crate::icons::PENTAGON, "forma", p) {
                    act.add = Some(LayerKind::Shape {
                        shape: ShapeSpec::default(),
                    });
                }
                if crate::kit::menu_item(ui, crate::icons::IMAGE, "imagem…", p) {
                    if let Some(f) = rfd::FileDialog::new()
                        .add_filter("imagens", &["png", "jpg", "jpeg", "webp", "gif"])
                        .pick_file()
                    {
                        act.add = Some(LayerKind::Image {
                            path: f.to_string_lossy().into_owned(),
                        });
                    }
                }
                if crate::kit::menu_item(ui, crate::icons::FILM, "vídeo…", p) {
                    if let Some(f) = rfd::FileDialog::new()
                        .add_filter("vídeos", &["mp4", "mov", "mkv", "webm", "m4v"])
                        .pick_file()
                    {
                        act.add = Some(LayerKind::Video {
                            path: f.to_string_lossy().into_owned(),
                        });
                    }
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(ui, crate::icons::COPY, "duplicar camada", p) {
                    act.duplicate = true;
                }
                if crate::kit::menu_item(ui, crate::icons::TRASH_2, "apagar camada", p) {
                    act.delete = true;
                }
            });
            crate::studios::chrome::menu(ui, "efeito", p, |ui| {
                for preset in EffectPreset::ALL {
                    if crate::kit::menu_item(ui, preset.icon(), preset.label(), p) {
                        act.effect = Some(preset.effect());
                    }
                }
            });
            crate::studios::chrome::menu(ui, "motion", p, |ui| {
                if crate::kit::menu_item(ui, crate::icons::SPLINE, "curva e resposta (EaseIt)", p) {
                    act.motion_tab = Some(Tab::Curve);
                }
                if crate::kit::menu_item(
                    ui,
                    crate::icons::ALIGN_CENTER,
                    "alinhar e distribuir (AlignIt)",
                    p,
                ) {
                    act.motion_tab = Some(Tab::Align);
                }
                if crate::kit::menu_item(ui, crate::icons::SPARKLES, "presets rápidos (QuickIt)", p)
                {
                    act.motion_tab = Some(Tab::Quick);
                }
                if crate::kit::menu_item(ui, crate::icons::MAGNET, "batidas (BeatIt)", p) {
                    act.motion_tab = Some(Tab::Quick);
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(
                    ui,
                    crate::icons::ALIGN_CENTER,
                    "centralizar na composição",
                    p,
                ) {
                    act.align = Some(AlignEdge::Center);
                }
                if crate::kit::menu_item(ui, crate::icons::LAYOUT_TEMPLATE, "mesmo tamanho", p) {
                    act.match_size = true;
                }
                if crate::kit::menu_item(
                    ui,
                    crate::icons::FLIP_HORIZONTAL_2,
                    "espelhar na horizontal",
                    p,
                ) {
                    act.flip_h = true;
                }
            });
            crate::studios::chrome::menu(ui, "ver", p, |ui| {
                if crate::kit::menu_check(ui, self.safe, "área segura", p) {
                    self.safe = !self.safe;
                }
                if crate::kit::menu_check(ui, self.ruler, "régua", p) {
                    self.ruler = !self.ruler;
                }
                crate::kit::menu_sep(ui, p);
                if crate::kit::menu_item(ui, crate::icons::MAXIMIZE, "ajustar à janela", p) {
                    act.zoom = Some(1.0);
                }
                if crate::kit::menu_item(ui, crate::icons::ZOOM_IN, "50%", p) {
                    act.zoom = Some(0.5);
                }
                if crate::kit::menu_item(ui, crate::icons::ZOOM_IN, "100%", p) {
                    act.zoom = Some(1.0);
                }
            });
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);
            for w in Workspace::ALL {
                if text_tab(ui, w.label(), self.workspace == w, p).clicked() {
                    self.set_workspace(w);
                }
            }
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);
            for tool in Tool::ALL {
                if crate::kit::icon_button_sized(
                    ui,
                    tool.icon(),
                    tool.label(),
                    self.tool == tool,
                    p,
                    30.0,
                    13.0,
                )
                .clicked()
                {
                    self.tool = tool;
                }
            }
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::MAGNET,
                "ímã de snap",
                self.snap,
                p,
                30.0,
                13.0,
            )
            .clicked()
            {
                self.snap = !self.snap;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if self.busy() {
                    "renderizando…"
                } else {
                    "exportar MP4"
                };
                // one filled primary at a time: in the queue tab the primary
                // is the queue's own export button, not this one.
                let in_queue = self.bottom_tab == BottomTab::Queue;
                let clicked = if in_queue {
                    crate::kit::button(ui, Some(crate::icons::DOWNLOAD), label, p).clicked()
                } else {
                    crate::kit::primary_icon(ui, crate::icons::DOWNLOAD, label, p).clicked()
                };
                if clicked && !self.busy() {
                    act.export = true;
                }
                if self.rel.is_some() {
                    ui.label(
                        RichText::new(format!(
                            "{}×{} · {:.0} fps",
                            self.comp.width, self.comp.height, self.comp.fps
                        ))
                        .size(9.5)
                        .color(p.faint),
                    );
                }
            });
        });
        act
    }

    fn project_panel(&mut self, ui: &mut egui::Ui, p: Palette) -> Option<String> {
        let mut open = None;
        let mut new_comp = false;
        ui.horizontal(|ui| {
            crate::studios::chrome::panel_head(ui, Some(crate::icons::FILM), "projeto", p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::kit::icon_button_sized(
                    ui,
                    crate::icons::PLUS,
                    "nova composição",
                    false,
                    p,
                    20.0,
                    12.0,
                )
                .clicked()
                {
                    new_comp = true;
                }
            });
        });
        crate::kit::search_field(ui, &mut self.project_search, "buscar composição", p);
        ui.add_space(3.0);

        // the columns of the bin: name, type, size, duration
        let (head, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 15.0), Sense::hover());
        let mono = FontId::monospace(8.5);
        ui.painter().text(
            egui::pos2(head.left() + 6.0, head.center().y),
            egui::Align2::LEFT_CENTER,
            "nome",
            mono.clone(),
            p.faint,
        );
        ui.painter().text(
            egui::pos2(head.right() - 120.0, head.center().y),
            egui::Align2::LEFT_CENTER,
            "tipo",
            mono.clone(),
            p.faint,
        );
        ui.painter().text(
            egui::pos2(head.right() - 70.0, head.center().y),
            egui::Align2::LEFT_CENTER,
            "tamanho",
            mono.clone(),
            p.faint,
        );
        ui.painter().text(
            egui::pos2(head.right() - 8.0, head.center().y),
            egui::Align2::RIGHT_CENTER,
            "dur",
            mono,
            p.faint,
        );

        let q = self.project_search.trim().to_lowercase();
        let mut shown = 0;
        egui::ScrollArea::vertical()
            .id_salt("cinema-project")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for row in &self.project_rows {
                    if !q.is_empty()
                        && !row.name.to_lowercase().contains(&q)
                        && !row.rel.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    shown += 1;
                    let selected = self.rel.as_deref() == Some(row.rel.as_str());
                    let (rect, r) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 30.0),
                        Sense::click(),
                    );
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    if selected {
                        ui.painter().rect_filled(rect, 4.0, p.accent_soft);
                        ui.painter().rect_filled(
                            Rect::from_min_size(rect.min, egui::vec2(2.0, rect.height())),
                            1.0,
                            p.accent_strong,
                        );
                    } else if r.hovered() {
                        ui.painter().rect_filled(rect, 4.0, p.bg_hover);
                    }
                    let name_w = (rect.width() - 128.0).max(24.0);
                    let mut job = egui::text::LayoutJob::single_section(
                        row.name.clone(),
                        egui::TextFormat {
                            font_id: FontId::proportional(11.0),
                            color: if selected { p.text } else { p.muted },
                            ..Default::default()
                        },
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(name_w);
                    let g = ui.fonts_mut(|f| f.layout_job(job));
                    let cy = rect.center().y;
                    ui.painter().galley(
                        egui::pos2(rect.left() + 8.0, cy - g.size().y / 2.0),
                        g,
                        p.text,
                    );
                    let mono = FontId::monospace(8.5);
                    ui.painter().text(
                        egui::pos2(rect.right() - 120.0, cy),
                        egui::Align2::LEFT_CENTER,
                        row.kind,
                        mono.clone(),
                        p.faint,
                    );
                    let size = if row.width > 0 {
                        format!("{}×{}", row.width, row.height)
                    } else {
                        "-".into()
                    };
                    ui.painter().text(
                        egui::pos2(rect.right() - 70.0, cy),
                        egui::Align2::LEFT_CENTER,
                        size,
                        mono.clone(),
                        p.faint,
                    );
                    ui.painter().text(
                        egui::pos2(rect.right() - 8.0, cy),
                        egui::Align2::RIGHT_CENTER,
                        format!("{:.1}s", row.duration),
                        mono,
                        p.faint,
                    );
                    if r.clicked() {
                        open = Some(row.rel.clone());
                    }
                }
            });
        if shown == 0 {
            ui.add_space(6.0);
            ui.label(
                RichText::new(if q.is_empty() {
                    "nenhuma composição ainda."
                } else {
                    "nada com esse nome."
                })
                .size(10.5)
                .color(p.faint),
            );
            ui.label(
                RichText::new("crie uma nova ou importe um .ecproj.")
                    .size(9.5)
                    .color(p.faint),
            );
        }
        if new_comp {
            self.request_new_comp();
        }
        open
    }

    fn viewer_panel(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        if self.rel.is_none() {
            self.empty_state(ui, root, p);
            return;
        }
        egui::Panel::bottom(ui.scope_id().with("cinema-transport"))
            .exact_size(36.0)
            .show_separator_line(false)
            .frame(bar_frame(p))
            .show(ui, |ui| self.transport(ui, p));
        egui::Panel::top(ui.scope_id().with("cinema-viewer-bar"))
            .exact_size(28.0)
            .show_separator_line(false)
            .frame(bar_frame(p))
            .show(ui, |ui| self.viewer_bar(ui, p));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(mix(p.bg_secondary, p.text, 0.025)))
            .show(ui, |ui| self.picture(ui, root, p));
    }

    fn transport(&mut self, ui: &mut egui::Ui, p: Palette) {
        let total = self.comp.duration.max(0.1);
        let fps = self.comp.fps.max(1.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::SKIP_BACK,
                "início",
                false,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                self.time = 0.0;
                self.playing = false;
            }
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::CHEVRON_LEFT,
                "frame anterior",
                false,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                self.step_frames(-1);
            }
            if crate::kit::icon_button_sized(
                ui,
                if self.playing {
                    crate::icons::PAUSE
                } else {
                    crate::icons::PLAY
                },
                "tocar",
                self.playing,
                p,
                32.0,
                13.0,
            )
            .clicked()
            {
                self.playing = !self.playing;
                self.tick = Instant::now();
            }
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::CHEVRON_RIGHT,
                "frame seguinte",
                false,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                self.step_frames(1);
            }
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::SKIP_FORWARD,
                "fim",
                false,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                self.time = total;
                self.playing = false;
            }
            let w = (ui.available_width() - 252.0).max(80.0);
            let mut t = self.time;
            if ui
                .add_sized(
                    egui::vec2(w, 18.0),
                    egui::Slider::new(&mut t, 0.0..=total).show_value(false),
                )
                .changed()
            {
                self.time = t;
                self.playing = false;
            }
            ui.label(
                RichText::new(format!("{} / {}", tc(self.time), tc(total)))
                    .monospace()
                    .size(10.0)
                    .color(p.muted),
            );
            ui.label(
                RichText::new(format!(
                    "f {} / {}",
                    (self.time * fps).round() as i64,
                    (total * fps).round() as i64
                ))
                .monospace()
                .size(9.0)
                .color(p.faint),
            );
        });
    }

    fn viewer_bar(&mut self, ui: &mut egui::Ui, p: Palette) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::MINUS,
                "diminuir",
                false,
                p,
                20.0,
                11.0,
            )
            .clicked()
            {
                self.zoom = (self.zoom / 1.25).clamp(0.1, 8.0);
            }
            ui.label(
                RichText::new(format!("{:.0}%", self.zoom * 100.0))
                    .monospace()
                    .size(9.5)
                    .color(p.muted),
            )
            .on_hover_text("zoom relativo ao ajuste");
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::PLUS,
                "aumentar",
                false,
                p,
                20.0,
                11.0,
            )
            .clicked()
            {
                self.zoom = (self.zoom * 1.25).clamp(0.1, 8.0);
            }
            if crate::kit::quiet(ui, Some(crate::icons::MAXIMIZE), "ajustar", p).clicked() {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
            }
            if crate::kit::chip(ui, Some(crate::icons::FRAME), "seguro", self.safe, p).clicked() {
                self.safe = !self.safe;
            }
            if crate::kit::chip(ui, Some(crate::icons::RULER), "régua", self.ruler, p).clicked() {
                self.ruler = !self.ruler;
            }
            if crate::kit::chip(
                ui,
                Some(crate::icons::FRAME),
                self.proxy.label(),
                self.proxy.on(),
                p,
            )
            .on_hover_text("qualidade da prévia e do render: completo, 1/2 ou 1/4")
            .clicked()
            {
                self.set_proxy(self.proxy.next());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (pw, ph) = self.proxy.dims(self.comp.width, self.comp.height);
                let size = if self.proxy.on() {
                    format!(
                        "{}×{} · proxy {}×{}",
                        self.comp.width, self.comp.height, pw, ph
                    )
                } else {
                    format!("{}×{}", self.comp.width, self.comp.height)
                };
                ui.label(RichText::new(size).monospace().size(9.0).color(p.faint));
                ui.label(
                    RichText::new(format!("{} camadas", self.comp.layers.len()))
                        .size(9.0)
                        .color(p.faint),
                );
            });
        });
    }

    fn picture(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let stage = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(stage, 0.0, mix(p.bg_secondary, p.text, 0.035));
        let pad = if self.ruler { 18.0 } else { 8.0 };
        let max_w = (stage.width() - pad * 2.0).max(10.0);
        let max_h = (stage.height() - pad * 2.0).max(10.0);
        let fit = (max_w / self.comp.width.max(1) as f32)
            .min(max_h / self.comp.height.max(1) as f32)
            .max(0.001);
        let z = self.zoom.clamp(0.1, 8.0);
        let size = egui::vec2(
            self.comp.width as f32 * fit * z,
            self.comp.height as f32 * fit * z,
        );
        let center = stage.center() + self.pan;
        let frame = Rect::from_center_size(center, size);
        let painter = ui.painter().with_clip_rect(stage);

        let visible = frame.intersect(stage);
        if visible.width() > 0.0 && visible.height() > 0.0 {
            checker(&painter, visible, p);
        }
        if let Some((_, _, tex)) = &self.preview {
            draw_texture(&painter, frame, tex);
        } else {
            // the first frame is drawn on a worker now: say so while it comes
            let waiting = self.preview_job.is_some();
            painter.text(
                frame.center(),
                egui::Align2::CENTER_CENTER,
                if waiting { "desenhando…" } else { "sem quadro" },
                FontId::proportional(12.0),
                p.faint,
            );
        }
        painter.rect_stroke(
            frame,
            1.0,
            Stroke::new(1.0_f32, p.border_strong),
            egui::StrokeKind::Inside,
        );

        let resp = ui.interact(stage, ui.scope_id().with("cinema-stage"), Sense::click_and_drag());
        let comp_w = self.comp.width as f32;
        let comp_h = self.comp.height as f32;
        let pointer = resp.interact_pointer_pos();

        // pan with the hand, or with the middle button under any tool
        let middle = ui.input(|i| i.pointer.middle_down());
        if resp.dragged() && (self.tool == Tool::Hand || middle) {
            self.pan += resp.drag_delta();
        }
        // the wheel zooms the viewer
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                self.zoom = (self.zoom * (1.0 + scroll * 0.0015)).clamp(0.1, 8.0);
            }
        }

        // selection: the topmost layer under the click
        if resp.clicked() && self.tool == Tool::Select {
            if let Some(pos) = pointer {
                if frame.contains(pos) {
                    let pt = to_comp(pos, frame, comp_w, comp_h);
                    let mut hit = None;
                    for i in (0..self.comp.layers.len()).rev() {
                        let l = &self.comp.layers[i];
                        if !l.enabled || !l.active(self.time, self.comp.duration) {
                            continue;
                        }
                        let b = self.comp.layer_bounds(l, self.time, root);
                        if pt[0] >= b.left()
                            && pt[0] <= b.right()
                            && pt[1] >= b.top()
                            && pt[1] <= b.bottom()
                        {
                            hit = Some(i);
                            break;
                        }
                    }
                    if let Some(i) = hit {
                        self.selected = Some(i);
                        self.multi = self
                            .comp
                            .layers
                            .get(i)
                            .map(|l| vec![l.id])
                            .unwrap_or_default();
                        self.keysel = None;
                    }
                }
            }
        }

        // the drawing tools
        let mut draw_now = false;
        match self.tool {
            Tool::Text => {
                if resp.clicked() {
                    if let Some(pos) = pointer.filter(|p| frame.contains(*p)) {
                        self.add_text_at(to_comp(pos, frame, comp_w, comp_h));
                        self.tool = Tool::Select;
                        draw_now = true;
                    }
                }
            }
            // the engine has no bezier path yet: the pen drops a polygon
            Tool::Pen => {
                if resp.clicked() {
                    if let Some(pos) = pointer.filter(|p| frame.contains(*p)) {
                        self.add_shape_at(
                            ShapeKind::Polygon {
                                sides: 6,
                                radius: (comp_w.min(comp_h) * 0.08).max(24.0),
                            },
                            to_comp(pos, frame, comp_w, comp_h),
                        );
                        draw_now = true;
                    }
                }
            }
            Tool::Rect | Tool::Ellipse => {
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    if let Some(pos) = pointer.filter(|p| frame.contains(*p)) {
                        self.draw_start = Some(to_comp(pos, frame, comp_w, comp_h));
                    }
                }
                if resp.drag_stopped_by(egui::PointerButton::Primary) {
                    if let (Some(a), Some(pos)) = (self.draw_start.take(), pointer) {
                        let b = to_comp(pos, frame, comp_w, comp_h);
                        let w = (b[0] - a[0]).abs().max(8.0);
                        let h = (b[1] - a[1]).abs().max(8.0);
                        let center = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                        let kind = if self.tool == Tool::Rect {
                            ShapeKind::Rect { w, h, round: 0.0 }
                        } else {
                            ShapeKind::Ellipse { w, h }
                        };
                        self.add_shape_at(kind, center);
                        draw_now = true;
                    }
                }
            }
            Tool::Zoom => {
                if resp.clicked() {
                    let out = ui.input(|i| i.modifiers.alt);
                    self.zoom = (self.zoom * if out { 1.0 / 1.5 } else { 1.5 }).clamp(0.1, 8.0);
                }
            }
            Tool::Select | Tool::Hand => {}
        }

        // the ruler and the safe area
        if self.ruler {
            let step = nice_step(self.comp.width as f64 / 10.0) as f32;
            let mut x = 0.0;
            while x <= comp_w + 0.5 {
                let sx = frame.left() + x / comp_w * frame.width();
                let long = (x / step).round() as i64 % 5 == 0;
                painter.line_segment(
                    [
                        egui::pos2(sx, frame.top() - if long { 6.0 } else { 3.0 }),
                        egui::pos2(sx, frame.top()),
                    ],
                    Stroke::new(0.7_f32, p.faint),
                );
                x += step;
            }
            let mut y = 0.0;
            while y <= comp_h + 0.5 {
                let sy = frame.top() + y / comp_h * frame.height();
                let long = ((y / step).round() as i64) % 5 == 0;
                painter.line_segment(
                    [
                        egui::pos2(frame.left() - if long { 6.0 } else { 3.0 }, sy),
                        egui::pos2(frame.left(), sy),
                    ],
                    Stroke::new(0.7_f32, p.faint),
                );
                y += step;
            }
            painter.text(
                egui::pos2(frame.left() + 2.0, frame.top() - 15.0),
                egui::Align2::LEFT_TOP,
                "0",
                FontId::monospace(8.0),
                p.faint,
            );
            painter.text(
                egui::pos2(frame.right() - 2.0, frame.top() - 15.0),
                egui::Align2::RIGHT_TOP,
                format!("{}", self.comp.width),
                FontId::monospace(8.0),
                p.faint,
            );
        }
        if self.safe {
            let action = Rect::from_center_size(frame.center(), frame.size() * 0.9);
            let title = Rect::from_center_size(frame.center(), frame.size() * 0.8);
            painter.rect_stroke(
                action,
                0.0,
                Stroke::new(0.8_f32, p.accent_soft),
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                title,
                0.0,
                Stroke::new(0.7_f32, p.faint),
                egui::StrokeKind::Inside,
            );
        }

        // the selected layer's box, with four handles
        if let Some(i) = self.selected {
            if let Some(l) = self.comp.layers.get(i) {
                if l.enabled {
                    let b = self.comp.layer_bounds(l, self.time, root);
                    let min = to_screen([b.left(), b.top()], frame, comp_w, comp_h);
                    let max = to_screen([b.right(), b.bottom()], frame, comp_w, comp_h);
                    let br = Rect::from_min_max(min, max);
                    if br.width() > 1.0 && br.height() > 1.0 {
                        painter.rect_stroke(
                            br,
                            0.0,
                            Stroke::new(1.0_f32, p.accent_soft),
                            egui::StrokeKind::Inside,
                        );
                        for pt in [
                            br.left_top(),
                            br.right_top(),
                            br.left_bottom(),
                            br.right_bottom(),
                        ] {
                            painter.rect_filled(
                                Rect::from_center_size(pt, egui::vec2(4.0, 4.0)),
                                0.5,
                                p.accent_strong,
                            );
                        }
                    }
                }
            }
        }

        // the rubber band of a shape being drawn
        if let (Some(a), Some(pos)) = (self.draw_start, pointer) {
            let b = to_comp(pos, frame, comp_w, comp_h);
            let r = Rect::from_two_pos(
                to_screen(a, frame, comp_w, comp_h),
                to_screen(b, frame, comp_w, comp_h),
            );
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0_f32, p.accent_strong),
                egui::StrokeKind::Inside,
            );
        }

        if draw_now {
            self.playing = false;
        }
        if resp.hovered() {
            let icon = match self.tool {
                Tool::Hand => egui::CursorIcon::Grab,
                Tool::Zoom => egui::CursorIcon::ZoomIn,
                Tool::Text => egui::CursorIcon::Text,
                Tool::Rect | Tool::Ellipse | Tool::Pen => egui::CursorIcon::Crosshair,
                Tool::Select => egui::CursorIcon::Default,
            };
            ui.ctx().set_cursor_icon(icon);
        }
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut create = false;
        let mut footage = false;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.14).max(16.0));
            ui.label(crate::kit::icon(crate::icons::CLAPPERBOARD, 30.0).color(p.faint));
            ui.add_space(8.0);
            ui.label(
                RichText::new("composição")
                    .font(crate::kit::serif(26.0))
                    .color(p.text),
            );
            ui.add_space(3.0);
            ui.label(
                RichText::new("uma pilha de camadas com tempo, chaves e efeitos.")
                    .size(11.5)
                    .color(p.muted),
            );
            ui.add_space(16.0);
            egui::Frame::new()
                .fill(p.bg_secondary)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(10)
                .inner_margin(egui::Margin {
                    left: 18,
                    right: 18,
                    top: 14,
                    bottom: 14,
                })
                .show(ui, |ui| {
                    ui.set_width(430.0);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [54.0, 18.0],
                            egui::Label::new(RichText::new("nome").size(10.5).color(p.faint)),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_name)
                                .hint_text("composição")
                                .desired_width(300.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [54.0, 18.0],
                            egui::Label::new(RichText::new("tamanho").size(10.5).color(p.faint)),
                        );
                        ui.add(
                            egui::DragValue::new(&mut self.new_w)
                                .range(16..=7680)
                                .prefix("w "),
                        );
                        ui.label(RichText::new("×").size(10.0).color(p.faint));
                        ui.add(
                            egui::DragValue::new(&mut self.new_h)
                                .range(16..=4320)
                                .prefix("h "),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [54.0, 18.0],
                            egui::Label::new(RichText::new("tempo").size(10.5).color(p.faint)),
                        );
                        ui.add(
                            egui::DragValue::new(&mut self.new_fps)
                                .range(1.0..=120.0)
                                .suffix(" fps"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut self.new_dur)
                                .range(0.2..=3600.0)
                                .suffix(" s"),
                        );
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if crate::kit::primary(ui, "nova composição", p).clicked() {
                            create = true;
                        }
                        if crate::kit::button(
                            ui,
                            Some(crate::icons::FILM),
                            "nova a partir de footage",
                            p,
                        )
                        .clicked()
                        {
                            footage = true;
                        }
                    });
                });
            ui.add_space(12.0);
            ui.label(
                RichText::new("espaço toca · setas andam um frame · i/o marcam a camada · s salva")
                    .size(9.5)
                    .color(p.faint),
            );
        });
        if create {
            let name = self.new_name.clone();
            self.create(
                root,
                &name,
                self.new_w,
                self.new_h,
                self.new_fps,
                self.new_dur,
            );
        } else if footage {
            self.new_from_footage(root);
        }
    }

    fn right_panel(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) -> bool {
        let mut changed = false;
        egui::Panel::top(ui.scope_id().with("cinema-right-tabs"))
            .exact_size(26.0)
            .show_separator_line(false)
            .frame(bar_frame(p))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for tab in RightTab::ALL {
                        if text_tab(ui, tab.label(), self.right_tab == tab, p).clicked() {
                            self.right_tab = tab;
                        }
                    }
                });
            });
        egui::Panel::bottom(ui.scope_id().with("cinema-effects"))
            .resizable(true)
            .default_size(250.0)
            .min_size(120.0)
            .show_separator_line(true)
            .frame(panel_frame(p))
            .show(ui, |ui| {
                changed |= self.effects_panel(ui, p);
            });
        egui::CentralPanel::default()
            .frame(panel_frame(p))
            .show(ui, |ui| {
                if self.right_tab == RightTab::Preview {
                    self.preview_tab(ui, p);
                } else {
                    changed |= self.properties_tab(ui, root, p);
                }
            });
        changed
    }

    fn preview_tab(&mut self, ui: &mut egui::Ui, p: Palette) {
        if self.rel.is_none() {
            ui.label(
                RichText::new("nenhuma composição aberta")
                    .size(11.5)
                    .color(p.faint),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("crie uma no centro da tela ou abra uma no projeto.")
                    .size(10.0)
                    .color(p.faint),
            );
            return;
        }
        let avail = ui.available_width();
        let h = 172.0_f32.min(ui.available_height() * 0.5).max(70.0);
        let ratio = self.comp.width as f32 / self.comp.height.max(1) as f32;
        let mut w = h * ratio;
        if w > avail {
            w = avail;
        }
        let h = w / ratio.max(0.001);
        let (slot, _) = ui.allocate_exact_size(egui::vec2(avail, h), Sense::hover());
        let frame = Rect::from_center_size(slot.center(), egui::vec2(w, h));
        let painter = ui.painter().with_clip_rect(slot);
        let visible = frame.intersect(slot);
        if visible.width() > 0.0 && visible.height() > 0.0 {
            checker(&painter, visible, p);
        }
        if let Some((_, _, tex)) = &self.preview {
            draw_texture(&painter, frame, tex);
        }
        painter.rect_stroke(
            frame,
            1.0,
            Stroke::new(1.0_f32, p.border_strong),
            egui::StrokeKind::Inside,
        );

        ui.add_space(6.0);
        crate::kit::section(ui, "composição", p);
        let mut name = self.comp.name.clone();
        let mut w = self.comp.width as i32;
        let mut h = self.comp.height as i32;
        let mut fps = self.comp.fps;
        let mut dur = self.comp.duration;
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.add_sized(
                [44.0, 18.0],
                egui::Label::new(RichText::new("nome").size(10.0).color(p.faint)),
            );
            if ui
                .add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY))
                .changed()
            {
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.add_sized(
                [44.0, 18.0],
                egui::Label::new(RichText::new("tamanho").size(10.0).color(p.faint)),
            );
            if ui
                .add(egui::DragValue::new(&mut w).range(16..=7680).prefix("w "))
                .changed()
            {
                changed = true;
            }
            ui.label(RichText::new("×").size(10.0).color(p.faint));
            if ui
                .add(egui::DragValue::new(&mut h).range(16..=4320).prefix("h "))
                .changed()
            {
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.add_sized(
                [44.0, 18.0],
                egui::Label::new(RichText::new("tempo").size(10.0).color(p.faint)),
            );
            if ui
                .add(
                    egui::DragValue::new(&mut fps)
                        .range(1.0..=120.0)
                        .suffix(" fps"),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    egui::DragValue::new(&mut dur)
                        .range(0.2..=3600.0)
                        .suffix(" s"),
                )
                .changed()
            {
                changed = true;
            }
        });
        if changed {
            self.note_undo(
                ui.ctx()
                    .memory(|m| m.focused())
                    .unwrap_or_else(|| ui.scope_id().with("preview-props")),
            );
            self.comp.name = name;
            self.comp.width = w.clamp(16, 7680) as u32;
            self.comp.height = h.clamp(16, 4320) as u32;
            self.comp.fps = fps.clamp(1.0, 120.0);
            self.comp.duration = dur.clamp(0.2, 3600.0);
            self.cache.clear();
            self.bump();
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "{} camadas · {} marcas · {:.2} s",
                self.comp.layers.len(),
                self.comp.markers.len(),
                self.comp.duration
            ))
            .size(9.5)
            .color(p.faint),
        );
        ui.label(
            RichText::new(format!(
                "quadro {}",
                (self.time * self.comp.fps).round() as i64
            ))
            .monospace()
            .size(9.0)
            .color(p.faint),
        );
    }

    fn properties_tab(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            for tab in Tab::ALL {
                if text_tab(ui, tab.label(), self.tab == tab, p).clicked() {
                    self.tab = tab;
                }
            }
        });
        ui.add_space(2.0);
        let tab = self.tab;
        egui::ScrollArea::vertical()
            .id_salt("cinema-props")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                changed |= match tab {
                    Tab::Layer => self.layer_props(ui, p),
                    Tab::Curve => curve_tab(ui, self, p),
                    Tab::Align => align_panel(ui, self, root, p),
                    Tab::Quick => quick_panel(ui, self, p),
                    Tab::Light => {
                        let apply =
                            self.light
                                .ui(ui, p, root, crate::studios::light::Purpose::Motion);
                        if apply {
                            if let Some(i) = self.selected {
                                let settings = self.light.settings.clone();
                                self.push_undo();
                                if let Some(layer) = self.comp.layers.get_mut(i) {
                                    if let Some(Effect::RimLight { settings: s }) = layer
                                        .effects
                                        .iter_mut()
                                        .find(|e| matches!(e, Effect::RimLight { .. }))
                                    {
                                        *s = settings;
                                    } else {
                                        layer.effects.push(Effect::RimLight { settings });
                                    }
                                    self.light.status = "luz aplicada à camada".into();
                                    self.bump();
                                }
                            } else {
                                self.light.status = "escolha uma camada antes de aplicar".into();
                            }
                        }
                        false
                    }
                };
            });
        changed
    }

    fn layer_props(&mut self, ui: &mut egui::Ui, p: Palette) -> bool {
        let Some(i) = self.selected.filter(|i| *i < self.comp.layers.len()) else {
            ui.label(
                RichText::new("escolha uma camada na linha do tempo.")
                    .size(11.5)
                    .color(p.faint),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("as chaves aparecem no diamante ao lado de cada propriedade.")
                    .size(9.5)
                    .color(p.faint),
            );
            return false;
        };
        let mut layer = self.comp.layers[i].clone();
        let local = self.time - layer.start;
        let mut changed = false;
        let mut duplicate = false;
        let mut delete = false;

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("camada")
                    .font(crate::kit::medium(12.0))
                    .color(p.text),
            );
            if crate::kit::icon_button_sized(
                ui,
                if layer.enabled {
                    crate::icons::EYE
                } else {
                    crate::icons::EYE_OFF
                },
                if layer.enabled { "visível" } else { "oculta" },
                layer.enabled,
                p,
                20.0,
                12.0,
            )
            .clicked()
            {
                layer.enabled = !layer.enabled;
                changed = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} chaves", self.keys(i).len()))
                        .size(9.0)
                        .color(p.faint),
                );
            });
        });
        if ui
            .add(egui::TextEdit::singleline(&mut layer.name).desired_width(f32::INFINITY))
            .changed()
        {
            changed = true;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("mescla").size(10.5).color(p.faint));
            egui::ComboBox::from_id_salt("cinema-blend")
                .width(120.0)
                .selected_text(blend_label(layer.blend))
                .show_ui(ui, |ui| {
                    for b in [
                        Blend::Normal,
                        Blend::Add,
                        Blend::Screen,
                        Blend::Multiply,
                        Blend::Overlay,
                    ] {
                        if ui
                            .selectable_label(layer.blend == b, blend_label(b))
                            .clicked()
                        {
                            layer.blend = b;
                            changed = true;
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("entra").size(10.5).color(p.faint));
            if ui
                .add(
                    egui::DragValue::new(&mut layer.start)
                        .speed(0.02)
                        .suffix(" s"),
                )
                .changed()
            {
                changed = true;
            }
            ui.label(RichText::new("dura").size(10.5).color(p.faint));
            if ui
                .add(
                    egui::DragValue::new(&mut layer.out_point)
                        .speed(0.02)
                        .suffix(" s"),
                )
                .on_hover_text("0 = até o fim da composição")
                .changed()
            {
                changed = true;
            }
        });
        ui.add_space(4.0);
        if prop_f32(ui, "opacidade", &mut layer.opacity, local, p, 0.5) {
            changed = true;
        }
        if prop_vec2(ui, "posição", &mut layer.transform.position, local, p) {
            changed = true;
        }
        if prop_vec2(ui, "escala", &mut layer.transform.scale, local, p) {
            changed = true;
        }
        if prop_f32(ui, "rotação", &mut layer.transform.rotation, local, p, 0.2) {
            changed = true;
        }

        ui.add_space(4.0);
        match layer.kind.as_mut() {
            Some(LayerKind::Text { text }) => {
                crate::kit::section(ui, "texto", p);
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut text.text)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("corpo").size(10.5).color(p.faint));
                    if ui
                        .add(
                            egui::DragValue::new(&mut text.size)
                                .range(4.0..=600.0)
                                .suffix(" px"),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    egui::ComboBox::from_id_salt("cinema-font")
                        .width(86.0)
                        .selected_text(format!("{:?}", text.font))
                        .show_ui(ui, |ui| {
                            for f in [
                                FontFace::Regular,
                                FontFace::Medium,
                                FontFace::Bold,
                                FontFace::Italic,
                            ] {
                                if ui
                                    .selectable_label(text.font == f, format!("{f:?}"))
                                    .clicked()
                                {
                                    text.font = f;
                                    changed = true;
                                }
                            }
                        });
                });
                if color_edit(ui, &mut text.fill) {
                    changed = true;
                }
            }
            Some(LayerKind::Solid { color }) => {
                crate::kit::section(ui, "sólido", p);
                let mut c = [color[0], color[1], color[2], 1.0];
                if color_edit(ui, &mut c) {
                    *color = [c[0], c[1], c[2]];
                    changed = true;
                }
            }
            Some(LayerKind::Shape { shape }) => {
                crate::kit::section(ui, "forma", p);
                let current = match shape.kind {
                    ShapeKind::Rect { .. } => "retângulo",
                    ShapeKind::Ellipse { .. } => "elipse",
                    ShapeKind::Polygon { .. } => "polígono",
                    ShapeKind::Star { .. } => "estrela",
                };
                egui::ComboBox::from_id_salt("cinema-shape")
                    .width(150.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(current == "retângulo", "retângulo")
                            .clicked()
                        {
                            shape.kind = ShapeKind::Rect {
                                w: 400.0,
                                h: 200.0,
                                round: 0.0,
                            };
                            changed = true;
                        }
                        if ui.selectable_label(current == "elipse", "elipse").clicked() {
                            shape.kind = ShapeKind::Ellipse { w: 300.0, h: 300.0 };
                            changed = true;
                        }
                        if ui
                            .selectable_label(current == "polígono", "polígono")
                            .clicked()
                        {
                            shape.kind = ShapeKind::Polygon {
                                sides: 6,
                                radius: 180.0,
                            };
                            changed = true;
                        }
                        if ui
                            .selectable_label(current == "estrela", "estrela")
                            .clicked()
                        {
                            shape.kind = ShapeKind::Star {
                                points: 5,
                                outer: 200.0,
                                inner: 90.0,
                            };
                            changed = true;
                        }
                    });
                match &mut shape.kind {
                    ShapeKind::Rect { w, h, .. } => {
                        if ui
                            .add(egui::DragValue::new(w).range(1.0..=8000.0).prefix("w "))
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .add(egui::DragValue::new(h).range(1.0..=8000.0).prefix("h "))
                            .changed()
                        {
                            changed = true;
                        }
                    }
                    ShapeKind::Ellipse { w, h } => {
                        if ui
                            .add(egui::DragValue::new(w).range(1.0..=8000.0).prefix("w "))
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .add(egui::DragValue::new(h).range(1.0..=8000.0).prefix("h "))
                            .changed()
                        {
                            changed = true;
                        }
                    }
                    ShapeKind::Polygon { sides, radius } => {
                        if ui
                            .add(egui::DragValue::new(sides).range(3..=64).prefix("lados "))
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .add(
                                egui::DragValue::new(radius)
                                    .range(1.0..=4000.0)
                                    .prefix("raio "),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    }
                    ShapeKind::Star { outer, inner, .. } => {
                        if ui
                            .add(
                                egui::DragValue::new(outer)
                                    .range(1.0..=4000.0)
                                    .prefix("raio "),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .add(
                                egui::DragValue::new(inner)
                                    .range(0.1..=4000.0)
                                    .prefix("interno "),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    }
                }
                if color_edit(ui, &mut shape.fill) {
                    changed = true;
                }
            }
            Some(LayerKind::Image { path })
            | Some(LayerKind::Video { path })
            | Some(LayerKind::Audio { path }) => {
                crate::kit::section(ui, "arquivo", p);
                ui.label(RichText::new(path.as_str()).size(10.0).color(p.faint));
                if ui
                    .add(egui::TextEdit::singleline(path).desired_width(f32::INFINITY))
                    .changed()
                {
                    changed = true;
                }
            }
            None => {}
        }

        ui.add_space(6.0);
        crate::kit::hairline(ui, p);
        ui.horizontal(|ui| {
            if crate::kit::quiet(ui, Some(crate::icons::COPY), "duplicar", p).clicked() {
                duplicate = true;
            }
            if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "apagar", p).clicked() {
                delete = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("⌘D · delete").size(8.5).color(p.faint));
            });
        });

        if changed {
            self.note_undo(
                ui.ctx()
                    .memory(|m| m.focused())
                    .unwrap_or_else(|| ui.scope_id().with("layer-props")),
            );
            self.comp.layers[i] = layer;
            self.bump();
        }
        if duplicate {
            self.duplicate_layer();
        }
        if delete {
            self.delete_selected();
        }
        changed
    }

    fn effects_panel(&mut self, ui: &mut egui::Ui, p: Palette) -> bool {
        let mut changed = false;
        crate::studios::chrome::panel_head(ui, Some(crate::icons::SPARKLES), "efeitos", p);
        crate::kit::search_field(ui, &mut self.effect_search, "buscar efeito", p);
        ui.add_space(3.0);
        let q = self.effect_search.to_lowercase();
        let mut apply: Option<EffectPreset> = None;
        let mut apply_named: Option<String> = None;
        let mut delete_named: Option<String> = None;
        let mut save_named = false;
        let presets_snapshot = self.presets.all();
        let user_keys: Vec<String> = self
            .presets
            .user
            .iter()
            .map(|x| x.name.to_lowercase())
            .collect();
        let preset_name = &mut self.preset_name;
        let mut layer = self.selected.and_then(|i| self.comp.layers.get(i).cloned());
        egui::ScrollArea::vertical()
            .id_salt("cinema-effects-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for preset in EffectPreset::ALL {
                    if !preset.matches(&q) {
                        continue;
                    }
                    let (rect, r) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 24.0),
                        Sense::click(),
                    );
                    if r.hovered() {
                        ui.painter().rect_filled(rect, 4.0, p.bg_hover);
                    }
                    ui.painter().text(
                        egui::pos2(rect.left() + 4.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        preset.icon(),
                        crate::kit::icon_font(12.0),
                        p.muted,
                    );
                    ui.painter().text(
                        egui::pos2(rect.left() + 22.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        preset.label(),
                        FontId::proportional(11.0),
                        p.text,
                    );
                    ui.painter().text(
                        egui::pos2(rect.right() - 10.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        crate::icons::PLUS,
                        crate::kit::icon_font(11.0),
                        p.faint,
                    );
                    if r.on_hover_text(preset.hint()).clicked() {
                        apply = Some(preset);
                    }
                }
                if apply.is_none() && EffectPreset::ALL.iter().all(|p| !p.matches(&q)) {
                    ui.label(
                        RichText::new("nenhum efeito com esse nome.")
                            .size(10.0)
                            .color(p.faint),
                    );
                }
                ui.add_space(4.0);
                crate::kit::hairline(ui, p);
                if let Some(l) = layer.as_mut() {
                    ui.label(
                        RichText::new("na camada")
                            .font(crate::kit::medium(10.5))
                            .color(p.muted),
                    );
                    if l.effects.is_empty() {
                        ui.label(
                            RichText::new("sem efeitos. clique num acima para aplicar.")
                                .size(9.5)
                                .color(p.faint),
                        );
                    }
                    let mut remove = None;
                    for (ei, e) in l.effects.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(e.label()).size(10.5).color(p.text));
                            if crate::kit::icon_button_sized(
                                ui,
                                crate::icons::X,
                                "tirar",
                                false,
                                p,
                                18.0,
                                11.0,
                            )
                            .clicked()
                            {
                                remove = Some(ei);
                            }
                        });
                        if effect_controls(ui, e, ei, p) {
                            changed = true;
                        }
                        ui.add_space(2.0);
                    }
                    if let Some(k) = remove {
                        l.effects.remove(k);
                        changed = true;
                    }
                } else {
                    ui.label(
                        RichText::new("escolha uma camada para ver os efeitos dela.")
                            .size(9.5)
                            .color(p.faint),
                    );
                }

                // named presets: builtins plus what the person saved
                ui.add_space(6.0);
                crate::kit::hairline(ui, p);
                ui.label(
                    RichText::new("presets nomeados")
                        .font(crate::kit::medium(10.5))
                        .color(p.muted),
                );
                for preset in presets_snapshot.iter() {
                    let is_user = user_keys.contains(&preset.name.to_lowercase());
                    let (rect, r) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 22.0),
                        Sense::click(),
                    );
                    if r.hovered() {
                        ui.painter().rect_filled(rect, 4.0, p.bg_hover);
                    }
                    ui.painter().text(
                        egui::pos2(rect.left() + 4.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        &preset.name,
                        FontId::proportional(10.5),
                        p.text,
                    );
                    ui.painter().text(
                        egui::pos2(
                            rect.right() - if is_user { 24.0 } else { 8.0 },
                            rect.center().y,
                        ),
                        egui::Align2::RIGHT_CENTER,
                        format!(
                            "{} efeito{}",
                            preset.effects.len(),
                            if preset.effects.len() == 1 { "" } else { "s" }
                        ),
                        FontId::monospace(8.5),
                        p.faint,
                    );
                    if r.on_hover_text("aplicar à camada").clicked() {
                        apply_named = Some(preset.name.clone());
                    }
                    if is_user {
                        let xr = Rect::from_center_size(
                            egui::pos2(rect.right() - 10.0, rect.center().y),
                            egui::vec2(16.0, 16.0),
                        );
                        let x = ui.interact(
                            xr,
                            ui.scope_id().with(("preset-del", preset.name.as_str())),
                            Sense::click(),
                        );
                        ui.painter().text(
                            xr.center(),
                            egui::Align2::CENTER_CENTER,
                            crate::icons::X,
                            crate::kit::icon_font(10.0),
                            if x.hovered() { p.text } else { p.faint },
                        );
                        if x.on_hover_text("excluir preset").clicked() {
                            delete_named = Some(preset.name.clone());
                        }
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(preset_name)
                            .hint_text("nome do preset")
                            .desired_width(112.0),
                    );
                    if crate::kit::quiet(ui, Some(crate::icons::SAVE), "salvar efeitos", p)
                        .on_hover_text("guarda os efeitos da camada como preset nomeado")
                        .clicked()
                    {
                        save_named = true;
                    }
                });
            });
        if let Some(preset) = apply {
            if let Some(l) = layer.as_mut() {
                push_preset(l, preset);
                changed = true;
            }
        }
        if let Some(name) = apply_named {
            if let Some(l) = layer.as_mut() {
                if let Some(n) = self.presets.apply(&name, l) {
                    changed = true;
                    self.status = Some(format!(
                        "preset '{name}' aplicado ({n} efeito{}).",
                        if n == 1 { "" } else { "s" }
                    ));
                }
            } else {
                self.status = Some("escolha uma camada antes de aplicar um preset.".into());
            }
        }
        if let Some(name) = delete_named {
            if self.presets.delete_user(&name) {
                self.prefs_dirty = true;
                self.status = Some(format!("preset '{name}' excluído."));
            }
        }
        if save_named {
            let name = self.preset_name.clone();
            match layer.as_ref() {
                Some(l) => match self.presets.save_user(&name, &l.effects) {
                    Ok(()) => {
                        self.prefs_dirty = true;
                        self.preset_name.clear();
                        self.status = Some(format!("preset '{}' salvo.", name.trim()));
                    }
                    Err(e) => self.status = Some(e),
                },
                None => {
                    self.status = Some("escolha uma camada para salvar os efeitos dela.".into())
                }
            }
        }
        if changed {
            if let (Some(i), Some(l)) = (self.selected, layer) {
                self.note_undo(
                    ui.ctx()
                        .memory(|m| m.focused())
                        .unwrap_or_else(|| ui.scope_id().with("effects")),
                );
                self.comp.layers[i] = l;
                self.bump();
            }
        }
        changed
    }

    fn bottom_panel(&mut self, ui: &mut egui::Ui, p: Palette) -> bool {
        let mut export = false;
        egui::Panel::top(ui.scope_id().with("cinema-bottom-tabs"))
            .exact_size(26.0)
            .show_separator_line(false)
            .frame(bar_frame(p))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for tab in BottomTab::ALL {
                        if text_tab(ui, tab.label(), self.bottom_tab == tab, p).clicked() {
                            self.bottom_tab = tab;
                        }
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(panel_frame(p))
            .show(ui, |ui| match self.bottom_tab {
                BottomTab::Timeline => {
                    self.timeline(ui, p);
                }
                BottomTab::Queue => {
                    export = self.render_queue(ui, p);
                }
            });
        export
    }

    fn view_range(&self) -> (f64, f64) {
        let total = self.comp.duration.max(0.1);
        if self.tl_span <= 0.0 || self.tl_span >= total {
            (0.0, total)
        } else {
            let span = self.tl_span.clamp(0.05, total);
            let start = self.tl_start.clamp(0.0, (total - span).max(0.0));
            (start, start + span)
        }
    }

    fn zoom_timeline(&mut self, factor: f64) {
        let total = self.comp.duration.max(0.1);
        let (v0, v1) = self.view_range();
        let span = (v1 - v0).max(1e-3);
        let new_span = (span / factor).clamp(total / 64.0, total);
        if new_span >= total * 0.999 {
            self.tl_start = 0.0;
            self.tl_span = 0.0;
            return;
        }
        let center = if self.time >= v0 && self.time <= v1 {
            self.time
        } else {
            (v0 + v1) / 2.0
        };
        self.tl_start = (center - new_span / 2.0).clamp(0.0, (total - new_span).max(0.0));
        self.tl_span = new_span;
    }

    fn add_marker(&mut self) {
        let t = self.time.clamp(0.0, self.comp.duration);
        if self.comp.markers.iter().all(|m| (*m - t).abs() > 1e-4) {
            self.push_undo();
            self.comp.markers.push(t);
            self.comp
                .markers
                .sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            self.bump();
        }
    }

    fn timeline(&mut self, ui: &mut egui::Ui, p: Palette) -> bool {
        let mut changed = false;
        let mut add: Option<LayerKind> = None;
        let mut duplicate = false;
        let mut delete = false;
        let mut move_up = false;
        let mut move_down = false;
        let mut marker = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            egui::ComboBox::from_id_salt("cinema-add-layer")
                .width(84.0)
                .selected_text("+ camada")
                .show_ui(ui, |ui| {
                    if ui.selectable_label(false, "texto").clicked() {
                        add = Some(LayerKind::Text {
                            text: TextSpec::default(),
                        });
                    }
                    if ui.selectable_label(false, "sólido").clicked() {
                        add = Some(LayerKind::Solid {
                            color: [0.1, 0.1, 0.12],
                        });
                    }
                    if ui.selectable_label(false, "forma").clicked() {
                        add = Some(LayerKind::Shape {
                            shape: ShapeSpec::default(),
                        });
                    }
                    if ui.selectable_label(false, "imagem…").clicked() {
                        if let Some(f) = rfd::FileDialog::new()
                            .add_filter("imagens", &["png", "jpg", "jpeg", "webp", "gif"])
                            .pick_file()
                        {
                            add = Some(LayerKind::Image {
                                path: f.to_string_lossy().into_owned(),
                            });
                        }
                    }
                    if ui.selectable_label(false, "vídeo…").clicked() {
                        if let Some(f) = rfd::FileDialog::new()
                            .add_filter("vídeos", &["mp4", "mov", "mkv", "webm", "m4v"])
                            .pick_file()
                        {
                            add = Some(LayerKind::Video {
                                path: f.to_string_lossy().into_owned(),
                            });
                        }
                    }
                });
            ui.separator();
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::ARROW_UP,
                "subir",
                false,
                p,
                22.0,
                12.0,
            )
            .clicked()
            {
                move_up = true;
            }
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::ARROW_DOWN,
                "descer",
                false,
                p,
                22.0,
                12.0,
            )
            .clicked()
            {
                move_down = true;
            }
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::COPY,
                "duplicar",
                false,
                p,
                22.0,
                12.0,
            )
            .clicked()
            {
                duplicate = true;
            }
            if crate::kit::icon_button_sized(
                ui,
                crate::icons::TRASH_2,
                "apagar",
                false,
                p,
                22.0,
                12.0,
            )
            .clicked()
            {
                delete = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::kit::icon_button_sized(
                    ui,
                    crate::icons::ZOOM_IN,
                    "aproximar",
                    false,
                    p,
                    22.0,
                    12.0,
                )
                .clicked()
                {
                    self.zoom_timeline(1.6);
                }
                if crate::kit::quiet(ui, None, "ajustar", p).clicked() {
                    self.tl_span = 0.0;
                    self.tl_start = 0.0;
                }
                if crate::kit::icon_button_sized(
                    ui,
                    crate::icons::ZOOM_OUT,
                    "afastar",
                    false,
                    p,
                    22.0,
                    12.0,
                )
                .clicked()
                {
                    self.zoom_timeline(1.0 / 1.6);
                }
                if crate::kit::quiet(ui, Some(crate::icons::BOOKMARK_PLUS), "marcar", p).clicked() {
                    marker = true;
                }
                ui.label(
                    RichText::new(format!("{} camadas", self.comp.layers.len()))
                        .size(9.0)
                        .color(p.faint),
                );
            });
        });
        if let Some(k) = add {
            self.add_menu_layer(k);
            changed = true;
        }
        if move_up {
            self.move_layer(true);
            changed = true;
        }
        if move_down {
            self.move_layer(false);
            changed = true;
        }
        if duplicate {
            self.duplicate_layer();
            changed = true;
        }
        if delete {
            self.delete_selected();
            changed = true;
        }
        if marker {
            self.add_marker();
            changed = true;
        }
        crate::kit::hairline(ui, p);

        let full = ui.available_rect_before_wrap();
        if full.height() < 24.0 {
            return changed;
        }
        if self.rel.is_none() {
            ui.painter().text(
                full.center(),
                egui::Align2::CENTER_CENTER,
                "nenhuma composição",
                FontId::proportional(11.0),
                p.faint,
            );
            return changed;
        }

        let name_w = 178.0_f32.min(full.width() * 0.5);
        let split = full.left() + name_w;
        let ruler_h = 18.0;
        let ruler = Rect::from_min_max(full.min, egui::pos2(full.right(), full.top() + ruler_h));
        let tape = Rect::from_min_max(
            egui::pos2(split, full.top()),
            egui::pos2(full.right(), full.top() + ruler_h),
        );
        let rows = Rect::from_min_max(egui::pos2(full.left(), ruler.bottom()), full.max);
        let total = self.comp.duration.max(0.1);
        let (v0, v1) = self.view_range();
        let span = (v1 - v0).max(1e-3);
        let x_of = |t: f64| tape.left() + (((t - v0) / span).clamp(0.0, 1.0) as f32) * tape.width();
        let t_of = |x: f32| {
            (v0 + ((x - tape.left()) / tape.width().max(1.0)) as f64 * span).clamp(0.0, total)
        };

        ui.painter().rect_filled(full, 0.0, p.bg);
        ui.painter().rect_filled(ruler, 0.0, p.bg_secondary);
        ui.painter()
            .vline(split, full.y_range(), Stroke::new(1.0_f32, p.border));
        ui.painter().text(
            egui::pos2(full.left() + 6.0, ruler.center().y),
            egui::Align2::LEFT_CENTER,
            "camadas",
            FontId::proportional(8.0),
            p.faint,
        );

        let step = nice_step(span / (tape.width() / 78.0).max(2.0) as f64);
        let mut t = (v0 / step).floor() * step;
        while t <= v1 + 1e-6 {
            let x = x_of(t);
            ui.painter()
                .vline(x, ruler.y_range(), Stroke::new(0.6_f32, p.border));
            let label = if step < 1.0 {
                format!("{t:.1}s")
            } else {
                format!("{t:.0}s")
            };
            ui.painter().text(
                egui::pos2(x + 3.0, ruler.top() + 2.0),
                egui::Align2::LEFT_TOP,
                label,
                FontId::proportional(8.5),
                p.faint,
            );
            t += step;
        }
        for m in &self.comp.markers {
            if *m >= v0 && *m <= v1 {
                let x = x_of(*m);
                ui.painter()
                    .vline(x, ruler.y_range(), Stroke::new(0.8_f32, p.accent_soft));
                ui.painter().rect_filled(
                    Rect::from_center_size(
                        egui::pos2(x, ruler.bottom() - 2.0),
                        egui::vec2(3.0, 4.0),
                    ),
                    1.0,
                    p.accent_soft,
                );
            }
        }

        // drag the playhead from the ruler
        let rresp = ui.interact(ruler, ui.scope_id().with("cinema-ruler"), Sense::click_and_drag());
        if (rresp.clicked() || rresp.dragged())
            && rresp
                .interact_pointer_pos()
                .is_some_and(|pos| pos.x >= split)
        {
            if let Some(pos) = rresp.interact_pointer_pos() {
                let mut t = t_of(pos.x);
                if self.snap {
                    let fps = self.comp.fps.max(1.0);
                    t = (t * fps).round() / fps;
                    let reach = 10.0 / tape.width().max(1.0) as f64 * span;
                    if let Some(m) = self
                        .comp
                        .markers
                        .iter()
                        .copied()
                        .filter(|m| (m - t).abs() <= reach)
                        .min_by(|a, b| {
                            (a - t)
                                .abs()
                                .partial_cmp(&(b - t).abs())
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                    {
                        t = m;
                    }
                }
                self.time = t.clamp(0.0, total);
                self.playing = false;
            }
        }

        // rows: the layer stack, top layer first
        let row_h = 28.0;
        let n = self.comp.layers.len();
        let max_scroll = (n as f32 * row_h - rows.height()).max(0.0);
        if ui.rect_contains_pointer(rows) {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy.abs() > 0.1 {
                self.tl_scroll = (self.tl_scroll - dy).clamp(0.0, max_scroll);
            }
        }
        self.tl_scroll = self.tl_scroll.clamp(0.0, max_scroll);
        let mut pick_row: Option<(usize, bool)> = None;
        let mut pick_key: Option<(u64, Prop, usize, f64)> = None;
        let mut toggle_eye: Option<usize> = None;
        for vrow in 0..n {
            let i = n - 1 - vrow;
            let y = rows.top() + vrow as f32 * row_h - self.tl_scroll;
            if y + row_h < rows.top() || y > rows.bottom() {
                continue;
            }
            let l = &self.comp.layers[i];
            let selected = self.multi.contains(&l.id);
            let rr = Rect::from_min_max(
                egui::pos2(rows.left(), y),
                egui::pos2(rows.right(), (y + row_h - 2.0).min(rows.bottom())),
            );
            if rr.height() < 2.0 {
                continue;
            }
            let bar_area = Rect::from_min_max(
                egui::pos2(split + 4.0, rr.top()),
                egui::pos2(rr.right() - 4.0, rr.bottom()),
            );
            if selected {
                ui.painter().rect_filled(
                    Rect::from_min_max(rr.min, egui::pos2(split, rr.bottom())),
                    3.0,
                    p.accent_soft,
                );
                ui.painter().rect_filled(
                    Rect::from_min_size(rr.min, egui::vec2(2.0, rr.height())),
                    1.0,
                    p.accent_strong,
                );
            } else if ui.rect_contains_pointer(rr) {
                ui.painter().rect_filled(
                    Rect::from_min_max(rr.min, egui::pos2(split, rr.bottom())),
                    3.0,
                    p.bg_hover,
                );
            }
            let row_resp = ui.interact(rr, egui::Id::unique(("cinema-trow", l.id)), Sense::click());
            if row_resp.clicked() {
                let add_sel = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                pick_row = Some((i, add_sel));
            }
            let eye = Rect::from_center_size(
                egui::pos2(rr.left() + 14.0, rr.center().y),
                egui::vec2(24.0, 24.0),
            );
            let er = ui.interact(eye, egui::Id::unique(("cinema-eye", l.id)), Sense::click());
            ui.painter().text(
                eye.center(),
                egui::Align2::CENTER_CENTER,
                if l.enabled {
                    crate::icons::EYE
                } else {
                    crate::icons::EYE_OFF
                },
                crate::kit::icon_font(11.0),
                if l.enabled { p.muted } else { p.faint },
            );
            if er.clicked() {
                toggle_eye = Some(i);
            }
            let name = if l.name.is_empty() {
                l.kind.as_ref().map(LayerKind::label).unwrap_or("camada")
            } else {
                l.name.as_str()
            };
            let mut job = egui::text::LayoutJob::single_section(
                name.to_string(),
                egui::TextFormat {
                    font_id: FontId::proportional(10.0),
                    color: if selected { p.text } else { p.muted },
                    ..Default::default()
                },
            );
            job.wrap =
                egui::text::TextWrapping::truncate_at_width((split - rr.left() - 65.0).max(20.0));
            let g = ui.fonts_mut(|f| f.layout_job(job));
            ui.painter().galley(
                egui::pos2(rr.left() + 31.0, rr.center().y - g.size().y / 2.0),
                g,
                p.text,
            );
            ui.painter().text(
                egui::pos2(split - 6.0, rr.center().y),
                egui::Align2::RIGHT_CENTER,
                l.kind.as_ref().map(LayerKind::label).unwrap_or("?"),
                FontId::proportional(8.0),
                p.faint,
            );

            let a = x_of(l.start);
            let b = x_of(l.end(total));
            let clip = Rect::from_min_max(
                egui::pos2(a, bar_area.top()),
                egui::pos2(b.max(a + 2.0), bar_area.bottom()),
            );
            ui.painter().rect_filled(
                clip,
                2.0,
                if selected { p.accent_soft } else { p.bg_active },
            );
            if selected {
                ui.painter().rect_stroke(
                    clip,
                    2.0,
                    Stroke::new(1.0_f32, p.accent_strong),
                    egui::StrokeKind::Inside,
                );
            }
            for k in self.keys(i) {
                let x = x_of(l.start + k);
                if x < tape.left() - 2.0 || x > tape.right() + 2.0 {
                    continue;
                }
                let c = egui::pos2(x, bar_area.center().y);
                let here = self.keysel.is_some_and(|s| {
                    s.layer == l.id
                        && s.prop
                            .time(l, s.index)
                            .is_some_and(|t| (t - k).abs() < 1e-6)
                });
                let color = if here {
                    p.accent_strong
                } else if selected {
                    p.text
                } else {
                    p.muted
                };
                ui.painter().add(egui::epaint::PathShape::convex_polygon(
                    vec![
                        c + egui::vec2(0.0, -3.5),
                        c + egui::vec2(3.5, 0.0),
                        c + egui::vec2(0.0, 3.5),
                        c + egui::vec2(-3.5, 0.0),
                    ],
                    color,
                    Stroke::NONE,
                ));
                if here {
                    ui.painter()
                        .circle_stroke(c, 5.5, Stroke::new(0.9_f32, p.accent_soft));
                }
                let hit = Rect::from_center_size(c, egui::vec2(11.0, 11.0));
                if ui
                    .interact(
                        hit,
                        egui::Id::unique(("cinema-key", l.id, (k * 1000.0).round() as i64)),
                        Sense::click(),
                    )
                    .clicked()
                {
                    for prop in Prop::ALL {
                        if let Some(ki) = (0..prop.len_of(l))
                            .find(|ki| prop.time(l, *ki).is_some_and(|t| (t - k).abs() < 1e-6))
                        {
                            pick_key = Some((l.id, prop, ki, k));
                            break;
                        }
                    }
                }
            }
        }
        for m in &self.comp.markers {
            if *m >= v0 && *m <= v1 {
                let x = x_of(*m);
                ui.painter()
                    .vline(x, rows.y_range(), Stroke::new(0.5_f32, p.border));
            }
        }
        let play_x = x_of(self.time);
        ui.painter().vline(
            play_x,
            full.y_range(),
            Stroke::new(1.2_f32, p.accent_strong),
        );
        let top = egui::pos2(play_x, ruler.top() + 1.0);
        ui.painter().add(egui::epaint::PathShape::convex_polygon(
            vec![top, top + egui::vec2(4.5, 6.0), top + egui::vec2(-4.5, 6.0)],
            p.accent_strong,
            Stroke::NONE,
        ));
        if self.tl_scroll > 0.0 {
            ui.painter().text(
                egui::pos2(full.right() - 4.0, rows.bottom() - 2.0),
                egui::Align2::RIGHT_BOTTOM,
                "role para ver mais camadas",
                FontId::proportional(8.0),
                p.faint,
            );
        }

        if let Some(i) = toggle_eye {
            if self.comp.layers.get(i).is_some() {
                self.push_undo();
            }
            if let Some(l) = self.comp.layers.get_mut(i) {
                l.enabled = !l.enabled;
                self.bump();
            }
        }
        if let Some((i, add_sel)) = pick_row {
            if i < self.comp.layers.len() {
                let id = self.comp.layers[i].id;
                if add_sel {
                    if let Some(pos) = self.multi.iter().position(|x| *x == id) {
                        if self.multi.len() > 1 {
                            self.multi.remove(pos);
                        }
                    } else {
                        self.multi.push(id);
                    }
                } else {
                    self.multi = vec![id];
                }
                self.selected = Some(i);
            }
        }
        if let Some((layer_id, prop, index, local)) = pick_key {
            if let Some(i) = self.comp.layers.iter().position(|l| l.id == layer_id) {
                self.selected = Some(i);
                self.multi = vec![layer_id];
                self.keysel = Some(KeySel {
                    layer: layer_id,
                    prop,
                    index,
                });
                self.time = (self.comp.layers[i].start + local).clamp(0.0, self.comp.duration);
                self.tab = Tab::Curve;
                self.right_tab = RightTab::Properties;
            }
        }
        changed
    }

    fn render_queue(&mut self, ui: &mut egui::Ui, p: Palette) -> bool {
        let mut export = false;
        let mut add = false;
        let mut act: Option<QueueAct> = None;
        crate::studios::chrome::panel_head(ui, Some(crate::icons::FILM), "fila de renderização", p);
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let can_export = self.rel.is_some();
            let label = if self.busy() {
                "renderizando…"
            } else {
                "exportar MP4"
            };
            // the queue's export is the filled primary only while this tab is
            // the visible one; the top bar keeps the primary otherwise.
            let clicked = if self.bottom_tab == BottomTab::Queue {
                crate::kit::primary(ui, label, p).clicked()
            } else {
                crate::kit::quiet(ui, Some(crate::icons::DOWNLOAD), label, p).clicked()
            };
            if clicked && can_export {
                export = true;
            }
            if crate::kit::quiet(ui, Some(crate::icons::PLUS), "adicionar à fila", p)
                .on_hover_text("enfileira a composição aberta; o render começa quando chegar a vez")
                .clicked()
                && can_export
            {
                add = true;
            }
            let done = self
                .queue
                .jobs
                .iter()
                .filter(|j| j.status == JobStatus::Done)
                .count();
            let failed = self
                .queue
                .jobs
                .iter()
                .filter(|j| j.status == JobStatus::Failed)
                .count();
            let running = self
                .queue
                .jobs
                .iter()
                .filter(|j| j.status == JobStatus::Running)
                .count();
            let mut summary = String::new();
            if running > 0 {
                summary.push_str(&format!("{running} renderizando · "));
            }
            summary.push_str(&format!(
                "{} na fila · {done} prontos · {failed} falharam",
                self.queue.pending()
            ));
            ui.label(RichText::new(summary).size(9.0).color(p.faint));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (w, h) = self.proxy.dims(self.comp.width, self.comp.height);
                ui.label(
                    RichText::new(format!("{} · {}×{} · h.264", self.proxy.label(), w, h))
                        .monospace()
                        .size(9.0)
                        .color(p.faint),
                );
            });
        });
        ui.add_space(4.0);
        if self.queue.jobs.is_empty() {
            ui.label(
                RichText::new("fila vazia. exporte a composição aberta ou adicione-a à fila: os trabalhos ficam guardados no cofre e retomam ao abrir.")
                    .size(10.5)
                    .color(p.faint),
            );
            if add {
                self.enqueue_current();
            }
            return export;
        }
        egui::ScrollArea::vertical()
            .id_salt("cinema-queue-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for job in &self.queue.jobs {
                    let (row, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 30.0),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(row, 4.0, p.bg);
                    let (dw, dh) = job.dims();
                    let state = match job.status {
                        JobStatus::Queued => "na fila".to_string(),
                        JobStatus::Running => queue_running_label(job),
                        JobStatus::Done => "pronto".to_string(),
                        JobStatus::Failed => "falhou".to_string(),
                    };
                    let buttons_w = 92.0_f32;
                    ui.painter().text(
                        egui::pos2(row.left() + 8.0, row.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("#{} {}", job.id, job.name),
                        FontId::proportional(11.0),
                        p.text,
                    );
                    let mut spec = format!(
                        "{}×{} · {:.0} fps · {:.2} s · {} → {}",
                        dw,
                        dh,
                        job.fps,
                        job.duration,
                        job.proxy.label(),
                        job.output
                    );
                    if let Some(e) = &job.error {
                        spec.push_str(&format!(" · {e}"));
                    }
                    ui.painter().text(
                        egui::pos2(row.left() + 190.0, row.center().y),
                        egui::Align2::LEFT_CENTER,
                        spec,
                        FontId::monospace(8.5),
                        p.muted,
                    );
                    ui.painter().text(
                        egui::pos2(row.right() - buttons_w - 4.0, row.center().y),
                        egui::Align2::RIGHT_CENTER,
                        state,
                        FontId::proportional(9.5),
                        if job.status == JobStatus::Running {
                            p.accent_strong
                        } else if job.status == JobStatus::Failed {
                            p.text
                        } else {
                            p.faint
                        },
                    );
                    if job.status == JobStatus::Running {
                        // rail + fill: the rail shows where the bar ends
                        let rail = Rect::from_min_size(
                            egui::pos2(row.left() + 2.0, row.bottom() - 3.0),
                            egui::vec2(row.width() - 4.0, 1.5),
                        );
                        ui.painter().rect_filled(rail, 0.5, p.bg_active);
                        let f = crate::kit::clamp_fraction(job.progress);
                        if f > 0.0 {
                            let fill = Rect::from_min_size(
                                rail.min,
                                egui::vec2(rail.width() * f, rail.height()),
                            );
                            ui.painter().rect_filled(fill, 0.5, p.accent_strong);
                        }
                    }
                    let by = row.center().y;
                    let bx0 = row.right() - buttons_w + 4.0;
                    let btn =
                        |ui: &mut egui::Ui, idx: f32, icon: &str, enabled: bool| -> bool {
                            let rect = Rect::from_center_size(
                                egui::pos2(bx0 + 10.0 + idx * 22.0, by),
                                egui::vec2(20.0, 20.0),
                            );
                            let text = RichText::new(icon).font(crate::kit::icon_font(11.0)).color(
                                if enabled {
                                    p.muted
                                } else {
                                    p.faint.linear_multiply(0.5)
                                },
                            );
                            let r = ui.put(rect, egui::Button::new(text).frame(false));
                            enabled && r.clicked()
                        };
                    if btn(ui, 0.0, crate::icons::ARROW_UP, true) {
                        act = Some(QueueAct::Up(job.id));
                    }
                    if btn(ui, 1.0, crate::icons::ARROW_DOWN, true) {
                        act = Some(QueueAct::Down(job.id));
                    }
                    if btn(
                        ui,
                        2.0,
                        crate::icons::REFRESH_CW,
                        job.status != JobStatus::Running,
                    ) {
                        act = Some(QueueAct::Retry(job.id));
                    }
                    if btn(ui, 3.0, crate::icons::X, true) {
                        act = Some(QueueAct::Remove(job.id));
                    }
                }
            });
        match act {
            Some(QueueAct::Up(id)) => {
                if self.queue.reorder(id, -1) {
                    self.queue_dirty = true;
                }
            }
            Some(QueueAct::Down(id)) => {
                if self.queue.reorder(id, 1) {
                    self.queue_dirty = true;
                }
            }
            Some(QueueAct::Retry(id)) => {
                if self.queue.requeue(id) {
                    self.queue_dirty = true;
                    self.error = None;
                    self.status = Some(format!("#{id} voltou para a fila."));
                }
            }
            Some(QueueAct::Remove(id)) => {
                if self.queue.remove(id) {
                    self.queue_dirty = true;
                }
            }
            None => {}
        }
        if add {
            self.enqueue_current();
        }
        if let Some(path) = &self.last_export {
            ui.add_space(6.0);
            export_done_band(ui, path, p);
        }
        if let Some(status) = &self.status {
            ui.add_space(2.0);
            ui.label(RichText::new(status).size(9.5).color(p.muted));
        }
        export
    }
}

/// What a click on the render-queue rows asks for.
enum QueueAct {
    Up(u64),
    Down(u64),
    Retry(u64),
    Remove(u64),
}

/// Frames a running job still has to draw. The job stores the fraction; the
/// total is the same `ceil(duration × fps)` loop `export_scaled` runs (fps
/// clamped the same way), so the queue does not need a new field for it.
fn queue_frames_left(job: &RenderJob) -> u64 {
    let fps = job.fps.clamp(1.0, 120.0);
    let total = (job.duration.max(0.0) * fps).ceil().max(1.0) as u64;
    let done = (job.progress.clamp(0.0, 1.0) as f64 * total as f64).floor() as u64;
    total.saturating_sub(done)
}

/// The running row's text: "40% · faltam 72 quadros". The last frame says
/// "concluindo" instead of promising "faltam 0".
fn queue_running_label(job: &RenderJob) -> String {
    let pct = (job.progress.clamp(0.0, 1.0) * 100.0).round();
    match queue_frames_left(job) {
        0 => format!("{pct:.0}% · concluindo"),
        1 => format!("{pct:.0}% · falta 1 quadro"),
        n => format!("{pct:.0}% · faltam {n} quadros"),
    }
}

impl App {
    pub(crate) fn cinema_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        // Closing the window with a dirty composition asks first, instead of
        // writing it behind the person's back (or losing it).
        if ctx.input(|i| i.viewport().close_requested()) && st.cinema.unsaved() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            st.cinema.leave = Some(Leave::Quit);
        }
        let act = header(
            self,
            st,
            ui,
            "cinema studio",
            "composição, keyframes, motion design",
        );
        if act.back || act.notes {
            let door = if act.back { Leave::Home } else { Leave::Notes };
            if st.cinema.unsaved() {
                st.cinema.leave = Some(door);
            } else if act.back {
                st.kind = crate::studios::Kind::Home;
                return true;
            } else {
                return false;
            }
        }
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return true;
        };
        st.cinema.ensure_state_loaded(&root);
        st.cinema.poll_export(&root);
        st.cinema.sync_multi();
        if st.cinema.busy() {
            st.cinema.pump_queue(&root);
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        } else {
            st.cinema.pump_queue(&root);
        }
        if st.cinema.playing {
            let dt = st.cinema.tick.elapsed().as_secs_f64();
            st.cinema.tick = Instant::now();
            st.cinema.time += dt;
            if st.cinema.time >= st.cinema.comp.duration {
                st.cinema.time = 0.0;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        let ctx = ui.ctx().clone();
        st.cinema.shortcuts(&ctx, &root);
        st.cinema.ensure_preview(&ctx, &root);

        let left = if let Some(e) = &st.cinema.error {
            format!("erro · {e}")
        } else if let Some(s) = &st.cinema.status {
            s.clone()
        } else if st.cinema.rel.is_some() {
            format!(
                "{} · {}",
                st.cinema.comp.name,
                if st.cinema.dirty {
                    "não salvo"
                } else {
                    "salvo"
                }
            )
        } else {
            "nenhuma composição".into()
        };
        let mut top = TopAction::default();
        egui::Panel::top(ui.scope_id().with("cinema-top"))
            .exact_size(36.0)
            .show_separator_line(true)
            .frame(bar_frame(p))
            .show(ui, |ui| {
                top = st.cinema.top_bar(ui, p);
            });
        egui::Panel::bottom(ui.scope_id().with("cinema-status"))
            .exact_size(22.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.bg_secondary))
            .show(ui, |ui| {
                crate::studios::chrome::status_bar_hints(
                    ui,
                    &left,
                    &[("espaço", "play"), ("i·o", "in·out"), ("⌘D", "duplicar")],
                    p,
                );
            });
        let mut export = false;
        egui::Panel::bottom(ui.scope_id().with("cinema-bottom"))
            .resizable(true)
            .default_size(238.0)
            .min_size(150.0)
            .show_separator_line(true)
            .frame(panel_frame(p))
            .show(ui, |ui| {
                export = st.cinema.bottom_panel(ui, p);
            });
        let mut open_project = None;
        egui::Panel::left(ui.scope_id().with("cinema-project"))
            .resizable(true)
            .default_size(268.0)
            .min_size(190.0)
            .show_separator_line(true)
            .frame(panel_frame(p))
            .show(ui, |ui| {
                open_project = st.cinema.project_panel(ui, p);
            });
        let mut changed = false;
        egui::Panel::right(ui.scope_id().with("cinema-right"))
            .resizable(true)
            .default_size(324.0)
            .min_size(250.0)
            .show_separator_line(true)
            .frame(panel_frame(p))
            .show(ui, |ui| {
                changed |= st.cinema.right_panel(ui, &root, p);
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg))
            .show(ui, |ui| {
                st.cinema.viewer_panel(ui, &root, p);
            });

        if changed {
            st.cinema.bump();
        }
        if top.undo {
            st.cinema.undo();
        }
        if top.redo {
            st.cinema.redo();
        }
        if let Some(rel) = open_project {
            st.cinema.open(&root, &rel);
        }
        if let Some(kind) = top.add {
            st.cinema.add_menu_layer(kind);
        }
        if let Some(effect) = top.effect {
            st.cinema.apply_effect(effect);
        }
        if top.duplicate {
            st.cinema.duplicate_layer();
        }
        if top.delete {
            st.cinema.delete_selected();
        }
        if let Some(tab) = top.motion_tab {
            st.cinema.tab = tab;
            st.cinema.right_tab = RightTab::Properties;
        }
        if let Some(edge) = top.align {
            st.cinema.align(edge, &root);
        }
        if top.match_size {
            st.cinema.match_size(&root);
        }
        if top.flip_h {
            st.cinema.flip(true);
        }
        if let Some(z) = top.zoom {
            st.cinema.zoom = z;
            st.cinema.pan = Vec2::ZERO;
        }
        if top.new_comp {
            st.cinema.request_new_comp();
        }
        if top.save {
            if st.cinema.save_document(&root) {
                st.cinema.status = Some("composição salva.".into());
            }
        }
        if top.save_native {
            st.cinema.save_native(&root);
        }
        if top.open_native {
            st.cinema.open_native(&root);
        }
        if top.import_ecproj {
            st.cinema.import_ecproj();
        }
        if top.export_ecproj {
            st.cinema.export_ecproj(&root);
        }
        if top.export {
            export = true;
        }
        if export {
            st.cinema.request_export(&root);
        }
        // preferences (proxy, presets) and queue edits made in the panels
        if st.cinema.prefs_dirty || st.cinema.queue_dirty {
            st.cinema.save_state(&root);
        }

        let downloaded = st.cinema.downloads.ui(ui.ctx(), &root, p);
        if !downloaded.is_empty() {
            if let Some(v) = self.vault.as_mut() {
                v.rescan();
            }
            st.cinema.refresh(&root);
            let inside = downloaded
                .iter()
                .any(|path| path.strip_prefix(&root).is_ok());
            st.cinema.status = Some(if inside {
                "vídeo baixado e posto na mídia do cofre.".into()
            } else {
                "vídeo baixado para a pasta escolhida.".into()
            });
        }
        st.cinema.settle_undo_gesture(&ctx);
        if let Some(choice) = st.cinema.leave_dialog(&ctx, p) {
            match st.cinema.resolve_leave(choice, &root) {
                LeaveDone::Stay => {}
                LeaveDone::Home => st.kind = crate::studios::Kind::Home,
                LeaveDone::Notes => return false,
                LeaveDone::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
        st.cinema.new_comp_dialog(&ctx, p);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comp_com_tres() -> Cinema {
        let mut c = Cinema::default();
        c.comp = Comp::new("teste", 1080, 1920, 30.0, 5.0);
        for i in 0..3 {
            let n = c.comp.add(LayerKind::Shape {
                shape: ShapeSpec {
                    kind: ShapeKind::Rect {
                        w: 100.0,
                        h: 100.0,
                        round: 0.0,
                    },
                    ..Default::default()
                },
            });
            c.comp.layers[n].transform.position = Animated::new([500.0, 300.0 + i as f32 * 200.0]);
        }
        c.multi = c.comp.layers.iter().map(|l| l.id).collect();
        c.selected = Some(0);
        c
    }

    #[test]
    fn um_preset_escreve_chaves_com_curva() {
        let mut c = Cinema::default();
        c.comp = Comp::new("teste", 1080, 1920, 30.0, 5.0);
        let i = c.comp.add(LayerKind::Solid {
            color: [1.0, 1.0, 1.0],
        });
        c.selected = Some(i);
        c.multi = vec![c.comp.layers[i].id];
        c.quick = QuickPreset::Pop;
        c.apply_quick();
        let l = &c.comp.layers[i];
        assert_eq!(l.opacity.keys.len(), 2);
        assert_eq!(l.transform.scale.keys.len(), 2);
        assert!(
            l.transform.scale.keys[0].ease.is_some(),
            "a entrada guarda a curva"
        );
        assert!(l.opacity.keys[0].ease.is_some());
    }

    #[test]
    fn alinhar_e_distribuir_movem_as_camadas() {
        let d = tempfile::tempdir().unwrap();
        let mut c = comp_com_tres();
        c.align(AlignEdge::Left, d.path());
        for i in 0..3 {
            let b = c.comp.layer_bounds(&c.comp.layers[i], 0.0, d.path());
            assert!((b.left() - 0.0).abs() < 1e-3, "camada {i}: {b:?}");
        }
        c.distribute_axis(false, false, d.path());
        let a = c.comp.layer_bounds(&c.comp.layers[0], 0.0, d.path());
        let b = c.comp.layer_bounds(&c.comp.layers[1], 0.0, d.path());
        let e = c.comp.layer_bounds(&c.comp.layers[2], 0.0, d.path());
        let g1 = b.top() - a.bottom();
        let g2 = e.top() - b.bottom();
        assert!((g1 - g2).abs() < 1e-3, "vaos diferentes: {g1} / {g2}");
    }

    #[test]
    fn as_batidas_enchem_a_regua() {
        let mut c = Cinema::default();
        c.comp = Comp::new("batida", 1080, 1920, 30.0, 2.0);
        c.bpm = 120.0;
        c.make_beats();
        assert_eq!(c.comp.markers.len(), 5, "{:?}", c.comp.markers);
        assert!((c.comp.markers[0] - 0.0).abs() < 1e-6);
        assert!((c.comp.markers[4] - 2.0).abs() < 1e-6);
        c.beat_offset = 0.25;
        c.make_beats();
        assert!((c.comp.markers[0] - 0.25).abs() < 1e-6);
        assert!(c.comp.markers.len() < 5);
    }

    #[test]
    fn a_resposta_da_chave_chega_ao_desenho() {
        let mut c = Cinema::default();
        c.comp = Comp::new("teste", 64, 64, 30.0, 2.0);
        let i = c.comp.add(LayerKind::Solid {
            color: [1.0, 0.0, 0.0],
        });
        let l = &mut c.comp.layers[i];
        l.opacity.set(0.0, 0.0, Interp::Linear);
        l.opacity.set(0.5, 100.0, Interp::Linear);
        l.opacity.keys[1].response = Some(Response {
            amount: 30.0,
            frequency: 2.0,
            decay: 5.0,
            duration: 1.0,
            mode: ResponseMode::Oscillate,
        });
        let peak = (50..=120)
            .map(|n| l.opacity.at(n as f64 / 100.0))
            .fold(f32::MIN, f32::max);
        assert!(peak > 100.5, "a cauda deveria estourar a chave: {peak}");
    }

    #[test]
    fn criar_composicao_guarda_tamanho_duracao_e_salva() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cinema::default();
        c.create(d.path(), "estudo", 1920, 1080, 24.0, 3.5);
        assert_eq!(c.comp.width, 1920);
        assert_eq!(c.comp.height, 1080);
        assert!((c.comp.fps - 24.0).abs() < 1e-9);
        assert!((c.comp.duration - 3.5).abs() < 1e-9);
        assert!(c.rel.as_deref().is_some_and(|r| r.ends_with(".comp.json")));
        assert!(d.path().join(c.rel.as_deref().unwrap()).is_file());
    }

    #[test]
    fn o_projeto_lista_tipo_tamanho_e_duracao() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cinema::default();
        c.create(d.path(), "linha", 1280, 720, 30.0, 4.0);
        c.refresh(d.path());
        let row = c
            .project_rows
            .iter()
            .find(|r| r.name == "linha")
            .expect("a linha do projeto");
        assert_eq!(row.kind, "comp");
        assert_eq!((row.width, row.height), (1280, 720));
        assert!((row.duration - 4.0).abs() < 1e-9);
    }

    #[test]
    fn duplicar_e_apagar_camadas_mantem_a_selecao_valida() {
        let mut c = Cinema::default();
        c.comp = Comp::new("teste", 640, 360, 30.0, 5.0);
        c.comp.add(LayerKind::Solid {
            color: [1.0, 0.0, 0.0],
        });
        c.comp.add(LayerKind::Solid {
            color: [0.0, 1.0, 0.0],
        });
        c.selected = Some(0);
        c.multi = vec![c.comp.layers[0].id];
        c.duplicate_layer();
        assert_eq!(c.comp.layers.len(), 3);
        assert_eq!(c.selected, Some(1));
        c.delete_selected();
        assert_eq!(c.comp.layers.len(), 2);
        assert!(c.selected.is_some_and(|i| i < 2));
        assert_eq!(c.multi.len(), 1);
    }

    #[test]
    fn marcar_entrada_e_saida_usa_o_playhead() {
        let mut c = Cinema::default();
        c.comp = Comp::new("teste", 640, 360, 30.0, 5.0);
        c.comp.add(LayerKind::Solid {
            color: [1.0, 0.0, 0.0],
        });
        c.selected = Some(0);
        c.time = 1.5;
        c.mark_in();
        assert!((c.comp.layers[0].in_point - 1.5).abs() < 1e-9);
        c.time = 3.0;
        c.mark_out();
        assert!((c.comp.layers[0].out_point - 3.0).abs() < 1e-9);
    }

    #[test]
    fn o_catalogo_de_efeitos_filtra_pelo_nome() {
        assert!(EffectPreset::Blur.matches("blu"));
        assert!(EffectPreset::TornEdges.matches("rasgada"));
        assert!(!EffectPreset::Glow.matches("retícula"));
        assert_eq!(
            EffectPreset::ALL.iter().filter(|e| e.matches("")).count(),
            6
        );
    }

    #[test]
    fn o_workspace_render_abre_a_fila() {
        let mut c = Cinema::default();
        c.set_workspace(Workspace::Render);
        assert_eq!(c.bottom_tab, BottomTab::Queue);
        assert_eq!(c.right_tab, RightTab::Preview);
    }

    /// O `.tcinema` é pacote, não o JSON plano do `.comp.json`: ele precisa
    /// levar a curva de cada chave e os marcadores de batida pelo zip, que é
    /// o que a exportação para EffectCraft não guarda.
    #[test]
    fn o_pacote_tcinema_leva_camadas_chaves_e_marcadores() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cinema::default();
        c.create(d.path(), "curta de inverno", 1920, 1080, 30.0, 6.0);
        let i = c.comp.add(LayerKind::Solid {
            color: [0.1, 0.2, 0.3],
        });
        key_with_ease(
            &mut c.comp.layers[i].transform.position,
            0.0,
            [0.0, 540.0],
            Interp::EaseInOut,
            EaseCurve::EASE_IN_OUT,
        );
        key_with_ease(
            &mut c.comp.layers[i].transform.position,
            2.0,
            [1920.0, 540.0],
            Interp::EaseInOut,
            EaseCurve::BACK_OUT,
        );
        c.comp.markers = vec![0.0, 1.0, 2.0];

        let mut pkg = Package::new(
            Kind::Cinema,
            &c.comp.name,
            serde_json::to_value(&c.comp).unwrap(),
        );
        pkg = pkg.with_source("Filmes/curta-de-inverno.tcinema");
        let path = d.path().join("Filmes/curta-de-inverno.tcinema");
        pkg.save(&path).unwrap();

        let back = Package::load(&path).unwrap();
        assert_eq!(back.manifest.kind, Kind::Cinema);
        let comp: Comp = serde_json::from_value(back.content).unwrap();
        assert_eq!(comp.name, "curta de inverno");
        assert_eq!(comp.width, 1920);
        assert_eq!(comp.layers.len(), 1);
        assert_eq!(comp.markers, vec![0.0, 1.0, 2.0]);
        let keys = &comp.layers[0].transform.position.keys;
        assert_eq!(keys.len(), 2);
        assert!(
            keys.iter().all(|k| k.ease.is_some()),
            "a curva é o que o pacote existe para guardar"
        );

        // and the project bin reads the package without opening it
        c.refresh(d.path());
        let row = c
            .project_rows
            .iter()
            .find(|r| r.kind == "tcinema")
            .expect("o pacote aparece no projeto");
        assert_eq!((row.width, row.height), (1920, 1080));
        assert!((row.duration - 6.0).abs() < 1e-9);
    }

    fn cine_uma_camada() -> Cinema {
        let mut c = Cinema::default();
        c.comp = Comp::new("undo", 640, 360, 30.0, 5.0);
        let i = c.comp.add(LayerKind::Solid {
            color: [0.8, 0.2, 0.2],
        });
        c.comp.layers[i].transform.position = Animated::new([320.0, 180.0]);
        c.selected = Some(i);
        c.multi = vec![c.comp.layers[i].id];
        c
    }

    #[test]
    fn desfazer_e_refazer_transform_chave_e_efeito() {
        let mut c = cine_uma_camada();
        let original = c.comp.layers[0].transform.position.at(0.0);

        c.push_undo();
        c.comp.layers[0].transform.position = Animated::new([10.0, 20.0]);
        assert!(c.undo(), "há um passo para desfazer");
        assert_eq!(c.comp.layers[0].transform.position.at(0.0), original);
        assert!(c.redo(), "e o mesmo passo para refazer");
        assert_eq!(
            c.comp.layers[0].transform.position.at(0.0),
            [10.0, 20.0]
        );

        c.push_undo();
        key_with_ease(
            &mut c.comp.layers[0].opacity,
            0.0,
            0.0,
            Interp::EaseInOut,
            EaseCurve::EASE_IN_OUT,
        );
        key_with_ease(
            &mut c.comp.layers[0].opacity,
            1.0,
            100.0,
            Interp::EaseInOut,
            EaseCurve::EASE_IN_OUT,
        );
        assert_eq!(c.comp.layers[0].opacity.keys.len(), 2);
        assert!(c.undo());
        assert!(c.comp.layers[0].opacity.keys.is_empty(), "a chave sai");
        assert!(c.redo());
        assert_eq!(c.comp.layers[0].opacity.keys.len(), 2);
        assert!(c.comp.layers[0].opacity.keys[0].ease.is_some());

        c.apply_effect(EffectPreset::Blur.effect());
        assert_eq!(c.comp.layers[0].effects.len(), 1);
        assert!(c.undo());
        assert!(c.comp.layers[0].effects.is_empty(), "o efeito sai");
    }

    #[test]
    fn o_gesto_de_arrasto_e_um_passo_so_de_undo() {
        let mut c = cine_uma_camada();
        let id = egui::Id::unique("gesto-de-arrasto");
        c.note_undo(id);
        for x in 0..20 {
            c.comp.layers[0].transform.position = Animated::new([x as f32, 0.0]);
            c.note_undo(id);
        }
        assert_eq!(c.undo.len(), 1, "20 frames de arrasto = um desfazer");
        // the pointer came up: the next drag is its own step
        c.undo_gesture = None;
        c.note_undo(id);
        c.comp.layers[0].transform.position = Animated::new([99.0, 99.0]);
        assert_eq!(c.undo.len(), 2);
    }

    #[test]
    fn a_pilha_de_undo_guarda_so_as_ultimas_32_edicoes() {
        let mut c = cine_uma_camada();
        for n in 0..40 {
            c.comp.layers[0].name = format!("camada {n}");
            c.push_undo();
        }
        assert_eq!(c.undo.len(), 32);
        let mut steps = 0;
        while c.undo() {
            steps += 1;
        }
        assert_eq!(steps, 32);
    }

    #[test]
    fn desfazer_uma_exclusao_devolve_a_camada_e_a_selecao() {
        let mut c = cine_uma_camada();
        c.add_menu_layer(LayerKind::Solid {
            color: [0.2, 0.8, 0.2],
        });
        c.selected = Some(0);
        c.multi = vec![c.comp.layers[0].id];
        c.delete_selected();
        assert_eq!(c.comp.layers.len(), 1);
        assert!(c.undo());
        assert_eq!(c.comp.layers.len(), 2);
        assert!(c.selected.is_some());
    }

    /// If the write cannot happen (a plain file where the folder should be),
    /// the old document must survive whole and no temp file may be left.
    #[test]
    fn o_save_atomico_preserva_o_documento_antigo_quando_falha() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cinema::default();
        c.create(d.path(), "atomico", 640, 360, 30.0, 5.0);
        let rel = c.rel.clone().unwrap();
        let path = d.path().join(&rel);
        let before = std::fs::read_to_string(&path).unwrap();

        let blocker = d.path().join("blocker");
        std::fs::write(&blocker, "documento antigo").unwrap();
        c.rel = Some("blocker/novo.comp.json".into());
        assert!(!c.save_document(d.path()), "o save falha");
        assert_eq!(
            std::fs::read_to_string(&blocker).unwrap(),
            "documento antigo",
            "o arquivo no caminho continua inteiro"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);

        // the package takes the same road
        let pkg = Package::new(Kind::Cinema, "x", serde_json::json!({}));
        assert!(pkg.save(&blocker.join("filme.tcinema")).is_err());
        assert_eq!(std::fs::read_to_string(&blocker).unwrap(), "documento antigo");

        // an invalid old file is replaced whole by a valid one
        std::fs::write(&path, "lixo inválido").unwrap();
        c.rel = Some(rel.clone());
        assert!(c.save_document(d.path()));
        assert!(Comp::load(d.path(), &rel).is_ok());
        assert_ne!(std::fs::read_to_string(&path).unwrap(), "lixo inválido");

        let leftovers: Vec<_> = std::fs::read_dir(d.path().join("Filmes"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".techne-"))
            .collect();
        assert!(leftovers.is_empty(), "restos: {leftovers:?}");
    }

    #[test]
    fn o_dialogo_de_saida_salva_descarta_ou_cancela_sem_perder_estado() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cinema::default();
        c.create(d.path(), "dialogo", 640, 360, 30.0, 5.0);
        let rel = c.rel.clone().unwrap();
        let path = d.path().join(&rel);
        let baseline = std::fs::read_to_string(&path).unwrap();

        c.add_menu_layer(LayerKind::Solid {
            color: [0.1, 0.2, 0.9],
        });
        assert_eq!(c.comp.layers.len(), 1);
        assert!(c.dirty);

        c.leave = Some(Leave::Home);
        assert_eq!(
            c.resolve_leave(LeaveChoice::Cancel, d.path()),
            LeaveDone::Stay
        );
        assert!(c.leave.is_none(), "cancelar fecha o diálogo");
        assert!(c.dirty, "e mantém o trabalho");
        assert_eq!(c.comp.layers.len(), 1, "sem perder o estado");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), baseline);

        c.leave = Some(Leave::Home);
        assert_eq!(
            c.resolve_leave(LeaveChoice::Discard, d.path()),
            LeaveDone::Home
        );
        assert!(!c.dirty);
        assert!(c.discard, "o save automático fica proibido");
        c.save(d.path());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            baseline,
            "descartar não escreve"
        );

        c.bump();
        c.leave = Some(Leave::Notes);
        assert_eq!(
            c.resolve_leave(LeaveChoice::Save, d.path()),
            LeaveDone::Notes
        );
        assert!(!c.dirty);
        assert!(c.error.is_none(), "{:?}", c.error);
        let saved = std::fs::read_to_string(&path).unwrap();
        assert_ne!(saved, baseline);
        assert!(saved.contains("sólido") || saved.contains("camada"));
    }

    #[test]
    fn a_fila_de_render_persiste_e_retoma_ao_abrir() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cinema::default();
        c.create(d.path(), "curta", 1080, 1920, 30.0, 4.0);
        c.add_menu_layer(LayerKind::Solid {
            color: [1.0, 0.0, 0.0],
        });
        assert!(c.save_document(d.path()));
        let rel = c.rel.clone().unwrap();

        c.proxy = ProxyMode::Half;
        let a = c.enqueue_current().expect("a composição aberta entra na fila");
        c.proxy = ProxyMode::Off;
        let b = c.enqueue_current().unwrap();
        assert_eq!(c.queue.jobs.len(), 2);
        let (ja_comp, ja_output, ja_dims) = {
            let ja = c.queue.get(a).unwrap();
            (ja.comp.clone(), ja.output.clone(), ja.dims())
        };
        assert_eq!(ja_comp, rel);
        assert!(ja_output.ends_with("curta.mp4"));
        assert_eq!(
            ja_dims,
            (540, 960),
            "o job guarda o proxy do enfileiramento"
        );

        // simulate: first job running at 40%, second already done, app closes
        assert!(c.queue.start(a));
        assert!(c.queue.set_progress(a, 0.4));
        assert!(c.queue.mark_done(b));
        c.save_state(d.path());
        assert!(d.path().join(".obsidian/techne/cinema-queue.json").is_file());

        // another Cinema opens the same vault: the queue comes back
        let mut c2 = Cinema::default();
        c2.refresh(d.path());
        assert_eq!(c2.queue.jobs.len(), 2, "a fila é restaurada ao abrir");
        let ra = c2.queue.get(a).expect("o trabalho interrompido volta");
        assert_eq!(ra.status, JobStatus::Queued);
        assert_eq!(ra.progress, 0.0);
        assert_eq!(ra.proxy, ProxyMode::Half);
        assert_eq!(ra.output, ja_output);
        assert_eq!(c2.queue.next_queued().map(|j| j.id), Some(a));
        assert_eq!(c2.queue.get(b).unwrap().status, JobStatus::Done);

        // reordenar, re-executar e remover funcionam na fila restaurada
        assert!(c2.queue.requeue(b));
        assert_eq!(c2.queue.get(b).unwrap().status, JobStatus::Queued);
        let cid = c2
            .queue
            .enqueue(&c2.comp, &rel, "Filmes/outra.mp4", ProxyMode::Quarter);
        assert!(c2.queue.reorder(cid, -1));
        assert_eq!(c2.queue.jobs.iter().map(|j| j.id).collect::<Vec<_>>(), vec![a, cid, b]);
        assert!(c2.queue.remove(cid));
        assert_eq!(c2.queue.jobs.len(), 2);

        // the automatic save on leaving also writes prefs/queue
        c2.save_state(d.path());
        let mut c3 = Cinema::default();
        c3.refresh(d.path());
        assert_eq!(c3.queue.jobs.len(), 2);
        assert_eq!(c3.queue.get(b).unwrap().status, JobStatus::Queued);
    }

    #[test]
    fn o_proxy_reduz_a_previa_e_fica_persistido() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cinema::default();
        c.comp = Comp::new("proxy", 1080, 1920, 30.0, 2.0);
        assert_eq!(c.proxy, ProxyMode::Off);
        let full = c.preview_scale();
        let mut cache = RenderCache::default();
        let p_full = c
            .comp
            .render(d.path(), 0.0, full, &mut cache)
            .unwrap();
        assert_eq!((p_full.width(), p_full.height()), (720, 1280));

        c.set_proxy(ProxyMode::Half);
        assert!(c.prefs_dirty);
        assert!((c.preview_scale() - full / 2.0).abs() < 1e-6);
        let p_half = c
            .comp
            .render(d.path(), 0.0, c.preview_scale(), &mut cache)
            .unwrap();
        assert_eq!(
            (p_half.width(), p_half.height()),
            (360, 640),
            "proxy 1/2 reduz a prévia pela metade"
        );

        c.set_proxy(ProxyMode::Quarter);
        let p_q = c
            .comp
            .render(d.path(), 0.0, c.preview_scale(), &mut cache)
            .unwrap();
        assert_eq!((p_q.width(), p_q.height()), (180, 320));
        assert_eq!(c.proxy.dims(c.comp.width, c.comp.height), (270, 480));

        // the proxy choice is saved in the vault config and restored
        c.save_state(d.path());
        assert!(d.path().join(".obsidian/techne/cinema.json").is_file());
        let mut c2 = Cinema::default();
        c2.refresh(d.path());
        assert_eq!(c2.proxy, ProxyMode::Quarter);
        assert!((c2.preview_scale() - c.preview_scale()).abs() < 1e-9);

        // changing the proxy throws away the cached preview frame
        c2.revision = 7;
        c2.preview = None;
        c2.set_proxy(ProxyMode::Off);
        assert_eq!(c2.revision, 8);
        assert!(c2.preview.is_none());
        assert_eq!(c2.proxy, ProxyMode::Off);
    }

    #[test]
    fn a_curva_de_valor_edita_a_animacao_e_sobrevive_ao_salvar() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cinema::default();
        c.create(d.path(), "curva", 640, 360, 30.0, 2.0);
        let i = c.comp.add(LayerKind::Solid {
            color: [0.2, 0.4, 0.8],
        });
        c.selected = Some(i);
        c.multi = vec![c.comp.layers[i].id];
        {
            let layer = &mut c.comp.layers[i];
            layer.opacity.set(0.0, 0.0, Interp::EaseInOut);
            layer.opacity.set(1.0, 100.0, Interp::EaseInOut);
            layer.opacity.keys[0].ease = Some(EaseCurve::LINEAR);
        }
        assert!((c.comp.layers[i].opacity.at(0.25) - 25.0).abs() < 0.01);

        // open the value curve and pull the in/out handles of the segment
        c.push_undo();
        let mut curve = ValueCurve::from_animated(&c.comp.layers[i].opacity);
        assert_eq!(curve.len(), 2);
        assert!(curve.drag_handle(0, HandleSide::Out, 0.6, 0.0));
        assert!(curve.drag_handle(1, HandleSide::In, 0.4, 100.0));
        curve.apply_to(&mut c.comp.layers[i].opacity);

        let v = c.comp.layers[i].opacity.at(0.25);
        assert!(
            (v - curve.eval(0.25)).abs() < 0.05,
            "a animação segue a curva: {v} vs {}",
            curve.eval(0.25)
        );
        assert!(v < 20.0, "a entrada ficou lenta: {v}");
        let ease = c.comp.layers[i].opacity.keys[0].ease.expect("a curva vira ease");
        assert!(matches!(ease, EaseCurve::Bezier { .. }));
        assert!(c.undo(), "a edição é um passo de desfazer");
        assert!((c.comp.layers[i].opacity.at(0.25) - 25.0).abs() < 0.01);
        assert!(c.redo());

        // the response tail is kept when the curve is reapplied, and adding a
        // key in the middle really animates through it
        c.comp.layers[i].opacity.keys[1].response = Some(Response::default());
        let mut again = ValueCurve::from_animated(&c.comp.layers[i].opacity);
        let mid = again.add_key(0.5, 30.0);
        assert_eq!(mid, 1);
        again.apply_to(&mut c.comp.layers[i].opacity);
        assert_eq!(c.comp.layers[i].opacity.keys.len(), 3);
        let tail = c.comp.layers[i]
            .opacity
            .keys
            .iter()
            .find(|k| (k.time - 1.0).abs() < 1e-6)
            .and_then(|k| k.response);
        assert!(tail.is_some(), "a resposta da chave em 1.0 continua");
        let v_after = c.comp.layers[i].opacity.at(0.25);

        // and the edited curve survives saving and reopening the composition
        c.bump();
        assert!(c.save_document(d.path()));
        let rel = c.rel.clone().unwrap();
        let back = Comp::load(d.path(), &rel).unwrap();
        let v2 = back.layers[i].opacity.at(0.25);
        assert!((v2 - v_after).abs() < 0.05, "salvo: {v2} vs {v_after}");
        assert!((back.layers[i].opacity.at(0.5) - 30.0).abs() < 0.05);
        assert!((back.layers[i].opacity.at(0.25) - again.eval(0.25)).abs() < 0.05);

        // the editor selection resets when the layer has a hold key: guarded
        let mut h = ValueCurve::from_animated(&Animated::new(50.0f32));
        assert_eq!(h.len(), 1);
        h.add_key(1.0, 80.0);
        h.set_handle(0, HandleSide::Out, 0.4, 60.0);
        assert!(h.eval(0.4) > 55.0, "a alça puxa para cima: {}", h.eval(0.4));
    }

    #[test]
    fn os_presets_nomeados_persistem_e_aplicam_na_camada() {
        let d = tempfile::tempdir().unwrap();
        let mut c = cine_uma_camada();
        c.selected = Some(0);
        let effects = vec![EffectPreset::Blur.effect(), EffectPreset::Glow.effect()];
        c.presets.save_user("meu brilho", &effects).unwrap();
        assert!(c.presets.save_user("  ", &effects).is_err());
        assert!(c.presets.save_user("vazio", &[]).is_err());
        c.prefs_dirty = true;
        c.save_state(d.path());
        assert!(d.path().join(".obsidian/techne/cinema.json").is_file());

        // another session opens the same vault
        let mut c2 = Cinema::default();
        c2.comp = Comp::new("p", 640, 360, 30.0, 2.0);
        let j = c2.comp.add(LayerKind::Solid {
            color: [1.0, 1.0, 1.0],
        });
        c2.selected = Some(j);
        c2.refresh(d.path());
        assert!(c2.presets.is_user("meu brilho"));
        assert!(c2.presets.find("bruma").is_some(), "os builtins continuam");
        let n = c2.presets.apply("meu brilho", &mut c2.comp.layers[j]);
        assert_eq!(n, Some(2));
        assert_eq!(c2.comp.layers[j].effects.len(), 2);
        assert!(matches!(
            c2.comp.layers[j].effects[0],
            Effect::Blur { .. }
        ));
        assert!(matches!(
            c2.comp.layers[j].effects[1],
            Effect::Glow { .. }
        ));
        assert!(c2.presets.apply("não existe", &mut c2.comp.layers[j]).is_none());
        assert_eq!(c2.comp.layers[j].effects.len(), 2);

        // delete a user preset: persists; builtins cannot be deleted
        assert!(c2.presets.delete_user("meu brilho"));
        assert!(!c2.presets.delete_user("bruma"));
        c2.prefs_dirty = true;
        c2.save_state(d.path());
        let c3 = CinemaPrefs::load(d.path());
        assert!(c3.presets.find("meu brilho").is_none());
        assert!(c3.presets.user.is_empty());
        assert_eq!(c3.presets.find("zine").map(|p| p.effects.len()), Some(2));
    }

    #[test]
    fn arrastar_a_alca_no_editor_muda_a_curva() {
        let ctx = egui::Context::default();
        let app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        let p = app.palette;
        let mut curve = ValueCurve::new();
        curve.add_key(0.0, 0.0);
        curve.add_key(2.0, 100.0);
        let mut sel = Some(0usize);
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(300.0, 168.0));
        let screen = rect;
        // geometry mirrors value_curve_widget: plot = rect inset by 8, the
        // bounds of this curve are t max 2, v 0..100 → padding 25, t1 = 5
        let plot = Rect::from_min_max(
            rect.min + egui::vec2(8.0, 8.0),
            rect.max - egui::vec2(8.0, 8.0),
        );
        let map = |t: f64, v: f32| -> egui::Pos2 {
            egui::pos2(
                plot.left() + (t / 5.0) as f32 * plot.width(),
                plot.bottom() - ((v + 25.0) / 150.0) * plot.height(),
            )
        };
        let (ht, hv) = curve.default_handle_position(0, HandleSide::Out).unwrap();
        let from = map(ht, hv);
        let to = map(1.0, 80.0);
        let mut frame = |events: Vec<egui::Event>| -> bool {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut changed = false;
            let mut out = ctx.run_ui(input, |ui| {
                changed |= value_curve_widget(ui, &mut curve, &mut sel, 0.0, 5.0, p);
            });
            // no backend here to apply the font atlas delta
            out.textures_delta.clear();
            changed
        };
        let _ = frame(vec![egui::Event::PointerMoved(from)]);
        let _ = frame(vec![egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }]);
        let moved = frame(vec![egui::Event::PointerMoved(to)]);
        let _ = frame(vec![egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        let (at, av) = curve
            .handle_position(0, HandleSide::Out)
            .expect("arrastar a alça fantasma cria a alça explícita");
        assert!(moved, "o widget avisa que a curva mudou");
        assert!((at - 1.0).abs() < 0.06, "tempo da alça: {at}");
        assert!((av - 80.0).abs() < 4.0, "valor da alça: {av}");
        assert!(
            curve.eval(0.25) > 14.0,
            "a alça puxada para cima adianta a curva (reta = 12.5): {}",
            curve.eval(0.25)
        );
        assert_eq!(sel, Some(0));
    }

    #[test]
    fn a_previa_despremultiplica_o_alfa_do_pixmap() {
        // tiny-skia entrega premultiplicado; a textura quer alfa reto
        assert_eq!(preview_rgba(&[128, 64, 0, 128]), vec![255, 127, 0, 128]);
        assert_eq!(preview_rgba(&[0, 0, 0, 0]), vec![0, 0, 0, 0]);
        assert_eq!(preview_rgba(&[255, 255, 255, 255]), vec![255, 255, 255, 255]);
    }

    #[test]
    fn a_previa_desenha_fora_da_thread_e_so_troca_a_textura_quando_chega() {
        let d = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut c = Cinema::default();
        c.comp = Comp::new("previa", 640, 360, 30.0, 2.0);
        c.comp.add(LayerKind::Solid {
            color: [0.8, 0.2, 0.1],
        });
        c.rel = Some("Filmes/previa.comp.json".into());
        c.revision = 3;
        c.time = 0.5;
        c.ensure_preview(&ctx, d.path());
        assert_eq!(
            c.preview_job.as_ref().map(|j| j.key),
            Some((3, 0.5)),
            "o quadro vai para uma thread"
        );
        assert!(c.preview.is_none(), "a ui não espera o render");
        // o playhead anda enquanto o primeiro quadro desenha: não nasce um
        // segundo job atrás dele, e a textura só troca quando um quadro atual chega
        c.time = 1.0;
        c.ensure_preview(&ctx, d.path());
        assert!(c.preview.is_none());
        if let Some(job) = &c.preview_job {
            assert!(
                job.key == (3, 0.5) || job.key == (3, 1.0),
                "o quadro antigo é descartado antes de pedir o novo: {:?}",
                job.key
            );
        }
        let mut landed = false;
        for _ in 0..400 {
            c.poll_preview(&ctx);
            if let Some((r, t, _)) = &c.preview {
                if *r == 3 && (*t - 1.0).abs() < 1e-4 {
                    landed = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(10));
            c.ensure_preview(&ctx, d.path());
        }
        assert!(landed, "o quadro pedido chega pela thread e vira textura");
        assert!(c.preview_job.is_none());

        // Durante o play o relógio anda enquanto o quadro desenha: o quadro que
        // chega um passo atrás do playhead é mostrado (é o mais novo que há)
        // em vez de descartado, senão a prévia congelaria no play inteiro.
        c.playing = true;
        c.time = 1.5;
        c.ensure_preview(&ctx, d.path());
        let mut shown_while_playing = false;
        for _ in 0..400 {
            c.poll_preview(&ctx);
            if let Some((r, t, _)) = &c.preview {
                if *r == 3 && *t > 1.0 {
                    shown_while_playing = true;
                    break;
                }
            }
            c.time += 0.033;
            std::thread::sleep(Duration::from_millis(10));
            c.ensure_preview(&ctx, d.path());
        }
        assert!(
            shown_while_playing,
            "durante o play a prévia continua andando mesmo com o playhead à frente"
        );
    }

    #[test]
    fn a_fila_de_render_diz_quantos_quadros_faltam() {
        let comp = Comp::new("curta", 1080, 1920, 30.0, 4.0); // 120 quadros
        let mut q = RenderQueue::default();
        let id = q.enqueue(
            &comp,
            "Filmes/curta.comp.json",
            "Filmes/curta.mp4",
            ProxyMode::Off,
        );
        assert!(q.start(id));
        assert!(q.set_progress(id, 0.25));
        let job = q.get(id).unwrap();
        assert_eq!(queue_frames_left(job), 90);
        assert_eq!(queue_running_label(job), "25% · faltam 90 quadros");
        assert!(q.set_progress(id, 119.0 / 120.0));
        let job = q.get(id).unwrap();
        assert_eq!(queue_frames_left(job), 1);
        assert!(
            queue_running_label(job).contains("falta 1 quadro"),
            "{}",
            queue_running_label(job)
        );
        assert!(q.set_progress(id, 1.0));
        let job = q.get(id).unwrap();
        assert_eq!(queue_frames_left(job), 0);
        let label = queue_running_label(job);
        assert!(
            label.contains("concluindo") && !label.contains("faltam 0"),
            "faltam 0 não existe em ui: {label}"
        );
    }
}
