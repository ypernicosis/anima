//! Wallpapers: the picture behind the app.
//!
//! A wallpaper is a scene drawn by `scene.rs`, a still or animated image, or a
//! video decoded by AVFoundation (`wallpaper/video.rs`). It is painted on
//! egui's background layer, under every panel. The panels are paper over it:
//! a flat wash of the theme's colour with no blur, refraction, rim or sheen.
//! `paper` is how opaque that wash is; at 1.0 it is ordinary paper and the
//! wallpaper shows only in the gaps of the `islands` and `column` layouts.
//!
//! Settings live in `.obsidian/ateliet/wallpaper.json`, next to the vault, and
//! are kept apart from Obsidian's `appearance.json`.

pub mod effects;
mod parallax;
mod scene;
mod video;

use crate::config::VaultConfig;
use crate::kit;
use crate::theme::Palette;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// How long a new picture takes to fade in over the one it replaces.
const FADE: Duration = Duration::from_millis(320);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    None,
    Scene,
    Image,
    Video,
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::None => "none",
            Kind::Scene => "scene",
            Kind::Image => "image",
            Kind::Video => "video",
        }
    }
    fn from_id(s: &str) -> Kind {
        match s {
            "scene" => Kind::Scene,
            "image" => Kind::Image,
            "video" => Kind::Video,
            _ => Kind::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub kind: Kind,
    pub scene: String,
    /// A path, possibly as `vault:relative/path` (kept inside the vault).
    pub path: String,
    /// How opaque the paper over the wallpaper is (0.0: the picture shows
    /// through; 1.0: solid paper). A flat wash, never a blur.
    pub paper: f32,
    /// A black wash over the wallpaper (0..0.7).
    pub dim: f32,
    /// Follow the Mac's clock in the pastoral scene.
    pub follow_time: bool,
    /// Move the backdrop a little with the pointer.
    pub parallax: bool,
    /// Animate the scene, the GIF or the video; off rests on a still frame.
    pub animate: bool,
    /// A print effect over the picture: "none", "dither", "ascii", "halftone"
    /// or "scanlines".
    pub effect: String,
    /// "subtle", "medium" or "strong".
    pub intensity: String,
    /// "sparse", "medium" or "dense" (ASCII).
    pub density: String,
    /// Fade the picture from the top to nothing at its foot.
    pub fade: bool,
    /// The picture's place inside the frame (0..1: from the left or top,
    /// 0.5 centred), and its zoom (1..4).
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    /// "continuous", "islands" (floating panes) or "column" (a feathered
    /// reading veil over the scene).
    pub layout: String,
    /// The preset last applied, for the settings page to mark it.
    pub preset: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            kind: Kind::None,
            scene: scene::SCENES[0].0.to_string(),
            path: String::new(),
            paper: 0.90,
            dim: 0.03,
            follow_time: true,
            parallax: true,
            animate: true,
            effect: "none".into(),
            intensity: "medium".into(),
            density: "medium".into(),
            fade: true,
            pan_x: 0.5,
            pan_y: 0.5,
            zoom: 1.0,
            layout: "continuous".into(),
            preset: String::new(),
        }
    }
}

impl Settings {
    pub fn load(cfg: &VaultConfig) -> Self {
        let v = cfg.read("ateliet/wallpaper.json");
        let d = Settings::default();
        let f = |k: &str, d: f32| v[k].as_f64().map(|x| x as f32).unwrap_or(d);
        let mut s = Settings {
            kind: v["kind"].as_str().map(Kind::from_id).unwrap_or(d.kind),
            scene: v["scene"].as_str().filter(|x| scene::known(x)).unwrap_or(&d.scene).to_string(),
            path: v["path"].as_str().unwrap_or("").to_string(),
            paper: v["paper"]
                .as_f64()
                .map(|x| x as f32)
                .or_else(|| v["veil"].as_f64().map(|x| 0.82 + x as f32 * 0.30))
                .unwrap_or(d.paper)
                .clamp(0.0, 1.0),
            dim: f("dim", d.dim).clamp(0.0, 0.70),
            follow_time: v["follow_time"].as_bool().unwrap_or(d.follow_time),
            parallax: v["parallax"].as_bool().unwrap_or(d.parallax),
            animate: v["animate"].as_bool().unwrap_or(d.animate),
            effect: v["effect"].as_str().filter(|x| effects::NAMES.iter().any(|e| e.0 == *x)).unwrap_or(&d.effect).to_string(),
            intensity: v["intensity"].as_str().filter(|x| effects::INTENSITY.iter().any(|e| e.0 == *x)).unwrap_or(&d.intensity).to_string(),
            density: v["density"].as_str().filter(|x| effects::DENSITY.iter().any(|e| e.0 == *x)).unwrap_or(&d.density).to_string(),
            fade: v["fade"].as_bool().unwrap_or(d.fade),
            pan_x: f("pan_x", d.pan_x).clamp(0.0, 1.0),
            pan_y: f("pan_y", d.pan_y).clamp(0.0, 1.0),
            zoom: f("zoom", d.zoom).clamp(1.0, 4.0),
            layout: v["layout"].as_str().filter(|x| matches!(*x, "continuous" | "islands" | "column")).unwrap_or(&d.layout).to_string(),
            preset: match v["preset"].as_str().unwrap_or("") {
                "vidro" => "zeron-violeta",
                "noite" => "zeron-farol",
                x => x,
            }
            .to_string(),
        };
        if s.kind == Kind::Image || s.kind == Kind::Video {
            if s.path.is_empty() {
                s.kind = Kind::None;
            }
        }
        s
    }

    pub fn save(&self, cfg: &VaultConfig) {
        cfg.merge(
            "ateliet/wallpaper.json",
            serde_json::json!({
                "kind": self.kind.id(),
                "scene": self.scene,
                "path": self.path,
                "paper": self.paper,
                "dim": self.dim,
                "follow_time": self.follow_time,
                "parallax": self.parallax,
                "animate": self.animate,
                "effect": self.effect,
                "intensity": self.intensity,
                "density": self.density,
                "fade": self.fade,
                "pan_x": self.pan_x,
                "pan_y": self.pan_y,
                "zoom": self.zoom,
                "layout": self.layout,
                "preset": self.preset,
            }),
        );
        // A vault written by an earlier version loses those keys for good.
        for old in ["glass", "veil", "blur", "detail", "bend"] {
            cfg.remove("ateliet/wallpaper.json", old);
        }
    }

    pub fn enabled(&self) -> bool {
        self.kind != Kind::None
    }
}

/// The path relative to the vault when possible, so the vault can move.
fn store_path(root: &Path, path: &Path) -> String {
    let canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if let Ok(rel) = canon.strip_prefix(&root) {
        format!("vault:{}", rel.display())
    } else {
        canon.display().to_string()
    }
}

fn resolve_path(root: &Path, stored: &str) -> Option<PathBuf> {
    if let Some(rel) = stored.strip_prefix("vault:") {
        Some(root.join(rel))
    } else if stored.is_empty() {
        None
    } else {
        Some(PathBuf::from(stored))
    }
}

/// Where a chosen picture is kept inside the vault, so the original can move
/// or go (Zeron's `wallpaper.keep`). Videos are left where they are.
const KEEP_DIR: &str = ".obsidian/ateliet/wallpaper";

fn keep_dir(root: &Path) -> PathBuf {
    root.join(KEEP_DIR)
}

/// Copy a picture into the vault's own wallpaper folder and return the
/// `vault:` path to the copy. A same-named but different file gets a number.
fn keep_picture(root: &Path, kind: Kind, path: &Path) -> String {
    if kind == Kind::Video || !path.is_file() {
        return store_path(root, path);
    }
    let dir = keep_dir(root);
    if std::fs::create_dir_all(&dir).is_err() {
        return store_path(root, path);
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("wallpaper");
    let mut dest = dir.join(name);
    if dest.exists() {
        let same = std::fs::metadata(&dest).map(|m| m.len()).ok() == std::fs::metadata(path).map(|m| m.len()).ok()
            && std::fs::read(&dest).ok() == std::fs::read(path).ok();
        if !same {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("wallpaper");
            let ext = path.extension().and_then(|s| s.to_str());
            for n in 2.. {
                let candidate = match ext {
                    Some(ext) => dir.join(format!("{stem}-{n}.{ext}")),
                    None => dir.join(format!("{stem}-{n}")),
                };
                if !candidate.exists() {
                    dest = candidate;
                    break;
                }
            }
        }
    }
    if path == dest || path.canonicalize().ok() == dest.canonicalize().ok() {
        return store_path(root, path);
    }
    if std::fs::copy(path, &dest).is_err() {
        return store_path(root, path);
    }
    let rel = dest.strip_prefix(root).unwrap_or(&dest);
    format!("vault:{}", rel.display())
}

/// Remove a kept copy, when the picture it belonged to is replaced or
/// removed. A path outside the keep folder is left alone.
fn forget_picture(root: &Path, stored: &str) {
    let Some(rel) = stored.strip_prefix("vault:") else { return };
    let rel = Path::new(rel);
    if rel.starts_with(KEEP_DIR) {
        let _ = std::fs::remove_file(root.join(rel));
    }
}

// ── loading ────────────────────────────────────────────────────────────────

enum Loaded {
    Still(ColorImage),
    Gif(Vec<(ColorImage, Duration)>),
    Error(String),
}

fn decode(path: &Path) -> Loaded {
    let is_gif = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    if is_gif {
        return decode_gif(path).unwrap_or_else(Loaded::Error);
    }
    let decoded = image::ImageReader::open(path)
        .map_err(|e| e.to_string())
        .and_then(|r| r.with_guessed_format().map_err(|e| e.to_string()))
        .and_then(|r| r.decode().map_err(|e| e.to_string()));
    match decoded {
        Ok(img) => {
            let img = if img.width() > 2560 || img.height() > 1440 { img.thumbnail(2560, 1440) } else { img };
            let rgba = img.to_rgba8();
            Loaded::Still(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
        }
        Err(e) => Loaded::Error(format!("Não foi possível abrir a imagem: {e}")),
    }
}

fn decode_gif(path: &Path) -> Result<Loaded, String> {
    use image::AnimationDecoder;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
    let frames = decoder.into_frames().collect_frames().map_err(|e| e.to_string())?;
    if frames.len() > 360 {
        return Err("O GIF tem quadros demais (o limite é 360). Use um vídeo ou uma imagem.".into());
    }
    let mut out = Vec::with_capacity(frames.len());
    for frame in frames {
        let (num, den) = frame.delay().numer_denom_ms();
        let ms = if den == 0 { 80 } else { (num / den).max(20).min(2000) };
        let img = frame.into_buffer();
        let img = if img.width() > 1600 || img.height() > 1000 {
            let ratio = (1600.0 / img.width() as f32).min(1000.0 / img.height() as f32);
            image::imageops::thumbnail(&img, (img.width() as f32 * ratio) as u32, (img.height() as f32 * ratio) as u32)
        } else {
            img
        };
        out.push((ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()), Duration::from_millis(ms as u64)));
    }
    if out.is_empty() {
        return Err("O GIF não tem quadros.".into());
    }
    Ok(Loaded::Gif(out))
}

struct GifPlay {
    frames: Vec<(ColorImage, Duration)>,
    index: usize,
    next: Instant,
}

// ── the wallpaper itself ───────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct Mapping {
    rect: Rect,
}

impl Mapping {
    const FULL: Rect = Rect { min: Pos2 { x: 0.0, y: 0.0 }, max: Pos2 { x: 1.0, y: 1.0 } };

    fn cover(size: [usize; 2], screen: Rect, overscan: f32, zoom: f32, pan: Vec2) -> Self {
        let (w, h) = (size[0].max(1) as f32, size[1].max(1) as f32);
        let scale = (screen.width() / w).max(screen.height() / h) * overscan * zoom.clamp(1.0, 4.0);
        let size = Vec2::new(w * scale, h * scale);
        let mut rect = Rect::from_center_size(screen.center(), size);
        // The overflow is what panning can reveal: 0.5 shows the middle.
        let over = Vec2::new(((size.x - screen.width()) * 0.5).max(0.0), ((size.y - screen.height()) * 0.5).max(0.0));
        rect = rect.translate(Vec2::new((0.5 - pan.x.clamp(0.0, 1.0)) * 2.0 * over.x, (0.5 - pan.y.clamp(0.0, 1.0)) * 2.0 * over.y));
        Mapping { rect }
    }

    fn uv(&self, r: Rect) -> Rect {
        let x0 = ((r.min.x - self.rect.min.x) / self.rect.width().max(1.0)).clamp(0.0, 1.0);
        let x1 = ((r.max.x - self.rect.min.x) / self.rect.width().max(1.0)).clamp(0.0, 1.0);
        let y0 = ((r.min.y - self.rect.min.y) / self.rect.height().max(1.0)).clamp(0.0, 1.0);
        let y1 = ((r.max.y - self.rect.min.y) / self.rect.height().max(1.0)).clamp(0.0, 1.0);
        Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
    }
}

/// The opacity of the incoming picture, 0..255, for a crossfade that began
/// `elapsed` ago.
fn fade_alpha(elapsed: Duration) -> u8 {
    let t = (elapsed.as_secs_f32() / FADE.as_secs_f32()).clamp(0.0, 1.0);
    (t * 255.0).round() as u8
}

pub struct Wallpaper {
    pub settings: Settings,
    /// Set when something changed outside the settings page (a file was picked).
    pub dirty: bool,
    root: Option<PathBuf>,
    error: Option<String>,
    source_key: String,
    gif: Option<GifPlay>,
    scene: Option<scene::Renderer>,
    video: Option<video::Video>,
    loader: Option<Receiver<Loaded>>,
    picker: Option<(Kind, Receiver<Option<PathBuf>>)>,
    frame: Option<ColorImage>,
    sharp: Option<TextureHandle>,
    /// The last decoded frame, before the print effect.
    raw: Option<ColorImage>,
    /// The effect settings the current frame was printed with.
    fx_key: String,
    /// The picture leaving a change, and when the crossfade began.
    old: Option<(TextureHandle, Instant)>,
    /// The interactive framing dialog.
    pub adjusting: bool,
    mapping: Mapping,
    screen: Rect,
    started: Instant,
    parallax: Vec2,
}

impl Default for Wallpaper {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            dirty: false,
            root: None,
            error: None,
            source_key: String::new(),
            gif: None,
            scene: None,
            video: None,
            loader: None,
            picker: None,
            frame: None,
            sharp: None,
            raw: None,
            fx_key: String::new(),
            old: None,
            adjusting: false,
            mapping: Mapping { rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)) },
            screen: Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)),
            started: Instant::now(),
            parallax: Vec2::ZERO,
        }
    }
}

impl Wallpaper {
    pub fn load(cfg: &VaultConfig) -> Self {
        let root = cfg.dir.parent().map(|p| p.to_path_buf());
        Self { settings: Settings::load(cfg), root, ..Default::default() }
    }

    pub fn save(&self, cfg: &VaultConfig) {
        self.settings.save(cfg);
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn preview(&self) -> Option<&TextureHandle> {
        self.sharp.as_ref()
    }

    pub fn picking(&self) -> bool {
        self.picker.is_some()
    }

    /// Let go of the picture's kept copy (when it is removed in Settings).
    pub fn forget(&mut self) {
        if let Some(root) = &self.root {
            forget_picture(root, &self.settings.path);
        }
        self.settings.path.clear();
    }

    /// Whether a wallpaper is set (its first frame may still be on the way).
    pub fn on(&self) -> bool {
        self.settings.enabled()
    }

    fn source_key(&self) -> String {
        match self.settings.kind {
            Kind::None => String::new(),
            Kind::Scene => format!("scene:{}", self.settings.scene),
            Kind::Image => format!("image:{}", self.settings.path),
            Kind::Video => format!("video:{}", self.settings.path),
        }
    }

    fn clear_content(&mut self) {
        self.gif = None;
        self.scene = None;
        self.video = None;
        self.frame = None;
        self.raw = None;
        self.sharp = None;
        self.error = None;
    }

    fn start_source(&mut self, ctx: &egui::Context) {
        if let Some(sharp) = self.sharp.clone() {
            if self.frame.is_some() {
                self.old = Some((sharp, Instant::now()));
            }
        }
        self.clear_content();
        self.loader = None;
        self.source_key = self.source_key();
        match self.settings.kind {
            Kind::None => {}
            Kind::Scene => {
                self.scene = Some(scene::Renderer::new(&self.settings.scene));
                // the first frame at once, so the wallpaper is there this frame
                let aspect = (self.screen.width() / self.screen.height().max(1.0)).max(0.35);
                let hour = self.hour();
                let img = self.scene.as_mut().unwrap().render(aspect, 0.0, hour, [0.0, 0.0]).clone();
                self.set_frame(ctx, img);
            }
            Kind::Image => {
                let Some(root) = self.root.clone() else { return };
                let Some(path) = resolve_path(&root, &self.settings.path) else { return };
                let (tx, rx) = mpsc::channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(decode(&path));
                    ctx.request_repaint();
                });
                self.loader = Some(rx);
            }
            Kind::Video => {
                let Some(root) = self.root.clone() else { return };
                let Some(path) = resolve_path(&root, &self.settings.path) else { return };
                match video::Video::open(&path, 960) {
                    Ok(v) => self.video = Some(v),
                    Err(e) => self.error = Some(e),
                }
            }
        }
    }

    /// The wall clock, or a short cycle if the user wants the scene to move.
    fn hour(&self) -> f32 {
        if self.settings.follow_time {
            use chrono::Timelike;
            let now = chrono::Local::now();
            now.hour() as f32 + now.minute() as f32 / 60.0 + now.second() as f32 / 3600.0
        } else {
            (self.started.elapsed().as_secs_f32() / 180.0 * 24.0 + 6.5).rem_euclid(24.0)
        }
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        let screen = ctx.input(|i| i.viewport_rect());
        if screen.width() > 1.0 && screen != self.screen {
            self.screen = screen;
        }
        // pickers and image decoders deliver on their own threads
        if let Some(rx) = &self.loader {
            if let Ok(done) = rx.try_recv() {
                self.loader = None;
                match done {
                    Loaded::Still(img) => {
                        self.gif = None;
                        self.set_frame(ctx, img);
                    }
                    Loaded::Gif(frames) => {
                        let first = frames[0].0.clone();
                        let next = Instant::now() + frames[0].1;
                        self.gif = Some(GifPlay { frames, index: 0, next });
                        self.set_frame(ctx, first);
                    }
                    Loaded::Error(e) => self.error = Some(e),
                }
            }
        }
        self.poll_picker(ctx);

        // A new effect (or the window turning light or dark) reprints the
        // picture from the raw frame.
        if self.raw.is_some() {
            let light = !ctx.global_style().visuals.dark_mode;
            let key = effects::key(&self.settings.effect, &self.settings.intensity, &self.settings.density, self.settings.fade, light);
            if key != self.fx_key {
                // a new effect fades in over the old print
                self.push_frame(ctx, true);
            }
        }

        let key = self.source_key();
        if key != self.source_key {
            self.start_source(ctx);
        }

        // pointer parallax, eased
        let target = if self.settings.parallax && self.settings.enabled() {
            ctx.input(|i| i.pointer.hover_pos()).map(|p| {
                let c = self.screen.center();
                Vec2::new(((p.x - c.x) / self.screen.width().max(1.0) * 2.0).clamp(-1.0, 1.0), ((p.y - c.y) / self.screen.height().max(1.0) * 2.0).clamp(-1.0, 1.0))
            }).unwrap_or(Vec2::ZERO)
        } else {
            Vec2::ZERO
        };
        let delta = target - self.parallax;
        if delta.length() > 0.001 {
            self.parallax += delta * 0.08;
        }

        // a new frame from the scene, the video or the GIF
        let mut next: Option<ColorImage> = None;
        let mut animated = false;
        let mut schedule = Duration::from_millis(250);
        let hour = self.hour();
        let scene_time = self.started.elapsed().as_secs_f32();
        let scene_parallax = [self.parallax.x, self.parallax.y];
        let scene_aspect = (self.screen.width() / self.screen.height().max(1.0)).max(0.35);
        if let Some(scene) = &mut self.scene {
            animated = self.settings.animate;
            schedule = scene::FRAME;
            if animated && scene.due() {
                next = Some(scene.render(scene_aspect, scene_time, hour, scene_parallax).clone());
            }
        } else if let Some(video) = &mut self.video {
            animated = self.settings.animate;
            schedule = Duration::from_millis(50);
            if animated {
                if let Some(img) = video.next() {
                    next = Some(img);
                }
            }
            let error = video.error();
            if !error.is_empty() {
                self.error = Some(error);
                self.video = None;
            }
        } else if let Some(gif) = &mut self.gif {
            animated = self.settings.animate && gif.frames.len() > 1;
            if animated && Instant::now() >= gif.next {
                gif.index = (gif.index + 1) % gif.frames.len();
                let delay = gif.frames[gif.index].1;
                gif.next = Instant::now() + delay;
                next = Some(gif.frames[gif.index].0.clone());
            }
            schedule = gif.next.saturating_duration_since(Instant::now()).max(Duration::from_millis(16));
        } else if self.frame.is_some() {
            animated = self.settings.parallax && delta.length() > 0.001;
            schedule = Duration::from_millis(16);
        }
        if let Some(img) = next {
            self.set_frame(ctx, img);
        }

        if animated || delta.length() > 0.001 {
            ctx.request_repaint_after(schedule);
        }
    }

    fn poll_picker(&mut self, ctx: &egui::Context) {
        let Some((kind, rx)) = &self.picker else { return };
        let kind = *kind;
        match rx.try_recv() {
            Ok(Some(path)) => {
                let old = self.settings.path.clone();
                self.settings.kind = kind;
                self.settings.path = if let Some(root) = &self.root {
                    keep_picture(root, kind, &path)
                } else {
                    path.display().to_string()
                };
                if let Some(root) = &self.root {
                    if old != self.settings.path {
                        forget_picture(root, &old);
                    }
                }
                self.dirty = true;
                self.picker = None;
                self.error = None;
                self.source_key.clear(); // forces a reload on this same tick
                ctx.request_repaint();
            }
            Ok(None) | Err(mpsc::TryRecvError::Disconnected) => self.picker = None,
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    pub fn choose(&mut self, ctx: &egui::Context, kind: Kind) {
        if self.picker.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.picker = Some((kind, rx));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new();
            dialog = match kind {
                Kind::Video => dialog.set_title("Vídeo para o fundo").add_filter("Vídeos", &["mp4", "mov", "m4v"]),
                _ => dialog.set_title("Imagem para o fundo").add_filter("Imagens", &["png", "jpg", "jpeg", "webp", "gif"]),
            };
            let path = dialog.pick_file();
            let _ = tx.send(path);
            ctx.request_repaint();
        });
    }

    fn set_frame(&mut self, ctx: &egui::Context, img: ColorImage) {
        self.raw = Some(img);
        self.push_frame(ctx, false);
    }

    /// Prints the raw frame with the effect in force and puts it on screen.
    /// `crossfade` keeps the frame being replaced on screen for `FADE`, so a
    /// change of effect (or of the window's light) settles instead of snapping.
    fn push_frame(&mut self, ctx: &egui::Context, crossfade: bool) {
        let Some(raw) = self.raw.clone() else { return };
        let light = !ctx.global_style().visuals.dark_mode;
        let mut img = raw;
        effects::apply(&mut img, &self.settings.effect, &self.settings.intensity, &self.settings.density, self.settings.fade, light);
        self.fx_key = effects::key(&self.settings.effect, &self.settings.intensity, &self.settings.density, self.settings.fade, light);
        let options = if self.settings.kind == Kind::Scene { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
        if crossfade {
            if let Some(old) = self.frame.clone() {
                let old = ctx.load_texture("ateliet-wallpaper-old", old, options);
                self.old = Some((old, Instant::now()));
            }
        }
        match &mut self.sharp {
            Some(tex) => tex.set(img.clone(), options),
            None => self.sharp = Some(ctx.load_texture("ateliet-wallpaper", img.clone(), options)),
        }
        self.frame = Some(img);
    }

    /// Paint the sharp wallpaper under every panel. Call before any panel.
    pub fn paint(&mut self, ctx: &egui::Context) {
        let screen = ctx.input(|i| i.viewport_rect());
        self.screen = screen;
        let base = ctx.global_style().visuals.panel_fill;
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(screen, 0.0, base);
        let (Some(tex), Some(img)) = (&self.sharp, &self.frame) else { return };
        let overscan = if self.settings.parallax && self.settings.kind != Kind::Scene { 1.05 } else { 1.0 };
        let (pan, zoom) = self.pan_zoom();
        let mut mapping = Mapping::cover(img.size(), screen, overscan, zoom, pan);
        if self.settings.parallax && self.settings.kind != Kind::Scene {
            mapping.rect = mapping.rect.translate(self.parallax * 10.0);
        }
        self.mapping = mapping;
        // A new picture (or a new print) fades in over the one it replaces.
        let mut fading = false;
        let mut alpha = 255;
        if let Some((old, started)) = &self.old {
            alpha = fade_alpha(started.elapsed());
            if alpha < 255 {
                painter.image(old.id(), mapping.rect, Mapping::FULL, Color32::WHITE);
                fading = true;
            }
        }
        painter.image(tex.id(), mapping.rect, Mapping::FULL, Color32::from_white_alpha(alpha));
        if !fading {
            self.old = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if self.settings.dim > 0.0 {
            painter.rect_filled(screen, 0.0, Color32::from_black_alpha((self.settings.dim * 255.0) as u8));
        }
    }

    fn pan_zoom(&self) -> (Vec2, f32) {
        match self.settings.kind {
            Kind::Image | Kind::Video => (Vec2::new(self.settings.pan_x, self.settings.pan_y), self.settings.zoom),
            _ => (Vec2::splat(0.5), 1.0),
        }
    }

    /// "Ajustar o fundo": the picture dragged into place and zoomed inside a
    /// frame shaped like the window, kept as it is done.
    pub fn adjust_ui(&mut self, ctx: &egui::Context, p: Palette) {
        if !self.adjusting {
            return;
        }
        let (Some(id), Some(img)) = (self.preview().map(|t| t.id()), self.frame.as_ref().map(|f| f.size())) else {
            self.adjusting = false;
            return;
        };
        let mut open = true;
        let mut done = false;
        let mut reset = false;
        let frame_size = Vec2::new(360.0, 225.0);
        egui::Window::new("Ajustar o fundo").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).open(&mut open).show(ctx, |ui| {
            ui.set_width(frame_size.x + 8.0);
            let (rect, resp) = ui.allocate_exact_size(frame_size, egui::Sense::click_and_drag());
            let (pan, zoom) = self.pan_zoom();
            let map = Mapping::cover(img, Rect::from_min_size(Pos2::ZERO, frame_size), 1.0, zoom, pan);
            let uv = map.uv(Rect::from_min_size(Pos2::ZERO, frame_size));
            ui.painter().image(id, rect, uv, Color32::WHITE);
            ui.painter().rect_stroke(rect, 9.0, egui::Stroke::new(1.0_f32, p.border_strong), egui::StrokeKind::Inside);
            if resp.dragged() {
                let d = resp.drag_delta();
                let over = Vec2::new(((map.rect.width() - frame_size.x) * 0.5).max(1.0), ((map.rect.height() - frame_size.y) * 0.5).max(1.0));
                self.settings.pan_x = (self.settings.pan_x - d.x / (2.0 * over.x)).clamp(0.0, 1.0);
                self.settings.pan_y = (self.settings.pan_y - d.y / (2.0 * over.y)).clamp(0.0, 1.0);
                self.dirty = true;
            }
            if resp.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta().y);
                if scroll.abs() > 0.5 {
                    self.settings.zoom = (self.settings.zoom * (1.0 + scroll * 0.0015)).clamp(1.0, 4.0);
                    self.dirty = true;
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Slider::new(&mut self.settings.zoom, 1.0..=4.0).max_decimals(2).suffix("×")).changed() {
                    self.dirty = true;
                }
                if kit::button(ui, None, "Centralizar", p).clicked() {
                    reset = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if kit::primary(ui, "Concluir", p).clicked() {
                    done = true;
                }
                ui.label(egui::RichText::new("Arraste para mover; use a roda para aproximar.").size(11.5).color(p.faint));
            });
        });
        if reset {
            self.settings.pan_x = 0.5;
            self.settings.pan_y = 0.5;
            self.settings.zoom = 1.0;
            self.dirty = true;
        }
        if !open || done {
            self.adjusting = false;
            self.dirty = true;
            ctx.request_repaint();
        }
    }
}
/// The presets offered in Aparência. They set both the theme and the backdrop;
/// the settings page applies the appearance part.
pub const PRESETS: [(&str, &str, bool, &str, &str); 10] = [
    ("papel", "Papel", false, "", "O Ateliet como ele nasceu: papel claro, sem fundo."),
    ("shire", "Condado", false, "shire", "A toca na colina e a árvore do balanço, sob um véu de leitura."),
    ("shire-noite", "Condado, noite", true, "shire", "O Condado à noite: estrelas, vaga-lumes e janelas acesas."),
    ("koi", "Lago de carpas", false, "koi", "Um lago visto de cima, com ondulações e carpas."),
    ("dunas", "Dunas", false, "dunes", "Dunas em dither sob um sol terracota."),
    ("zeron-violeta", "Crepúsculo", false, "z-violet-dusk", "As camadas do Zeron sob um céu violeta."),
    ("zeron-farol", "Farol", true, "z-lighthouse", "O farol do Zeron em camadas, à noite."),
    ("aurora", "Aurora", true, "z-aurora", "A aurora do Zeron sob o papel escuro."),
    ("reticula", "Alvorada em retícula", false, "theme-halftone-dawn", "A cena oficial Halftone Dawn do theme-examples do Claude."),
    ("reticula-noite", "Crepúsculo em retícula", true, "theme-halftone-dusk", "A versão noturna oficial do theme-examples."),
];

pub fn preset(id: &str) -> Option<(bool, String, Settings, Option<[u8; 3]>)> {
    let id = match id {
        "vidro" => "zeron-violeta",
        "noite" => "zeron-farol",
        x => x,
    };
    let (_, _, dark, scene, _) = PRESETS.iter().find(|p| p.0 == id)?;
    let mut s = Settings::default();
    s.preset = id.to_string();
    let accent = match id {
        "shire" | "shire-noite" => Some([0xb0, 0x86, 0x4c]),
        "koi" => Some([0x2f, 0x7a, 0x72]),
        "dunas" => Some([0xb5, 0x5b, 0x3c]),
        "aurora" => Some([0x8d, 0x9c, 0xf2]),
        "zeron-violeta" => Some([0x8a, 0x6f, 0xd6]),
        "zeron-farol" => Some([0x4f, 0x8f, 0xa8]),
        "reticula" => Some([0xd4, 0x5c, 0x3d]),
        "reticula-noite" => Some([0x7f, 0x90, 0xba]),
        _ => None,
    };
    if scene.is_empty() {
        s.kind = Kind::None;
    } else {
        s.kind = Kind::Scene;
        s.scene = scene.to_string();
        s.paper = if *dark { 0.90 } else { 0.88 };
        s.dim = if *dark { 0.14 } else { 0.03 };
        s.layout = match *scene {
            "shire" | "koi" | "dunes" | "z-violet-dusk" | "z-lighthouse" | "theme-halftone-dawn" | "theme-halftone-dusk" => "column".to_string(),
            _ => "continuous".to_string(),
        };
        if *scene == "shire" {
            s.effect = "dither".to_string();
            s.intensity = "subtle".to_string();
            s.fade = false;
            s.paper = if *dark { 0.86 } else { 0.82 };
        }
    }
    Some((*dark, scene.to_string(), s, accent))
}

/// The list of scenes for the settings page.
pub fn scenes() -> &'static [(&'static str, &'static str, &'static str)] {
    &scene::SCENES
}

pub fn scene_label(id: &str) -> &'static str {
    scene::label(id)
}

/// The file name shown in Aparência, without the `vault:` marker.
pub fn stored_name(stored: &str) -> String {
    let p = stored.strip_prefix("vault:").unwrap_or(stored);
    std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
