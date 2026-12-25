//! Audio studio: the session (tracks, clips, waveform, mixer), the library
//! and the old trim editor, the beat sequencer and the recorder.
//!
//! The heavy work is in `techne_core::daw`: WAV/RF64/AIFF reading, the peak
//! cache, the session model, MIDI and the sample-accurate mixer. This file
//! owns the window state and the transport; the tabs are in sibling modules.

mod arrange;
#[cfg(target_os = "macos")]
mod au_window;
mod beat_ui;
mod clip_ui;
mod mixer;
mod plugins_ui;
mod record_ui;
mod transcribe_ui;
mod waveform;

use crate::app::App;
use crate::studios::{header, Studio};
use crate::theme::Palette;
use eframe::egui;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};
use techne_core::daw::plugin::{FlNative, PluginParameter, PluginRef, ScanReport};
use techne_core::daw::{self, Depth, Imported, MediaInfo, MixReport, Peaks, Session};
use techne_core::native::{Kind as NativeKind, Package};

/// Sentinel slot for a track instrument (not an insert index).
pub(crate) const INSTRUMENT_SLOT: usize = usize::MAX;

fn config_path(root: &Path, name: &str) -> PathBuf {
    techne_core::vault::config_dir(root)
        .join("techne")
        .join(name)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Arrange,
    Mixer,
    Clip,
    Plugins,
    Beat,
    Record,
}

#[derive(Clone, Debug)]
pub struct Media {
    pub path: String,
    pub title: String,
}

/// The sequencer, persisted in `.anima/techne/beat.json`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Beat {
    #[serde(default = "bpm_default")]
    pub bpm: f64,
    #[serde(default = "tracks_default")]
    pub steps: Vec<Vec<bool>>,
    #[serde(default = "samples_default")]
    pub samples: Vec<String>,
    #[serde(skip)]
    pub playing: bool,
    #[serde(skip)]
    pub step: usize,
    #[serde(skip)]
    pub last: Option<Instant>,
}

fn bpm_default() -> f64 {
    92.0
}
fn tracks_default() -> Vec<Vec<bool>> {
    vec![vec![false; 16]; 4]
}
fn samples_default() -> Vec<String> {
    vec![String::new(); 4]
}

impl Default for Beat {
    fn default() -> Self {
        Beat {
            bpm: bpm_default(),
            steps: tracks_default(),
            samples: vec![String::new(); 4],
            playing: false,
            step: 0,
            last: None,
        }
    }
}

impl Beat {
    fn normalize(&mut self) {
        self.bpm = self.bpm.clamp(40.0, 240.0);
        self.steps.resize(4, vec![false; 16]);
        for s in &mut self.steps {
            s.resize(16, false);
        }
        self.samples.resize(4, String::new());
    }
}

struct Record {
    child: std::process::Child,
    path: PathBuf,
    started: Instant,
}

/// A recording that already received the stop signal. The click only sends the
/// signal and stores this; `poll` reaps the child with `try_wait` and kills it
/// if the deadline passes.
struct StopJob {
    child: std::process::Child,
    path: PathBuf,
    deadline: Instant,
}

#[derive(Clone, Debug)]
enum DragKind {
    Move,
    TrimLeft,
    TrimRight,
    FadeIn,
    FadeOut,
}

#[derive(Clone, Debug)]
pub(crate) struct Drag {
    track: usize,
    clip: usize,
    kind: DragKind,
    grab: f64,
}

pub struct Audio {
    // ── the vault library and the old single-file editor ──────────────
    pub downloads: crate::studios::download::Downloads,
    pub files: Vec<Media>,
    pub filter: String,
    pub selected: Option<String>,
    pub duration: f64,
    pub start: f64,
    pub end: f64,
    pub gain: f64,
    peaks: Option<(String, Vec<f32>)>,
    peaks_job: Option<Receiver<Result<(String, Vec<f32>), String>>>,
    pub output_name: String,
    pub output: Option<Receiver<Result<PathBuf, String>>>,
    pub trimmed: bool,

    // ── the session and its view ──────────────────────────────────────
    pub tab: Tab,
    pub session: Option<Session>,
    pub session_path: Option<PathBuf>,
    pub base: PathBuf,
    pub project_folder: PathBuf,
    pub dirty: bool,
    pub plugins: Vec<PluginRef>,
    pub fl_native: Vec<FlNative>,
    pub fl_installed: bool,
    pub plugin_filter: String,
    pub plugin_selected: Option<usize>,
    plugin_scan_job: Option<Receiver<Result<ScanReport, String>>>,
    pub plugin_params: Vec<PluginParameter>,
    plugin_params_for: Option<(usize, usize)>,
    plugin_params_job: Option<Receiver<Result<(usize, usize, Vec<PluginParameter>), String>>>,
    plugin_state_job: Option<Receiver<Result<(usize, usize, Vec<u8>), String>>>,
    pub plugin_params_open: bool,
    pub plugin_notice: Option<String>,
    plugin_scanned: bool,
    #[cfg(target_os = "macos")]
    native_editor: Option<daw::plugin::NativeEditor>,
    #[cfg(target_os = "macos")]
    editor_window: Option<au_window::AuWindow>,
    editor_target: Option<(usize, usize)>,
    pub selected_track: usize,
    pub selected_clip: Option<(usize, usize)>,
    pub zoom: f32,
    pub scroll: f32,
    pub track_scroll: f32,
    pub snap_on: bool,
    pub snap_beats: f64,
    pub metro: bool,
    pub follow: bool,
    fit_pending: u8,
    pub playhead: f64,
    pub drag: Option<Drag>,
    undo: Vec<Session>,
    redo: Vec<Session>,
    /// O que esta pilha conta ao histórico unificado da suíte.
    pub(crate) history: crate::studios::history::Feed,

    // ── peaks and media facts, cached off the UI thread ──────────────
    peak_dir: PathBuf,
    pub peaks_cache: HashMap<String, Arc<Peaks>>,
    pub peaks_failed: HashSet<String>,
    peaks_queue: VecDeque<PathBuf>,
    peaks_waiting: VecDeque<PathBuf>,
    peaks_busy: usize,
    peaks_results: Vec<Receiver<(PathBuf, Result<Peaks, String>)>>,
    pub info_cache: HashMap<String, MediaInfo>,

    // ── jobs ─────────────────────────────────────────────────────────
    import_job: Option<Receiver<Result<Imported, String>>>,
    fl_render_job: Option<Receiver<Result<PathBuf, String>>>,
    render_job: Option<Receiver<Result<(Arc<Vec<f32>>, MixReport, bool), String>>>,
    render_progress: Option<Arc<AtomicU32>>,
    pending_play: bool,
    mix: Option<Arc<Vec<f32>>>,
    pub mix_report: Option<MixReport>,
    mix_rate: u32,
    mix_metro: bool,
    mix_dirty: bool,
    export_job: Option<Receiver<Result<String, String>>>,
    export_progress: Option<Arc<AtomicU32>>,
    pub export_open: bool,
    pub export_depth: Depth,
    pub export_normalize: bool,
    pub status: Option<String>,

    // ── audio → midi (transcription dialog, job and last result) ─────
    transcribe: transcribe_ui::TranscribeUi,

    // ── playback ─────────────────────────────────────────────────────
    #[cfg(feature = "audio")]
    stream: Option<rodio::OutputStream>,
    #[cfg(feature = "audio")]
    sink: Option<rodio::Sink>,
    pub playing: bool,
    pub level: f32,
    play_from: f64,
    play_session: bool,

    // ── record and beat ──────────────────────────────────────────────
    pub device: String,
    record: Option<Record>,
    stop_job: Option<StopJob>,
    pub beat: Beat,
    restore_tried: bool,
}

impl Default for Audio {
    fn default() -> Self {
        Audio {
            downloads: crate::studios::download::Downloads::default(),
            files: Vec::new(),
            filter: String::new(),
            selected: None,
            duration: 0.0,
            start: 0.0,
            end: 0.0,
            gain: 0.0,
            peaks: None,
            peaks_job: None,
            output_name: String::new(),
            output: None,
            trimmed: false,
            tab: Tab::default(),
            session: None,
            session_path: None,
            base: PathBuf::new(),
            project_folder: PathBuf::new(),
            dirty: false,
            plugins: Vec::new(),
            fl_native: Vec::new(),
            fl_installed: false,
            plugin_filter: String::new(),
            plugin_selected: None,
            plugin_scan_job: None,
            plugin_params: Vec::new(),
            plugin_params_for: None,
            plugin_params_job: None,
            plugin_state_job: None,
            plugin_params_open: false,
            plugin_notice: None,
            plugin_scanned: false,
            #[cfg(target_os = "macos")]
            native_editor: None,
            #[cfg(target_os = "macos")]
            editor_window: None,
            editor_target: None,
            selected_track: 0,
            selected_clip: None,
            zoom: 10.0,
            scroll: 0.0,
            track_scroll: 0.0,
            snap_on: true,
            snap_beats: 0.25,
            metro: false,
            follow: true,
            fit_pending: 3,
            playhead: 0.0,
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
            history: crate::studios::history::Feed::fresh(),
            peak_dir: PathBuf::new(),
            peaks_cache: HashMap::new(),
            peaks_failed: HashSet::new(),
            peaks_queue: VecDeque::new(),
            peaks_waiting: VecDeque::new(),
            peaks_busy: 0,
            peaks_results: Vec::new(),
            info_cache: HashMap::new(),
            import_job: None,
            fl_render_job: None,
            render_job: None,
            render_progress: None,
            pending_play: false,
            mix: None,
            mix_report: None,
            mix_rate: 48000,
            mix_metro: false,
            mix_dirty: true,
            export_job: None,
            export_progress: None,
            export_open: false,
            export_depth: Depth::Pcm24,
            export_normalize: false,
            status: None,
            transcribe: transcribe_ui::TranscribeUi::new(),
            #[cfg(feature = "audio")]
            stream: None,
            #[cfg(feature = "audio")]
            sink: None,
            playing: false,
            level: 0.0,
            play_from: 0.0,
            play_session: false,
            device: "0".into(),
            record: None,
            stop_job: None,
            beat: Beat::default(),
            restore_tried: false,
        }
    }
}

impl Audio {
    pub fn refresh(&mut self, root: &Path) {
        let mut files = Vec::new();
        for e in techne_core::vault::list(root) {
            if !e.folder && techne_core::audio::is_audio(&e.path) {
                let title = e
                    .path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&e.path)
                    .rsplit_once('.')
                    .map(|x| x.0.to_string())
                    .unwrap_or_else(|| e.path.clone());
                files.push(Media {
                    path: e.path,
                    title,
                });
            }
        }
        files.sort_by_key(|m| m.path.to_lowercase());
        self.files = files;
        if self
            .selected
            .as_ref()
            .is_some_and(|s| !self.files.iter().any(|m| &m.path == s))
        {
            self.selected = None;
            self.peaks = None;
            self.stop_legacy();
        }
        if let Ok(text) = std::fs::read_to_string(config_path(root, "beat.json")) {
            if let Ok(mut b) = serde_json::from_str::<Beat>(&text) {
                b.normalize();
                b.playing = false;
                b.last = None;
                self.beat = b;
            }
        }
        self.peak_dir = config_path(root, "waveforms");
        if self.peak_dir.as_os_str().is_empty() {
            self.peak_dir = std::env::temp_dir().join("techne-waveforms");
        }
        if self.plugins.is_empty() {
            if let Ok(text) = std::fs::read_to_string(config_path(root, "plugins.json")) {
                if let Ok(list) = serde_json::from_str::<Vec<PluginRef>>(&text) {
                    self.plugins = list;
                    self.plugin_scanned = true;
                }
            }
        }
        let (native, installed) = daw::plugin::fl_native_plugins();
        self.fl_native = native;
        self.fl_installed = installed;
        if let Ok(tab) = std::env::var("TECHNE_AUDIO_TAB") {
            self.tab = match tab.as_str() {
                "mixer" => Tab::Mixer,
                "clipe" | "clip" => Tab::Clip,
                "plugins" | "plugin" => Tab::Plugins,
                "beat" => Tab::Beat,
                "gravar" | "record" => Tab::Record,
                _ => Tab::Arrange,
            };
        }
        if self.session.is_none() && !self.restore_tried {
            self.restore_tried = true;
            self.restore_state(root);
            if self.session.is_none() {
                if let Ok(p) = std::env::var("TECHNE_AUDIO_SESSION") {
                    if !p.trim().is_empty() {
                        let _ = self.open_session_path(Path::new(&p));
                    }
                }
            }
        }
    }

    pub fn save(&mut self, root: &Path) {
        if self.record.is_some() {
            self.record_stop();
        }
        self.save_beat(root);
        self.save_state(root);
    }

    pub fn save_beat(&mut self, root: &Path) {
        let path = config_path(root, "beat.json");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&self.beat) {
            let _ = std::fs::write(path, text);
        }
    }

    fn save_state(&self, root: &Path) {
        let path = config_path(root, "audio-state.json");
        if self.session.is_none() {
            let _ = std::fs::remove_file(path);
            return;
        }
        let tab = match self.tab {
            Tab::Arrange => "arranjo",
            Tab::Mixer => "mixer",
            Tab::Clip => "clipe",
            Tab::Plugins => "plugins",
            Tab::Beat => "beat",
            Tab::Record => "gravar",
        };
        let state = serde_json::json!({
            "session": self.session,
            "base": self.base.to_string_lossy(),
            "project": self.project_folder.to_string_lossy(),
            "path": self.session_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            "tab": tab,
            "zoom": self.zoom,
            "snap_beats": self.snap_beats,
            "snap_on": self.snap_on,
            "metro": self.metro,
            "scroll": self.scroll,
            "playhead": self.playhead,
        });
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&state) {
            let _ = std::fs::write(path, text);
        }
    }

    fn restore_state(&mut self, root: &Path) {
        let path = config_path(root, "audio-state.json");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            return;
        };
        let Some(mut sess) = v
            .get("session")
            .and_then(|s| serde_json::from_value::<Session>(s.clone()).ok())
        else {
            return;
        };
        sess.normalize();
        self.session = Some(sess);
        self.base = v["base"]
            .as_str()
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| root.to_path_buf());
        self.project_folder = v["project"]
            .as_str()
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| self.base.clone());
        self.session_path = v["path"].as_str().map(PathBuf::from);
        self.tab = match v["tab"].as_str().unwrap_or("arranjo") {
            "mixer" => Tab::Mixer,
            "clipe" => Tab::Clip,
            "plugins" => Tab::Plugins,
            "beat" => Tab::Beat,
            "gravar" => Tab::Record,
            _ => Tab::Arrange,
        };
        self.zoom = v["zoom"]
            .as_f64()
            .map(|x| x as f32)
            .unwrap_or(10.0)
            .clamp(0.5, 4000.0);
        self.scroll = v["scroll"].as_f64().unwrap_or(0.0).max(0.0) as f32;
        self.snap_beats = v["snap_beats"].as_f64().unwrap_or(0.25);
        self.snap_on = v["snap_on"].as_bool().unwrap_or(true);
        self.metro = v["metro"].as_bool().unwrap_or(false);
        self.playhead = v["playhead"].as_f64().unwrap_or(0.0).max(0.0);
        self.fit_pending = 0;
        self.selected_track = 0;
        self.selected_clip = self.session.as_ref().and_then(|s| {
            s.tracks
                .first()
                .map(|t| !t.clips.is_empty())
                .filter(|x| *x)
                .map(|_| (0, 0))
        });
        self.invalidate(true);
        self.ensure_all_peaks();
    }

    /// Pick a file from the vault for the old trim editor.
    pub(crate) fn select(&mut self, root: &Path, path: &str) {
        self.selected = Some(path.to_string());
        self.peaks = None;
        self.peaks_job = None;
        self.status = None;
        self.stop_legacy();
        let abs = root.join(path);
        self.duration = techne_core::audio::duration(&abs).unwrap_or(0.0);
        self.start = 0.0;
        self.end = self.duration;
        self.output_name = format!(
            "{}-corte",
            path.rsplit('/')
                .next()
                .unwrap_or(path)
                .rsplit_once('.')
                .map(|x| x.0.to_string())
                .unwrap_or_else(|| "audio".into())
        );
        let (tx, rx) = mpsc::channel();
        let path2 = path.to_string();
        std::thread::spawn(move || {
            let r = techne_core::audio::peaks(&abs, 900).map(|p| (path2, p));
            let _ = tx.send(r);
        });
        self.peaks_job = Some(rx);
    }

    // ── sessions ─────────────────────────────────────────────────────

    pub(crate) fn open_folder(&mut self, folder: PathBuf) {
        if self.import_job.is_some() {
            return;
        }
        self.status = Some(format!("Lendo {}…", folder.display()));
        let (tx, rx) = mpsc::channel();
        self.import_job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(daw::import_folder(&folder));
        });
    }

    fn adopt(&mut self, imported: Imported) {
        self.stop_playback(true);
        self.session = Some(imported.session);
        self.base = imported.base;
        self.project_folder = imported.folder;
        self.session_path = None;
        self.dirty = true;
        self.tab = Tab::Arrange;
        self.selected_track = 0;
        self.selected_clip = Some((0, 0)).filter(|_| {
            self.session
                .as_ref()
                .is_some_and(|s| !s.tracks.is_empty() && !s.tracks[0].clips.is_empty())
        });
        self.playhead = 0.0;
        self.zoom = 10.0;
        self.scroll = 0.0;
        self.track_scroll = 0.0;
        self.fit_pending = 3;
        self.clear_undo();
        self.invalidate(false);
        self.ensure_all_peaks();
        self.status = Some(format!(
            "{} — {}",
            self.session
                .as_ref()
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            imported.note
        ));
    }

    pub(crate) fn open_folder_dialog(&mut self) {
        if let Some(f) = rfd::FileDialog::new()
            .set_title("Abrir uma pasta de stems como sessão")
            .pick_folder()
        {
            self.open_folder(f);
        }
    }

    pub(crate) fn open_session_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Sessão techne", &["taudio"])
            .set_title("Abrir sessão de áudio")
            .pick_file()
        {
            if let Err(e) = self.open_session_path(&path) {
                self.status = Some(e);
            }
        }
    }

    pub(crate) fn open_session_path(&mut self, path: &Path) -> Result<(), String> {
        let pkg = Package::load(path)?;
        if pkg.content.get("tracks").is_some() {
            let mut sess: Session = serde_json::from_value(pkg.content.clone())
                .map_err(|e| format!("sessão inválida: {e}"))?;
            sess.normalize();
            let base = daw::base_dir(&sess, Some(path));
            self.base = if base.as_os_str().is_empty() {
                path.parent().unwrap_or(Path::new(".")).to_path_buf()
            } else {
                base
            };
            self.project_folder = path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| self.base.clone());
            self.session = Some(sess);
            self.session_path = Some(path.to_path_buf());
            self.dirty = false;
            self.tab = Tab::Arrange;
            self.selected_track = 0;
            self.selected_clip = Some((0, 0)).filter(|_| {
                self.session
                    .as_ref()
                    .is_some_and(|s| !s.tracks.is_empty() && !s.tracks[0].clips.is_empty())
            });
            self.playhead = 0.0;
            self.scroll = 0.0;
            self.track_scroll = 0.0;
            self.fit_pending = 3;
            self.clear_undo();
            self.stop_playback(true);
            self.invalidate(false);
            self.ensure_all_peaks();
            self.status = Some(format!("Aberto: {}", path.display()));
            return Ok(());
        }
        // An old .taudio: the single-file trim editor and the beat.
        self.session = None;
        self.selected_clip = None;
        if let Some(sel) = pkg.content.get("selected").and_then(|s| s.as_str()) {
            let root = self.base.clone();
            if !root.as_os_str().is_empty() && root.join(sel).exists() {
                self.select(&root, sel);
            } else if let Some(parent) = path.parent() {
                if parent.join(sel).exists() {
                    let rel = parent.join(sel).to_string_lossy().into_owned();
                    self.select(parent, &rel);
                }
            }
        }
        self.start = pkg
            .content
            .get("start")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        self.end = pkg
            .content
            .get("end")
            .and_then(|v| v.as_f64())
            .unwrap_or(self.duration);
        self.gain = pkg
            .content
            .get("gain")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        if let Some(b) = pkg.content.get("beat") {
            if let Ok(b) = serde_json::from_value(b.clone()) {
                self.beat = b;
            }
        }
        self.tab = Tab::Clip;
        self.status = Some(format!("Aberto (formato antigo): {}", path.display()));
        Ok(())
    }

    pub(crate) fn save_session(&mut self, force_as: bool) {
        let Some(sess) = self.session.as_ref() else {
            self.status = Some("Nenhuma sessão aberta.".into());
            return;
        };
        let mut path = if force_as {
            None
        } else {
            self.session_path.clone()
        };
        if path.is_none() {
            let name = format!("{}.taudio", techne_core::techne::slug(&sess.name));
            let folder = if self.project_folder.as_os_str().is_empty() {
                self.base.clone()
            } else {
                self.project_folder.clone()
            };
            path = rfd::FileDialog::new()
                .add_filter("Sessão techne", &["taudio"])
                .set_directory(&folder)
                .set_file_name(name)
                .save_file();
        }
        let Some(path) = path else { return };
        match self.write_session(&path) {
            Ok(()) => {
                self.session_path = Some(path.clone());
                self.dirty = false;
                self.status = Some(format!("Sessão salva: {}", path.display()));
            }
            Err(e) => self.status = Some(e),
        }
    }

    fn write_session(&mut self, path: &Path) -> Result<(), String> {
        let Some(sess) = self.session.as_mut() else {
            return Err("Nenhuma sessão aberta.".into());
        };
        let parent = path.parent().unwrap_or(Path::new("."));
        let mut out = sess.clone();
        out.base = daw::session::relative_from(parent, &self.base);
        out.source_folder = self.base.to_string_lossy().replace('\\', "/");
        let content = serde_json::to_value(&out).map_err(|e| e.to_string())?;
        let pkg = Package::new(NativeKind::Audio, &out.name, content);
        pkg.save(path)
    }

    pub(crate) fn add_audio_files(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let audio: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file()).collect();
        if audio.is_empty() {
            return;
        }
        if self.session.is_none() {
            // A folder around the files becomes the project base.
            let base = common_parent(&audio);
            let mut sess = Session::new(
                &base
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "sessão".into()),
                120.0,
            );
            sess.base = base.to_string_lossy().replace('\\', "/");
            sess.sample_rate = 48000;
            for p in &audio {
                let name = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "faixa".into());
                let dur = daw::meta::duration(p);
                if dur <= 0.0 {
                    continue;
                }
                let source = p
                    .strip_prefix(&base)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| p.to_string_lossy().replace('\\', "/"));
                let mut t = daw::Track {
                    name: name.clone(),
                    ..Default::default()
                };
                t.clips.push(daw::Clip::new(&name, &source, 0.0, dur));
                sess.tracks.push(t);
            }
            sess.normalize();
            sess.loop_start = 0.0;
            sess.loop_end = sess.end_time();
            self.session = Some(sess);
            self.base = base.clone();
            self.project_folder = base;
            self.session_path = None;
            self.dirty = true;
            self.tab = Tab::Arrange;
            self.selected_track = 0;
            self.selected_clip = Some((0, 0));
            self.playhead = 0.0;
            self.fit_pending = 3;
            self.invalidate(true);
            self.ensure_all_peaks();
            self.status = Some(format!(
                "{} faixas na sessão",
                self.session.as_ref().map(|s| s.tracks.len()).unwrap_or(0)
            ));
            return;
        }
        self.push_undo_label("adicionar faixas");
        let at = self.playhead;
        let mut added = 0;
        for p in &audio {
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "faixa".into());
            let dur = daw::meta::duration(p);
            if dur <= 0.0 {
                continue;
            }
            let source = p
                .strip_prefix(&self.base)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| p.to_string_lossy().replace('\\', "/"));
            let track = daw::Track {
                name: name.clone(),
                ..Default::default()
            };
            if let Some(sess) = self.session.as_mut() {
                sess.tracks.push(track);
                let ti = sess.tracks.len() - 1;
                sess.tracks[ti]
                    .clips
                    .push(daw::Clip::new(&name, &source, at, dur));
                sess.normalize();
                added += 1;
                self.selected_track = ti;
                self.selected_clip = Some((ti, 0));
            }
        }
        if added > 0 {
            self.dirty = true;
            self.invalidate(true);
            self.ensure_all_peaks();
            self.status = Some(format!("{added} faixa(s) adicionada(s)"));
        }
    }

    pub(crate) fn add_audio_dialog(&mut self) {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Áudio",
                &[
                    "wav", "aif", "aiff", "flac", "mp3", "m4a", "ogg", "opus", "aac",
                ],
            )
            .pick_files()
        {
            self.add_audio_files(paths);
        }
    }

    pub(crate) fn add_empty_session(&mut self) {
        let mut s = Session::new("sessão", 120.0);
        s.sample_rate = 48000;
        s.loop_start = 0.0;
        s.loop_end = 0.0;
        self.session = Some(s);
        self.base = self.project_folder.clone();
        self.session_path = None;
        self.dirty = true;
        self.tab = Tab::Arrange;
        self.selected_track = 0;
        self.selected_clip = None;
        self.playhead = 0.0;
        self.zoom = 20.0;
        self.scroll = 0.0;
        self.fit_pending = 0;
        self.invalidate(true);
        self.status = Some("Sessão vazia. Adicione áudio ou grave.".into());
    }

    // ── waveform cache ───────────────────────────────────────────────

    pub(crate) fn abs_source(&self, source: &str) -> PathBuf {
        let p = Path::new(source);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.base.join(p)
        }
    }

    fn ensure_all_peaks(&mut self) {
        self.peaks_failed.clear();
        let Some(sess) = &self.session else { return };
        let mut paths = Vec::new();
        for t in &sess.tracks {
            for c in &t.clips {
                paths.push(self.abs_source(&c.source));
            }
        }
        for p in paths {
            self.ensure_peaks(p);
        }
    }

    pub(crate) fn ensure_peaks(&mut self, abs: PathBuf) {
        let key = abs.to_string_lossy().into_owned();
        if self.peaks_cache.contains_key(&key)
            || self.peaks_failed.contains(&key)
            || self.peaks_queue.contains(&abs)
            || self.peaks_waiting.contains(&abs)
        {
            return;
        }
        if self.peak_dir.as_os_str().is_empty() {
            return;
        }
        self.peaks_queue.push_back(abs);
    }

    fn pump_peaks(&mut self) {
        while self.peaks_busy < 2 {
            let Some(abs) = self.peaks_queue.pop_front() else {
                break;
            };
            let key = abs.to_string_lossy().into_owned();
            if self.peaks_cache.contains_key(&key) {
                continue;
            }
            let (tx, rx) = mpsc::channel();
            self.peaks_results.push(rx);
            self.peaks_busy += 1;
            self.peaks_waiting.push_back(abs.clone());
            let dir = self.peak_dir.clone();
            std::thread::spawn(move || {
                let key = abs.to_string_lossy().into_owned();
                let r = if let Some(p) = daw::peaks::load_cache(&dir, &abs) {
                    Ok(p)
                } else {
                    daw::render::decode(&abs).map(|d| {
                        let p = Peaks::build(&d.samples, d.channels, d.rate);
                        daw::peaks::store_cache(&dir, &abs, &p);
                        p
                    })
                };
                let _ = tx.send((PathBuf::from(key), r));
            });
        }
    }

    pub(crate) fn peaks_for(&self, source: &str) -> Option<Arc<Peaks>> {
        let abs = self.abs_source(source);
        self.peaks_cache
            .get(&abs.to_string_lossy().into_owned())
            .cloned()
    }

    pub(crate) fn info_for(&mut self, source: &str) -> Option<&MediaInfo> {
        let abs = self.abs_source(source);
        self.info_for_abs(&abs)
    }

    pub(crate) fn info_for_abs(&mut self, abs: &Path) -> Option<&MediaInfo> {
        let key = abs.to_string_lossy().into_owned();
        if !self.info_cache.contains_key(&key) {
            if let Some(i) = daw::meta::probe(abs) {
                self.info_cache.insert(key.clone(), i);
            }
        }
        self.info_cache.get(&key)
    }

    // ── plugins ──────────────────────────────────────────────────────

    pub(crate) fn scan_plugins(&mut self, root: &Path) {
        if self.plugin_scan_job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.plugin_scan_job = Some(rx);
        self.plugin_notice = Some("Varrendo Audio Units e VST3…".into());
        let root = root.to_path_buf();
        std::thread::spawn(move || {
            let report = daw::plugin::scan_all();
            if let Ok(text) = serde_json::to_string_pretty(&report.plugins) {
                let path = config_path(&root, "plugins.json");
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(path, text);
            }
            let _ = tx.send(Ok(report));
        });
    }

    pub(crate) fn open_plugin_params(&mut self, track: usize, slot: usize) {
        let Some(p) = self
            .session
            .as_ref()
            .and_then(|s| s.tracks.get(track))
            .and_then(|t| {
                if slot == INSTRUMENT_SLOT {
                    t.instrument.clone()
                } else {
                    t.plugins.get(slot).cloned()
                }
            })
        else {
            return;
        };
        if self.plugin_params_job.is_some() {
            return;
        }
        self.plugin_notice = Some(format!("Lendo parâmetros de {}…", p.name));
        let (tx, rx) = mpsc::channel();
        self.plugin_params_job = Some(rx);
        std::thread::spawn(move || {
            let r = daw::plugin::parameters(&p).map(|params| (track, slot, params));
            let _ = tx.send(r);
        });
    }

    pub(crate) fn import_midi_for_track(&mut self, track: usize) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MIDI", &["mid", "midi"])
            .pick_file()
        else {
            return;
        };
        match daw::midi::Midi::read(&path) {
            Ok(midi) => {
                let notes = midi.session_notes();
                let n = notes.len();
                self.push_undo_label("importar midi");
                if let Some(t) = self.session.as_mut().and_then(|s| s.tracks.get_mut(track)) {
                    t.midi = notes;
                    if t.instrument.is_none() {
                        self.plugin_notice = Some(
                            "MIDI importado; escolha um instrumento AU/VST3i para tocar.".into(),
                        );
                    }
                }
                if let Some(s) = &mut self.session {
                    s.normalize();
                }
                self.dirty = true;
                self.invalidate(true);
                self.status = Some(format!("{n} notas MIDI importadas de {}", path.display()));
            }
            Err(e) => self.status = Some(e),
        }
    }

    pub(crate) fn open_native_editor(&mut self, track: usize, slot: usize) {
        let Some(p) = self
            .session
            .as_ref()
            .and_then(|s| s.tracks.get(track))
            .and_then(|t| {
                if slot == INSTRUMENT_SLOT {
                    t.instrument.clone()
                } else {
                    t.plugins.get(slot).cloned()
                }
            })
        else {
            return;
        };
        if p.is_fl_studio() {
            self.plugin_notice = Some("O editor do FL Studio AU não entrega a interface neste host: só aparece o placeholder do wrapper. Use \"renderizar projeto FL\" para tocar os plugins nativos via FL Studio.".into());
            return;
        }
        #[cfg(target_os = "macos")]
        {
            self.close_native_editor();
            let Some((window, ptr)) =
                au_window::AuWindow::create(&format!("{} · editor", p.name), 1100.0, 760.0)
            else {
                self.plugin_notice = Some("Não consegui criar a janela do editor.".into());
                return;
            };
            match daw::plugin::NativeEditor::open(&p, ptr, 2.0) {
                Ok(mut editor) => {
                    let (w, h) = editor.size().unwrap_or((1080, 720));
                    editor.set_size(w, h);
                    window.set_size(w as f32 + 20.0, h as f32 + 40.0);
                    window.show();
                    self.native_editor = Some(editor);
                    self.editor_window = Some(window);
                    self.editor_target = Some((track, slot));
                    self.plugin_notice =
                        Some(format!("Editor de {} aberto numa janela separada.", p.name));
                }
                Err(e) => {
                    window.close();
                    self.plugin_notice = Some(e);
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (track, slot, p);
            self.plugin_notice = Some("Editor nativo AU só existe no macOS.".into());
        }
    }

    pub(crate) fn close_native_editor(&mut self) {
        #[cfg(target_os = "macos")]
        {
            if let Some(mut e) = self.native_editor.take() {
                e.close();
            }
            if let Some(w) = self.editor_window.take() {
                w.close();
            }
        }
        self.editor_target = None;
    }

    pub(crate) fn capture_editor_state(&mut self) {
        #[cfg(target_os = "macos")]
        if let (Some(mut ed), Some((track, slot))) = (self.native_editor.take(), self.editor_target)
        {
            match ed.save_state() {
                Ok(state) => {
                    let n = state.len();
                    if let Some(t) = self.session.as_mut().and_then(|s| s.tracks.get_mut(track)) {
                        let p = if slot == INSTRUMENT_SLOT {
                            t.instrument.as_mut()
                        } else {
                            t.plugins.get_mut(slot)
                        };
                        if let Some(p) = p {
                            p.state = state;
                            self.dirty = true;
                            self.plugin_notice =
                                Some(format!("Estado do editor salvo ({n} bytes)."));
                        }
                    }
                    // keep the editor alive after the state snapshot
                    self.native_editor = Some(ed);
                }
                Err(e) => {
                    self.native_editor = Some(ed);
                    self.plugin_notice = Some(e);
                }
            }
        }
    }

    pub(crate) fn capture_plugin_state(&mut self, track: usize, slot: usize) {
        let Some(p) = self
            .session
            .as_ref()
            .and_then(|s| s.tracks.get(track))
            .and_then(|t| {
                if slot == INSTRUMENT_SLOT {
                    t.instrument.clone()
                } else {
                    t.plugins.get(slot).cloned()
                }
            })
        else {
            return;
        };
        if self.plugin_state_job.is_some() {
            return;
        }
        self.plugin_notice = Some(format!("Capturando o estado de {}…", p.name));
        let (tx, rx) = mpsc::channel();
        self.plugin_state_job = Some(rx);
        std::thread::spawn(move || {
            let r = daw::plugin::capture_state(&p).map(|state| (track, slot, state));
            let _ = tx.send(r);
        });
    }

    pub(crate) fn render_fl_project(&mut self, root: &Path) {
        if self.fl_render_job.is_some() {
            return;
        }
        let Some(flp) = rfd::FileDialog::new()
            .add_filter("Projeto FL Studio", &["flp"])
            .pick_file()
        else {
            return;
        };
        self.start_fl_render(root, flp);
    }

    pub(crate) fn start_fl_render(&mut self, root: &Path, flp: PathBuf) {
        if self.fl_render_job.is_some() {
            return;
        }
        let dest = root.join("Áudio/FL Studio");
        let temp = config_path(root, "fl-render");
        let stem = flp
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "projeto".into());
        let out = dest.join(format!("{stem}.wav"));
        let out_tmp = temp.join(format!("{stem}.wav"));
        self.plugin_notice = Some(format!("Renderizando {stem}.flp no FL Studio…"));
        let (tx, rx) = mpsc::channel();
        self.fl_render_job = Some(rx);
        std::thread::spawn(move || {
            let result = (|| {
                // The click returns right away; installing, the running check and
                // the folder preparation all happen here and report through the channel.
                let app = daw::plugin::fl_studio_path()
                    .ok_or_else(|| "FL Studio não está instalado.".to_string())?;
                let running = std::process::Command::new("pgrep")
                    .args(["-x", "OsxFL"])
                    .output()
                    .map(|o| !o.stdout.is_empty())
                    .unwrap_or(false);
                if running {
                    return Err("Feche o FL Studio antes de renderizar um projeto.".to_string());
                }
                let _ = std::fs::remove_dir_all(&temp);
                std::fs::create_dir_all(&dest)
                    .and_then(|_| std::fs::create_dir_all(&temp))
                    .map_err(|e| e.to_string())?;
                let _ = std::fs::remove_file(&out);
                let status = std::process::Command::new("open")
                    .arg(&app)
                    .arg("--args")
                    .arg("-R")
                    .arg("-Ewav")
                    .arg(format!("-O{}", temp.display()))
                    .arg(&flp)
                    .status()
                    .map_err(|e| format!("abrir FL Studio: {e}"))?;
                if !status.success() {
                    return Err("open não conseguiu iniciar o FL Studio".to_string());
                }
                let deadline = Instant::now() + Duration::from_secs(900);
                let mut last_len = 0u64;
                let mut stable = 0;
                while Instant::now() < deadline {
                    if let Ok(m) = std::fs::metadata(&out_tmp) {
                        if m.len() > 0 && m.len() == last_len {
                            stable += 1;
                            if stable >= 3 {
                                std::fs::copy(&out_tmp, &out)
                                    .map_err(|e| format!("copiar render: {e}"))?;
                                let _ = std::fs::remove_dir_all(&temp);
                                return Ok(out);
                            }
                        } else {
                            stable = 0;
                        }
                        last_len = m.len();
                    }
                    std::thread::sleep(Duration::from_millis(700));
                }
                Err(format!(
                    "o FL não terminou o render em 15 minutos ({})",
                    out_tmp.display()
                ))
            })();
            let _ = tx.send(result);
        });
    }

    fn poll_plugins(&mut self, ctx: &egui::Context, _root: &Path) {
        if let Some(rx) = &self.plugin_scan_job {
            match rx.try_recv() {
                Ok(Ok(rep)) => {
                    self.plugins = rep.plugins;
                    self.fl_native = rep.fl_native;
                    self.fl_installed = rep.fl_installed;
                    let errs = rep.errors.len();
                    self.plugin_scanned = true;
                    self.plugin_scan_job = None;
                    self.plugin_notice =
                        Some(format!("{} plugins ({errs} aviso(s))", self.plugins.len()));
                }
                Ok(Err(e)) => {
                    self.plugin_scan_job = None;
                    self.plugin_scanned = true;
                    self.plugin_notice = Some(e);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.plugin_scan_job = None;
                    self.plugin_scanned = true;
                    self.plugin_notice = Some("A varredura de plugins parou.".into());
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200))
                }
            }
        }
        if let Some(rx) = &self.fl_render_job {
            match rx.try_recv() {
                Ok(Ok(path)) => {
                    self.fl_render_job = None;
                    self.plugin_notice = Some(format!("Render do FL pronto: {}", path.display()));
                    self.playhead = 0.0;
                    self.add_audio_files(vec![path]);
                }
                Ok(Err(e)) => {
                    self.fl_render_job = None;
                    self.plugin_notice = Some(e);
                }
                Err(mpsc::TryRecvError::Disconnected) => self.fl_render_job = None,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(300))
                }
            }
        }
        if let Some(rx) = &self.plugin_params_job {
            match rx.try_recv() {
                Ok(Ok((track, slot, params))) => {
                    self.plugin_params = params;
                    self.plugin_params_for = Some((track, slot));
                    self.plugin_params_open = true;
                    self.plugin_params_job = None;
                }
                Ok(Err(e)) => {
                    self.plugin_params_job = None;
                    self.plugin_notice = Some(e);
                }
                Err(mpsc::TryRecvError::Disconnected) => self.plugin_params_job = None,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200))
                }
            }
        }
        if let Some(rx) = &self.plugin_state_job {
            match rx.try_recv() {
                Ok(Ok((track, slot, state))) => {
                    self.plugin_state_job = None;
                    if let Some(t) = self.session.as_mut().and_then(|s| s.tracks.get_mut(track)) {
                        let p = if slot == INSTRUMENT_SLOT {
                            t.instrument.as_mut()
                        } else {
                            t.plugins.get_mut(slot)
                        };
                        if let Some(p) = p {
                            let n = state.len();
                            p.state = state;
                            self.dirty = true;
                            self.plugin_notice = Some(format!("Estado salvo ({n} bytes)"));
                        }
                    }
                }
                Ok(Err(e)) => {
                    self.plugin_state_job = None;
                    self.plugin_notice = Some(e);
                }
                Err(mpsc::TryRecvError::Disconnected) => self.plugin_state_job = None,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200))
                }
            }
        }
    }

    // ── playback ─────────────────────────────────────────────────────

    fn invalidate(&mut self, stop: bool) {
        if stop {
            self.stop_playback(false);
        }
        self.mix_dirty = true;
        self.pending_play = false;
    }

    pub(crate) fn toggle_play(&mut self, root: &Path) {
        if std::env::var("TECHNE_AUDIO_DEBUG").is_ok() {
            eprintln!(
                "[audio] toggle_play playing={} dirty={} mix={}",
                self.playing,
                self.mix_dirty,
                self.mix.is_some()
            );
        }
        if self.session.is_none() {
            if self.playing {
                self.stop_legacy();
            } else {
                self.play_legacy(root);
            }
            return;
        }
        if self.playing {
            if self.play_session {
                self.stop_playback(false);
                return;
            }
            self.stop_legacy();
        }
        if let Some(s) = &self.session {
            let end = s.end_time();
            if end > 0.01 && self.playhead >= end - 0.01 {
                self.playhead = if s.loop_on && s.loop_end > s.loop_start {
                    s.loop_start
                } else {
                    0.0
                };
            }
        }
        if self.mix_dirty || self.mix.is_none() || self.mix_metro != self.metro {
            self.pending_play = true;
            self.spawn_render(root);
            return;
        }
        self.begin_playback();
    }

    fn spawn_render(&mut self, _root: &Path) {
        if self.render_job.is_some() {
            return;
        }
        let Some(sess) = self.session.clone() else {
            return;
        };
        let base = self.base.clone();
        let (tx, rx) = mpsc::channel();
        self.render_job = Some(rx);
        let progress = Arc::new(AtomicU32::new(0));
        self.render_progress = Some(progress.clone());
        let click = self.metro;
        let start = 0.0f64;
        let end = sess.end_time().max(0.01);
        self.status = Some("Preparando o mix…".into());
        std::thread::spawn(move || {
            let opts = daw::RenderOptions {
                start,
                end: Some(end),
                click,
                solo: None,
                normalize: false,
                limit: true,
            };
            let r = daw::render::render(&base, &sess, &opts, &mut |p| {
                progress.store((p * 1000.0).clamp(0.0, 1000.0) as u32, Ordering::Relaxed);
            })
            .map(|(mix, rep)| (Arc::new(mix), rep, click));
            let _ = tx.send(r);
        });
    }

    fn begin_playback(&mut self) {
        #[cfg(feature = "audio")]
        {
            let Some(mix) = self.mix.clone() else { return };
            if self.stream.is_none() {
                match rodio::OutputStreamBuilder::open_default_stream() {
                    Ok(mut s) => {
                        s.log_on_drop(false);
                        self.stream = Some(s);
                    }
                    Err(e) => {
                        self.status = Some(format!("Sem saída de áudio ({e})."));
                        return;
                    }
                }
            }
            let rate = self.mix_rate.max(8000);
            let sink = rodio::Sink::connect_new(self.stream.as_ref().unwrap().mixer());
            sink.append(ArcBuffer::new(mix, rate, self.playhead.max(0.0)));
            self.sink = Some(sink);
            self.play_from = self.playhead.max(0.0);
            self.play_session = true;
            self.playing = true;
            self.pending_play = false;
            self.status = None;
        }
        #[cfg(not(feature = "audio"))]
        {
            self.status = Some("Esta compilação não tem saída de áudio.".into());
        }
    }

    pub(crate) fn stop_playback(&mut self, reset: bool) {
        let pos = if self.playing {
            Some(self.position())
        } else {
            None
        };
        #[cfg(feature = "audio")]
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        self.playing = false;
        self.pending_play = false;
        if reset {
            self.playhead = 0.0;
        } else if let Some(p) = pos {
            self.playhead = p;
        }
    }

    fn restart_at(&mut self, t: f64) {
        let was = self.playing;
        #[cfg(feature = "audio")]
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        self.playing = false;
        self.playhead = t;
        if was {
            self.begin_playback();
        }
    }

    pub(crate) fn seek(&mut self, t: f64) {
        let end = self.session.as_ref().map(|s| s.end_time()).unwrap_or(0.0);
        let t = t.clamp(0.0, end.max(0.0));
        if self.playing && self.play_session {
            self.restart_at(t);
        } else {
            self.playhead = t;
        }
    }

    pub(crate) fn position(&self) -> f64 {
        #[cfg(feature = "audio")]
        if self.playing {
            if let Some(s) = &self.sink {
                let pos = self.play_from + s.get_pos().as_secs_f64();
                if self.play_session {
                    let dur = self
                        .mix
                        .as_ref()
                        .map(|m| m.len() as f64 / 2.0 / self.mix_rate.max(1) as f64)
                        .unwrap_or(f64::MAX);
                    return pos.min(dur);
                }
                return pos;
            }
        }
        self.playhead
    }

    fn poll_player(&mut self, ctx: &egui::Context) {
        if !self.playing {
            return;
        }
        #[cfg(not(feature = "audio"))]
        {
            self.playing = false;
            return;
        }
        #[cfg(feature = "audio")]
        if !self.play_session {
            if self.sink.as_ref().is_some_and(|s| s.empty()) {
                self.sink = None;
                self.playing = false;
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            return;
        }
        #[cfg(feature = "audio")]
        {
            let mut restart = None;
            let mut stopped = false;
            if let Some(sink) = &self.sink {
                let pos = self.play_from + sink.get_pos().as_secs_f64();
                if let Some(sess) = &self.session {
                    if sess.loop_on
                        && sess.loop_end > sess.loop_start + 0.02
                        && pos >= sess.loop_end
                    {
                        restart = Some(sess.loop_start);
                    } else if sink.empty() {
                        stopped = true;
                        self.playhead = if sess.loop_on {
                            sess.loop_start
                        } else {
                            sess.end_time()
                        };
                    }
                }
            }
            if stopped {
                self.playing = false;
                self.sink = None;
            } else if let Some(t) = restart {
                self.restart_at(t);
            }
        }
        self.level = self
            .mix
            .as_ref()
            .map(|m| {
                let p = self.position();
                let rate = self.mix_rate.max(1) as f64;
                let i = ((p * rate) as usize * 2).min(m.len());
                let z = (i + 256).min(m.len());
                let mut peak = 0.0f32;
                for v in &m[i..z] {
                    peak = peak.max(v.abs());
                }
                peak
            })
            .unwrap_or(0.0);
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    // ── undo ─────────────────────────────────────────────────────────

    pub(crate) fn push_undo(&mut self) {
        self.push_undo_label("editar sessão");
    }

    pub(crate) fn push_undo_label(&mut self, label: &str) {
        if let Some(s) = &self.session {
            self.undo.push(s.clone());
            if self.undo.len() > 60 {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.history.push(label);
        }
    }

    /// Empties the local stack and tells the unified history (another session
    /// opened, or the "limpar" button of the history panel).
    pub(crate) fn clear_undo(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.history.clear();
    }

    pub(crate) fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        if let Some(cur) = self.session.replace(prev) {
            self.redo.push(cur);
        }
        self.history.note_undo();
        self.after_undo();
        self.status = Some("Desfeito.".into());
        true
    }

    pub(crate) fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        if let Some(cur) = self.session.replace(next) {
            self.undo.push(cur);
        }
        self.history.note_redo();
        self.after_undo();
        self.status = Some("Refeito.".into());
        true
    }

    fn after_undo(&mut self) {
        if let Some(s) = &mut self.session {
            s.normalize();
        }
        self.dirty = true;
        self.invalidate(true);
        self.selected_track = self.selected_track.min(
            self.session
                .as_ref()
                .map(|s| s.tracks.len().saturating_sub(1))
                .unwrap_or(0),
        );
        self.selected_clip = None;
        self.ensure_all_peaks();
    }

    pub(crate) fn add_marker(&mut self) {
        self.push_undo_label("criar marcador");
        let t = self.position();
        if let Some(s) = &mut self.session {
            let n = s.markers.iter().filter(|m| m.kind == "user").count() + 1;
            s.markers.push(daw::Marker {
                time: t,
                name: format!("marcador {n}"),
                color: "#D98B5F".into(),
                kind: "user".into(),
            });
            s.normalize();
        }
        self.dirty = true;
        self.status = Some("Marcador criado.".into());
    }

    pub(crate) fn toggle_loop(&mut self) {
        if let Some(s) = &mut self.session {
            if s.loop_end <= s.loop_start {
                s.loop_end = s.end_time();
                s.loop_start = 0.0;
            }
            s.loop_on = !s.loop_on;
            self.dirty = true;
        }
    }

    // ── exports ──────────────────────────────────────────────────────

    fn export_mix(&mut self, path: PathBuf) {
        let Some(sess) = self.session.clone() else {
            return;
        };
        let base = self.base.clone();
        let depth = self.export_depth;
        let normalize = self.export_normalize;
        if self.export_job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.export_job = Some(rx);
        let progress = Arc::new(AtomicU32::new(0));
        self.export_progress = Some(progress.clone());
        self.status = Some("Exportando o mix…".into());
        std::thread::spawn(move || {
            let opts = daw::RenderOptions {
                start: 0.0,
                end: None,
                click: false,
                solo: None,
                normalize,
                limit: false,
            };
            let r = daw::render::render(&base, &sess, &opts, &mut |p| {
                progress.store((p * 1000.0) as u32, Ordering::Relaxed);
            })
            .and_then(|(mix, rep)| {
                daw::render::write_wav(&path, &mix, sess.sample_rate, depth).map(|_| {
                    format!(
                        "Mix exportado: {} · {:.3}s · pico {:.2} dBFS · RMS {:.2} dBFS · {} clipes",
                        path.display(),
                        rep.frames as f64 / rep.sample_rate as f64,
                        rep.peak_db(),
                        rep.rms_db(),
                        rep.clips_rendered
                    )
                })
            });
            let _ = tx.send(r);
        });
    }

    fn export_stems(&mut self, dir: PathBuf) {
        let Some(sess) = self.session.clone() else {
            return;
        };
        let base = self.base.clone();
        let depth = self.export_depth;
        if self.export_job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.export_job = Some(rx);
        let progress = Arc::new(AtomicU32::new(0));
        self.export_progress = Some(progress.clone());
        self.status = Some("Exportando stems…".into());
        std::thread::spawn(move || {
            let r = daw::render::export_stems(&base, &sess, &dir, depth, &mut |p| {
                progress.store((p * 1000.0) as u32, Ordering::Relaxed);
            })
            .map(|v| format!("{} stems exportados em {}", v.len(), dir.display()));
            let _ = tx.send(r);
        });
    }

    fn export_window(&mut self, ctx: &egui::Context, p: Palette) {
        if !self.export_open {
            return;
        }
        let mut open = self.export_open;
        let mut do_mix = false;
        let mut do_stems = false;
        egui::Window::new(egui::RichText::new("exportar").font(crate::kit::bold(15.0)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("O mix sai com o ganho e o pan de cada faixa; os stems saem faixa por faixa, sem o click.").size(11.0).color(p.faint));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("formato").size(11.5).color(p.muted));
                    egui::ComboBox::from_id_salt("export-depth").width(140.0).selected_text(self.export_depth.label()).show_ui(ui, |ui| {
                        for d in [Depth::Pcm16, Depth::Pcm24, Depth::Float32] {
                            if ui.selectable_label(self.export_depth == d, d.label()).clicked() {
                                self.export_depth = d;
                            }
                        }
                    });
                    let mut n = self.export_normalize;
                    if ui.checkbox(&mut n, "normalizar a −1 dB").changed() {
                        self.export_normalize = n;
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if crate::kit::primary(ui, "mix", p).clicked() {
                        do_mix = true;
                    }
                    if crate::kit::button(ui, Some(crate::icons::LAYOUT_TEMPLATE), "stems", p).clicked() {
                        do_stems = true;
                    }
                });
                if let Some(pr) = &self.export_progress {
                    let v = pr.load(Ordering::Relaxed) as f32 / 1000.0;
                    ui.add_space(8.0);
                    ui.add(egui::ProgressBar::new(v).desired_height(6.0).fill(p.accent_strong));
                }
                if let Some(s) = &self.status {
                    ui.add_space(6.0);
                    if let Some(detail) = export_done_detail(s) {
                        crate::kit::done_row(ui, crate::icons::CHECK, "exportado", &detail, p);
                    } else {
                        ui.label(egui::RichText::new(s).size(10.5).color(p.muted));
                    }
                }
            });
        self.export_open = open;
        if do_mix {
            let name = format!(
                "{}-mix.wav",
                self.session
                    .as_ref()
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "mix".into())
            );
            let dir = if self.project_folder.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                self.project_folder.clone()
            };
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("WAV", &["wav"])
                .set_directory(dir)
                .set_file_name(name)
                .save_file()
            {
                self.export_mix(path);
            }
        }
        if do_stems {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("Pasta para os stems")
                .pick_folder()
            {
                self.export_stems(dir);
            }
        }
    }

    // ── polling ──────────────────────────────────────────────────────

    fn poll(&mut self, ctx: &egui::Context, root: &Path) {
        self.pump_peaks();
        self.poll_plugins(ctx, root);
        self.poll_player(ctx);
        self.poll_transcribe(ctx);
        // the old waveform of the trim editor
        if let Some(rx) = &self.peaks_job {
            match rx.try_recv() {
                Ok(Ok((path, peaks))) => {
                    if self.selected.as_deref() == Some(path.as_str()) {
                        self.peaks = Some((path, peaks));
                    }
                    self.peaks_job = None;
                }
                Ok(Err(e)) => {
                    self.status = Some(e);
                    self.peaks_job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.peaks_job = None,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200))
                }
            }
        }
        if let Some(rx) = &self.output {
            match rx.try_recv() {
                Ok(Ok(path)) => {
                    self.status = Some(format!("Corte salvo: {}", path.display()));
                    self.output = None;
                    self.trimmed = true;
                }
                Ok(Err(e)) => {
                    self.status = Some(e);
                    self.output = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.output = None,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(300))
                }
            }
        }
        if let Some(r) = &mut self.record {
            if r.child.try_wait().ok().flatten().is_some() {
                let path = self.record.take().map(|r| r.path);
                if let Some(p) = path {
                    self.status = Some(format!("Gravação salva: {}", p.display()));
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        // the stop click only sent the signal; reap the recorder here
        if self.stop_job.is_some() {
            let mut exited = false;
            let mut timed_out = false;
            if let Some(job) = self.stop_job.as_mut() {
                exited = job.child.try_wait().ok().flatten().is_some();
                timed_out = !exited && Instant::now() >= job.deadline;
                if timed_out {
                    let _ = job.child.kill();
                    let _ = job.child.wait();
                }
            }
            if exited || timed_out {
                if let Some(job) = self.stop_job.take() {
                    let path = job.path;
                    self.refresh(root);
                    if let Ok(rel) = path.strip_prefix(root) {
                        let rel = rel.to_string_lossy().replace('\\', "/");
                        self.select(root, &rel);
                    }
                    self.status = Some(format!("Gravação salva: {}", path.display()));
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(20));
            }
        }
        // peaks jobs
        let mut done = Vec::new();
        for (i, rx) in self.peaks_results.iter().enumerate() {
            match rx.try_recv() {
                Ok((abs, r)) => done.push((i, abs, r)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    done.push((i, PathBuf::new(), Err("cache interrompido".into())))
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        done.sort_by(|a, b| b.0.cmp(&a.0));
        for (i, abs, r) in done {
            if i < self.peaks_results.len() {
                self.peaks_results.remove(i);
            }
            if !abs.as_os_str().is_empty() {
                self.peaks_waiting.retain(|p| p != &abs);
            }
            self.peaks_busy = self.peaks_busy.saturating_sub(1);
            match r {
                Ok(p) => {
                    self.peaks_cache
                        .insert(abs.to_string_lossy().into_owned(), Arc::new(p));
                }
                Err(_) => {
                    self.peaks_failed.insert(abs.to_string_lossy().into_owned());
                }
            }
        }
        if self.peaks_busy > 0 || !self.peaks_queue.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        // import
        if let Some(rx) = &self.import_job {
            match rx.try_recv() {
                Ok(Ok(imp)) => {
                    self.import_job = None;
                    self.adopt(imp);
                }
                Ok(Err(e)) => {
                    self.import_job = None;
                    self.status = Some(e);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.import_job = None;
                    self.status = Some("A leitura da pasta parou sem resposta.".into());
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(150))
                }
            }
        }
        // render
        if let Some(rx) = &self.render_job {
            match rx.try_recv() {
                Ok(Ok((mix, rep, click))) => {
                    self.render_job = None;
                    self.render_progress = None;
                    self.mix_rate = rep.sample_rate;
                    let peak = rep.peak_db();
                    let clips = rep.clips_rendered;
                    let bad = rep.errors.len() + rep.plugin_errors.len();
                    let plugs = rep.plugins_processed;
                    self.mix = Some(mix);
                    self.mix_report = Some(rep);
                    self.mix_metro = click;
                    self.mix_dirty = false;
                    self.status = Some(format!(
                        "Mix pronto · {peak:.2} dBFS · {clips} clipes · {plugs} plugin(s){}",
                        if bad > 0 {
                            format!(" · {bad} erro(s)")
                        } else {
                            String::new()
                        }
                    ));
                    if self.pending_play {
                        self.begin_playback();
                    }
                }
                Ok(Err(e)) => {
                    self.render_job = None;
                    self.render_progress = None;
                    self.pending_play = false;
                    self.status = Some(e);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.render_job = None;
                    self.render_progress = None;
                    self.status = Some("O render parou sem resposta.".into());
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100))
                }
            }
        }
        // export
        if let Some(rx) = &self.export_job {
            match rx.try_recv() {
                Ok(r) => {
                    self.export_job = None;
                    self.export_progress = None;
                    match r {
                        Ok(msg) => self.status = Some(msg),
                        Err(e) => self.status = Some(e),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.export_job = None;
                    self.export_progress = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(150))
                }
            }
        }
        let _ = root;
    }

    // ── legacy trim editor and player ────────────────────────────────

    fn play_legacy(&mut self, root: &Path) {
        #[cfg(feature = "audio")]
        {
            let Some(sel) = self.selected.clone() else {
                return;
            };
            self.stop_legacy();
            if self.stream.is_none() {
                match rodio::OutputStreamBuilder::open_default_stream() {
                    Ok(mut s) => {
                        s.log_on_drop(false);
                        self.stream = Some(s);
                    }
                    Err(e) => {
                        self.status = Some(format!("Sem saída de áudio ({e})."));
                        return;
                    }
                }
            }
            let Ok(f) = std::fs::File::open(root.join(&sel)) else {
                self.status = Some("Não consegui abrir o arquivo.".into());
                return;
            };
            let Ok(dec) = rodio::Decoder::try_from(f) else {
                self.status = Some("Formato de áudio não suportado pelo player.".into());
                return;
            };
            use rodio::Source as _;
            let from = self.start.max(0.0);
            let take = (self.end - self.start).max(0.05);
            let src = dec
                .skip_duration(Duration::from_secs_f64(from))
                .take_duration(Duration::from_secs_f64(take));
            let sink = rodio::Sink::connect_new(self.stream.as_ref().unwrap().mixer());
            sink.append(src);
            self.sink = Some(sink);
            self.play_from = from;
            self.play_session = false;
            self.playing = true;
        }
        #[cfg(not(feature = "audio"))]
        {
            if let Some(sel) = &self.selected {
                let _ = open::that(root.join(sel));
            }
        }
    }

    fn stop_legacy(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        self.playing = false;
    }

    fn trim(&mut self, root: &Path) {
        let Some(sel) = self.selected.clone() else {
            return;
        };
        let name = if self.output_name.trim().is_empty() {
            "corte"
        } else {
            self.output_name.trim()
        };
        let rel = format!("Áudio/Editados/{}.wav", techne_core::techne::slug(name));
        let src = root.join(&sel);
        let dst = root.join(&rel);
        let (start, end, gain) = (self.start, self.end, self.gain);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let r = techne_core::audio::export_trim(&src, &dst, start, end, gain).map(|_| dst);
            let _ = tx.send(r);
        });
        self.output = Some(rx);
        self.status = Some("Cortando…".into());
    }

    // ── record ───────────────────────────────────────────────────────

    fn record_start(&mut self, root: &Path) {
        if self.record.is_some() || self.stop_job.is_some() {
            return;
        }
        let Ok(ff) = techne_core::audio::ffmpeg() else {
            self.status = Some("Instale o ffmpeg para gravar.".into());
            return;
        };
        let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
        let rel = format!("Áudio/Gravações/gravação {stamp}.wav");
        let path = root.join(&rel);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut cmd = techne_core::audio::record_cmd(&ff, &self.device, &path);
        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        match cmd.spawn() {
            Ok(child) => {
                self.record = Some(Record {
                    child,
                    path: path.clone(),
                    started: Instant::now(),
                });
                self.status = Some("Gravando…".into());
            }
            Err(e) => self.status = Some(format!("Não consegui gravar: {e}")),
        }
    }

    fn record_stop(&mut self) -> Option<PathBuf> {
        let Some(Record {
            child,
            path,
            started: _,
        }) = self.record.take()
        else {
            return None;
        };
        // SIGINT lets ffmpeg close the WAV header; the frame never waits for it.
        #[cfg(unix)]
        let _ = unsafe { libc::kill(child.id() as i32, libc::SIGINT) };
        #[cfg(not(unix))]
        let child = {
            let mut child = child;
            let _ = child.kill();
            child
        };
        self.stop_job = Some(StopJob {
            child,
            path: path.clone(),
            deadline: Instant::now() + Duration::from_secs(2),
        });
        self.status = Some("Finalizando a gravação…".into());
        Some(path)
    }

    fn beat_tick(&mut self, root: &Path) {
        if !self.beat.playing {
            return;
        }
        let step_secs = 60.0 / self.beat.bpm.clamp(40.0, 240.0) / 4.0;
        let now = Instant::now();
        let last = *self.beat.last.get_or_insert(now);
        let mut due = ((now - last).as_secs_f64() / step_secs) as usize;
        if due == 0 {
            return;
        }
        due = due.min(16);
        #[cfg(feature = "audio")]
        {
            if self.stream.is_none() {
                if let Ok(mut s) = rodio::OutputStreamBuilder::open_default_stream() {
                    s.log_on_drop(false);
                    self.stream = Some(s);
                }
            }
        }
        for _ in 0..due {
            self.beat.step = (self.beat.step + 1) % 16;
            #[cfg(feature = "audio")]
            let mixer = self.stream.as_ref().map(|s| s.mixer().clone());
            for track in 0..4 {
                if !self.beat.steps[track][self.beat.step] {
                    continue;
                }
                let sample = self.beat.samples[track].clone();
                if sample.is_empty() {
                    continue;
                }
                #[cfg(feature = "audio")]
                if let Some(mixer) = &mixer {
                    if let Ok(f) = std::fs::File::open(root.join(&sample)) {
                        if let Ok(dec) = rodio::Decoder::try_from(f) {
                            mixer.add(dec);
                        }
                    }
                }
            }
        }
        self.beat.last = Some(now);
    }

    pub fn recording(&self) -> bool {
        self.record.is_some()
    }

    // ── the window ───────────────────────────────────────────────────

    fn shortcuts(&mut self, ui: &egui::Ui, root: &Path) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let (space, esc, s, del, bs, cmd_s, cmd_z, cmd_shift_z, cmd_o, l, m, f2, home, plus, minus) =
            ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::S),
                    i.key_pressed(egui::Key::Delete),
                    i.key_pressed(egui::Key::Backspace),
                    i.modifiers.command && i.key_pressed(egui::Key::S),
                    i.modifiers.command && i.key_pressed(egui::Key::Z) && !i.modifiers.shift,
                    i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    i.modifiers.command && i.key_pressed(egui::Key::O),
                    i.key_pressed(egui::Key::L),
                    i.key_pressed(egui::Key::M),
                    i.key_pressed(egui::Key::F2),
                    i.key_pressed(egui::Key::Home),
                    i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                    i.key_pressed(egui::Key::Minus),
                )
            });
        if cmd_s {
            self.save_session(false);
        } else if cmd_o {
            self.open_folder_dialog();
        } else if cmd_z {
            self.undo();
        } else if cmd_shift_z {
            self.redo();
        } else if space {
            self.toggle_play(root);
        } else if esc {
            self.stop_playback(true);
        } else if s && self.session.is_some() {
            if let Some((t, c)) = self.selected_clip {
                self.push_undo_label("dividir clipe");
                let at = self.position();
                if let Some(sess) = &mut self.session {
                    if let Some(i) = sess.split_clip(t, c, at) {
                        self.selected_clip = Some((t, i));
                        self.dirty = true;
                        self.invalidate(true);
                    }
                }
            }
        } else if (del || bs) && self.session.is_some() {
            if let Some((t, c)) = self.selected_clip {
                self.push_undo_label("excluir clipe");
                if let Some(sess) = &mut self.session {
                    if t < sess.tracks.len() && c < sess.tracks[t].clips.len() {
                        sess.tracks[t].clips.remove(c);
                    }
                }
                self.selected_clip = None;
                self.dirty = true;
                self.invalidate(true);
            }
        } else if l {
            self.toggle_loop();
        } else if m {
            self.add_marker();
        } else if f2 {
            if self.selected_clip.is_some() {
                self.tab = Tab::Clip;
            }
        } else if home {
            self.seek(0.0);
        } else if plus {
            self.zoom = (self.zoom * 1.25).clamp(0.5, 4000.0);
        } else if minus {
            self.zoom = (self.zoom / 1.25).clamp(0.5, 4000.0);
        }
    }

    fn project_bar(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        ui.horizontal(|ui| {
            if crate::kit::quiet(ui, Some(crate::icons::FOLDER_OPEN), "abrir pasta", p).clicked() {
                self.open_folder_dialog();
            }
            if crate::kit::quiet(ui, Some(crate::icons::FILE), ".taudio", p).clicked() {
                self.open_session_dialog();
            }
            if self.session.is_some() {
                if crate::kit::quiet(ui, Some(crate::icons::SAVE), "salvar", p).clicked() {
                    self.save_session(ui.input(|i| i.modifiers.shift));
                }
            } else if crate::kit::quiet(ui, Some(crate::icons::FILE_PLUS), "sessão vazia", p)
                .clicked()
            {
                self.add_empty_session();
            }
            ui.add_space(4.0);
            ui.separator();
            if let Some(s) = &mut self.session {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(&s.name)
                        .font(crate::kit::medium(13.0))
                        .color(p.text),
                );
                if self.dirty {
                    ui.label(egui::RichText::new("•").size(14.0).color(p.accent_strong));
                }
                ui.add_space(8.0);
                let mut bpm = s.bpm;
                if ui
                    .add(
                        egui::DragValue::new(&mut bpm)
                            .range(20.0..=300.0)
                            .speed(0.1)
                            .suffix(" BPM")
                            .fixed_decimals(1),
                    )
                    .changed()
                {
                    s.bpm = bpm;
                    s.normalize();
                    self.dirty = true;
                    self.mix_dirty = true;
                }
                ui.label(
                    egui::RichText::new(format!("{}/{}", s.time_sig_num, s.time_sig_den))
                        .size(11.0)
                        .color(p.faint),
                );
                ui.add_space(6.0);
                let snap_label = if !self.snap_on {
                    "livre".to_string()
                } else {
                    snap_text(self.snap_beats)
                };
                egui::ComboBox::from_id_salt("snap")
                    .width(58.0)
                    .selected_text(snap_label)
                    .show_ui(ui, |ui| {
                        for (b, label) in [
                            (0.25f64, "1/16"),
                            (0.5, "1/8"),
                            (1.0, "1/4"),
                            (2.0, "1/2"),
                            (4.0, "compasso"),
                        ] {
                            if ui
                                .selectable_label(
                                    self.snap_on && (self.snap_beats - b).abs() < 1e-6,
                                    label,
                                )
                                .clicked()
                            {
                                self.snap_beats = b;
                                self.snap_on = true;
                            }
                        }
                        if ui.selectable_label(!self.snap_on, "livre").clicked() {
                            self.snap_on = false;
                        }
                    });
                if crate::kit::icon_button(
                    ui,
                    crate::icons::MAGNET,
                    "ímã (segure Alt para soltar)",
                    self.snap_on,
                    p,
                )
                .clicked()
                {
                    self.snap_on = !self.snap_on;
                }
                if crate::kit::chip(ui, Some(crate::icons::MUSIC), "click", self.metro, p).clicked()
                {
                    self.metro = !self.metro;
                    self.mix_dirty = true;
                }
                if crate::kit::chip(ui, Some(crate::icons::CIRCLE_DOT), "loop", s.loop_on, p)
                    .clicked()
                {
                    self.toggle_loop();
                }
                if crate::kit::icon_button(
                    ui,
                    crate::icons::BOOKMARK_PLUS,
                    "marcador no cursor (M)",
                    false,
                    p,
                )
                .clicked()
                {
                    self.add_marker();
                }
                ui.add_space(4.0);
                if crate::kit::icon_button(ui, crate::icons::UNDO_2, "desfazer", false, p).clicked()
                {
                    self.undo();
                }
                if crate::kit::icon_button(ui, crate::icons::REDO_2, "refazer", false, p).clicked()
                {
                    self.redo();
                }
            } else {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Nenhuma sessão aberta — abra uma pasta de stems ou um .taudio.",
                    )
                    .size(11.5)
                    .color(p.faint),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.session.is_some() {
                    if crate::kit::quiet(ui, Some(crate::icons::SHARE_2), "exportar", p).clicked() {
                        self.export_open = true;
                    }
                }
                let transcribe_label = if self.transcribe.job.is_some() {
                    "transcrevendo…"
                } else {
                    "áudio → midi"
                };
                if crate::kit::quiet(ui, Some(crate::icons::MUSIC), transcribe_label, p).clicked() {
                    self.transcribe.open = true;
                }
                if crate::kit::quiet(ui, Some(crate::icons::DOWNLOAD), "baixar", p).clicked() {
                    self.downloads.open_audio();
                }
                let _ = root;
            });
        });
    }

    fn transport_bar(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        ui.horizontal(|ui| {
            // play/parar ficam juntos num contêiner leve, separados do zoom e do status
            egui::Frame::new()
                .fill(p.bg_secondary)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .corner_radius(9.0)
                .inner_margin(egui::Margin::symmetric(4, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let play_icon = if self.playing {
                            crate::icons::PAUSE
                        } else {
                            crate::icons::PLAY
                        };
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(34.0, 30.0), egui::Sense::click());
                        if ui.is_rect_visible(r) {
                            let fill = if resp.is_pointer_button_down_on() {
                                crate::theme::veil(p.accent_strong, 0.82)
                            } else {
                                p.accent_strong
                            };
                            ui.painter().rect_filled(r, 7.0, fill);
                            ui.painter().text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                play_icon,
                                crate::kit::icon_font(16.0),
                                p.on_accent,
                            );
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp
                            .on_hover_text(if self.playing {
                                "parar (espaço)"
                            } else {
                                "tocar (espaço)"
                            })
                            .clicked()
                        {
                            self.toggle_play(root);
                        }
                        if crate::kit::icon_button_sized(
                            ui,
                            crate::icons::CIRCLE_STOP,
                            "voltar ao início (Esc)",
                            false,
                            p,
                            30.0,
                            15.0,
                        )
                        .clicked()
                        {
                            self.stop_playback(true);
                        }
                    });
                });
            if self.playing {
                ui.label(
                    egui::RichText::new("tocando")
                        .size(10.5)
                        .color(p.accent_strong),
                );
            }
            ui.add_space(8.0);
            let pos = self.position();
            if let Some(s) = &self.session {
                let bar = s.bar_at(pos);
                let bar_n = bar.floor() as i64 + 1;
                let beat = ((bar.fract() * s.beats_per_bar()).floor() as i64) + 1;
                ui.label(
                    egui::RichText::new(format!("{bar_n}.{beat}"))
                        .monospace()
                        .size(12.0)
                        .color(p.text),
                );
                ui.label(
                    egui::RichText::new(daw::wav::fmt_time(pos))
                        .monospace()
                        .size(11.0)
                        .color(p.muted),
                );
            } else {
                ui.label(
                    egui::RichText::new(daw::wav::fmt_time(pos))
                        .monospace()
                        .size(11.0)
                        .color(p.muted),
                );
            }
            if let Some(s) = &self.session {
                if self.follow && self.playing {
                    // the arrange view follows the playhead on its own
                }
                let end = s.end_time();
                if end > 0.0 {
                    ui.add_space(8.0);
                    let frac = (pos / end).clamp(0.0, 1.0) as f32;
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(110.0, 8.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 4.0, p.bg_active);
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(r.min, egui::vec2(r.width() * frac, r.height())),
                        4.0,
                        p.accent_strong,
                    );
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(pr) = &self.render_progress {
                    let v = pr.load(Ordering::Relaxed) as f32 / 1000.0;
                    ui.label(
                        egui::RichText::new(format!("mix {:.0}%", v * 100.0))
                            .size(10.5)
                            .color(p.muted),
                    );
                    ui.add(
                        egui::ProgressBar::new(v)
                            .desired_width(90.0)
                            .desired_height(5.0)
                            .fill(p.accent_strong),
                    );
                } else if self.mix_dirty && self.session.is_some() {
                    ui.label(
                        egui::RichText::new("mix será refeito")
                            .size(10.0)
                            .color(p.faint),
                    );
                }
                if let Some(s) = &self.status {
                    if let Some(d) = export_done_detail(s) {
                        ui.label(
                            crate::kit::icon(crate::icons::CHECK, 12.0).color(p.accent_strong),
                        );
                        ui.label(
                            egui::RichText::new(format!("exportado · {d}"))
                                .size(10.5)
                                .color(p.accent_strong),
                        );
                    } else {
                        ui.label(egui::RichText::new(s).size(10.5).color(p.muted));
                    }
                }
                if crate::kit::icon_button(ui, crate::icons::MINUS, "menos zoom", false, p)
                    .clicked()
                {
                    self.zoom = (self.zoom / 1.25).clamp(0.5, 4000.0);
                }
                if crate::kit::icon_button(ui, crate::icons::PLUS, "mais zoom", false, p).clicked()
                {
                    self.zoom = (self.zoom * 1.25).clamp(0.5, 4000.0);
                }
                if crate::kit::quiet(ui, Some(crate::icons::GRID_2X2), "ajustar", p).clicked() {
                    self.fit_pending = 3;
                }
                if crate::kit::chip(ui, None, "seguir", self.follow, p).clicked() {
                    self.follow = !self.follow;
                }
            });
        });
    }
}

/// When `status` reports a finished export, the short detail for the completion
/// row: file name and size (or stem count and folder name).
fn export_done_detail(status: &str) -> Option<String> {
    if let Some(rest) = status.strip_prefix("Mix exportado: ") {
        let path = rest.split(" · ").next().unwrap_or(rest);
        let name = Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string());
        return Some(match std::fs::metadata(path) {
            Ok(m) if m.is_file() => format!("{name} · {}", crate::update::human_size(m.len())),
            _ => name,
        });
    }
    let (count, dir) = status.split_once(" stems exportados em ")?;
    let dir = Path::new(dir);
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| dir.display().to_string());
    Some(if folder.is_empty() {
        format!("{count} stems")
    } else {
        format!("{count} stems · em {folder}")
    })
}

fn snap_text(beats: f64) -> String {
    match beats {
        b if (b - 0.25).abs() < 1e-6 => "1/16".into(),
        b if (b - 0.5).abs() < 1e-6 => "1/8".into(),
        b if (b - 1.0).abs() < 1e-6 => "1/4".into(),
        b if (b - 2.0).abs() < 1e-6 => "1/2".into(),
        b if (b - 4.0).abs() < 1e-6 => "compasso".into(),
        b => format!("{b}"),
    }
}

fn common_parent(paths: &[PathBuf]) -> PathBuf {
    let mut parent = paths[0]
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    for p in &paths[1..] {
        while !p.starts_with(&parent) && parent.pop() {}
    }
    if parent.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        parent
    }
}

#[cfg(feature = "audio")]
struct ArcBuffer {
    data: Arc<Vec<f32>>,
    pos: usize,
    rate: u32,
}

#[cfg(feature = "audio")]
impl ArcBuffer {
    fn new(data: Arc<Vec<f32>>, rate: u32, start: f64) -> ArcBuffer {
        let rate = rate.max(1);
        let frame = (start.max(0.0) * rate as f64).round() as usize;
        let pos = (frame * 2).min(data.len());
        ArcBuffer { data, pos, rate }
    }
}

#[cfg(feature = "audio")]
impl Iterator for ArcBuffer {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let v = self.data.get(self.pos).copied();
        if v.is_some() {
            self.pos += 1;
        }
        v
    }
}

#[cfg(feature = "audio")]
impl rodio::Source for ArcBuffer {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        let left = self.data.len().saturating_sub(self.pos) as f64 / 2.0 / self.rate as f64;
        Some(Duration::from_secs_f64(left))
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        let frame = (pos.as_secs_f64() * self.rate as f64).round().max(0.0) as usize;
        self.pos = (frame * 2).min(self.data.len());
        Ok(())
    }
}

impl App {
    pub(crate) fn audio_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;
        let act = header(
            self,
            st,
            ui,
            "audio studio",
            "arranjo, mixagem, trilha, beat, gravação",
        );
        if act.back {
            if let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) {
                st.audio.save(&root);
            }
            st.kind = crate::studios::Kind::Home;
            return true;
        }
        if act.notes {
            if let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) {
                st.audio.save(&root);
            }
            return false;
        }
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return true;
        };
        st.audio.poll(ui.ctx(), &root);
        if st.audio.trimmed {
            st.audio.trimmed = false;
            if let Some(v) = self.vault.as_mut() {
                v.rescan();
            }
            st.audio.refresh(&root);
        }

        ui.add_space(6.0);
        {
            let items = [
                (crate::icons::LIST_ORDERED, "arranjo"),
                (crate::icons::SLIDERS_HORIZONTAL, "mixer"),
                (crate::icons::FILE, "clipe"),
                (crate::icons::PLUG, "plugins"),
                (crate::icons::MUSIC, "beat"),
                (crate::icons::MIC, "gravar"),
            ];
            let sel = match st.audio.tab {
                Tab::Arrange => 0,
                Tab::Mixer => 1,
                Tab::Clip => 2,
                Tab::Plugins => 3,
                Tab::Beat => 4,
                Tab::Record => 5,
            };
            if let Some(i) = crate::kit::tabs(ui, &items, sel, p) {
                st.audio.tab = [
                    Tab::Arrange,
                    Tab::Mixer,
                    Tab::Clip,
                    Tab::Plugins,
                    Tab::Beat,
                    Tab::Record,
                ][i];
            }
        }
        st.audio.project_bar(ui, &root, p);
        st.audio.transport_bar(ui, &root, p);
        crate::kit::hairline(ui, p);

        // Dropped audio becomes tracks (or a new session).
        let dropped: Vec<PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            st.audio.add_audio_files(dropped);
        }

        st.audio.shortcuts(ui, &root);

        match st.audio.tab {
            Tab::Arrange => st.audio.arrange_ui(ui, &root, p),
            Tab::Mixer => st.audio.mixer_ui(ui, &root, p),
            Tab::Clip => st.audio.clip_ui(ui, &root, p),
            Tab::Plugins => st.audio.plugins_ui(ui, &root, p),
            Tab::Beat => st.audio.beat_ui(ui, &root, p),
            Tab::Record => st.audio.record_ui(ui, &root, p),
        }

        let downloaded = st.audio.downloads.ui(ui.ctx(), &root, p);
        if !downloaded.is_empty() {
            if let Some(v) = self.vault.as_mut() {
                v.rescan();
            }
            st.audio.refresh(&root);
            if let Some(p) = downloaded
                .first()
                .and_then(|p| p.strip_prefix(&root).ok())
                .map(|p| p.to_string_lossy().replace('\\', "/"))
            {
                st.audio.select(&root, &p);
            }
        }
        st.audio.export_window(ui.ctx(), p);
        st.audio.transcribe_window(ui.ctx(), p);
        if st.audio.recording() || st.audio.playing {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        true
    }
}
