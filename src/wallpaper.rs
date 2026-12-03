//! Wallpapers and the liquid-glass material.
//!
//! A wallpaper is a scene drawn by `scene.rs`, a still or animated image, or a
//! video decoded by AVFoundation (`wallpaper/video.rs`). It is painted on
//! egui's background layer, under every panel. Panels ask for `glass`: the
//! wallpaper is repeated inside the panel blurred, with a tint, a slight lens
//! distortion, a sheen and grain, and the panel's content is drawn on top.
//! This is the egui equivalent of CSS `backdrop-filter` over a fixed scene,
//! which is what the Claude themes in the reference do.
//!
//! Settings live in `.obsidian/ateliet/wallpaper.json`, next to the vault, and
//! are kept apart from Obsidian's `appearance.json`.

mod blur;
pub mod effects;
#[cfg(feature = "glow-glass")]
mod glass;
mod liquid;
mod parallax;
mod scene;
mod video;
mod wgpu_glass;

use crate::config::VaultConfig;
use crate::kit;
use crate::theme::Palette;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    pub glass: bool,
    /// How much of the panel is the theme's own colour: 0.35 is very clear,
    /// 0.95 is almost paper.
    pub veil: f32,
    /// Blur radius in screen points.
    pub blur: f32,
    /// How much of the sharp scene is laid over the frosted one (0..0.5).
    pub detail: f32,
    /// A black wash over the wallpaper (0..0.7).
    pub dim: f32,
    /// The lens bend at the edges of a glass panel (0..1).
    pub bend: f32,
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
            glass: false,
            veil: 0.16,
            blur: 14.0,
            detail: 0.12,
            dim: 0.03,
            bend: 0.35,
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
            glass: v["glass"].as_bool().unwrap_or(d.glass),
            veil: f("veil", d.veil).clamp(0.0, 0.60),
            blur: f("blur", d.blur).clamp(0.0, 64.0),
            detail: f("detail", d.detail).clamp(0.0, 0.55),
            dim: f("dim", d.dim).clamp(0.0, 0.70),
            bend: f("bend", d.bend).clamp(0.0, 1.0),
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
            preset: v["preset"].as_str().unwrap_or("").to_string(),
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
                "glass": self.glass,
                "veil": self.veil,
                "blur": self.blur,
                "detail": self.detail,
                "dim": self.dim,
                "bend": self.bend,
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
    /// Average luminance of the blurred scene, for adapting the veil.
    luma: f32,
    sharp: Option<TextureHandle>,
    blur: Option<TextureHandle>,
    /// A sharper frost for the lens rim (the rim of real glass is clearer
    /// than its body, but never a hard cut).
    rim_blur: Option<TextureHandle>,
    /// The GLSL Liquid Glass material; `None` falls back to the CPU frost.
    #[cfg(feature = "glow-glass")]
    glass: Option<Arc<glass::Glass>>,
    /// Native wgpu glass (eframe 0.38): the liquid-rust callback state.
    pub native: Option<Arc<wgpu_glass::Shared>>,
    pub wgpu_format: eframe::egui_wgpu::wgpu::TextureFormat,
    /// The GL context, so a vault opened later can attach the material to
    /// the new wallpaper (opening a vault replaces the whole Wallpaper).
    #[cfg(feature = "glow-glass")]
    pub gl: Option<Arc<eframe::glow::Context>>,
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
    last_blur: Instant,
    blur_key: (i32, i32),
    blur_pending: bool,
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
            luma: 0.5,
            sharp: None,
            blur: None,
            rim_blur: None,
            #[cfg(feature = "glow-glass")]
            glass: None,
            native: None,
            wgpu_format: eframe::egui_wgpu::wgpu::TextureFormat::Bgra8UnormSrgb,
            #[cfg(feature = "glow-glass")]
            gl: None,
            raw: None,
            fx_key: String::new(),
            old: None,
            adjusting: false,
            mapping: Mapping { rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)) },
            screen: Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)),
            started: Instant::now(),
            last_blur: Instant::now() - Duration::from_secs(1),
            blur_key: (0, 0),
            blur_pending: false,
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

    /// Build the GLSL material on the real GL context. Tests and other
    /// renderers simply keep the CPU frost.
    #[cfg(feature = "glow-glass")]
    pub fn attach_gl(&mut self, gl: Arc<eframe::glow::Context>) {
        self.glass = glass::Glass::new(&gl).map(Arc::new);
        self.gl = Some(gl);
    }

    /// Native eframe 0.38 path: liquid-rust via `egui_wgpu` callbacks.
    pub fn attach_wgpu(&mut self, state: &eframe::egui_wgpu::RenderState) {
        self.wgpu_format = state.target_format;
        self.native = Some(Arc::new(wgpu_glass::Shared::new(state.target_format)));
        self.update_native_content();
    }

    /// The wallpaper as a screen-shaped RGBA image, top-down.
    fn update_native_content(&mut self) {
        let Some(native) = &self.native else { return };
        let Some(frame) = &self.frame else { return };
        let screen = self.screen;
        // Match the wallpaper's on-screen size (in points): the print
        // effects are baked at this scale, so a half-resolution copy would
        // double the size of their cells inside the glass.
        let w = screen.width().round().clamp(320.0, 1600.0) as usize;
        let h = (w as f32 / (screen.width() / screen.height().max(1.0)).max(0.2)).round().clamp(200.0, 1600.0) as usize;
        let map = Mapping::cover(frame.size(), screen, 1.0, self.settings.zoom, Vec2::new(self.settings.pan_x, self.settings.pan_y));
        let (fw, fh) = (frame.size()[0], frame.size()[1]);
        let pixels = frame.pixels();
        let mut out = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let px = screen.min.x + (x as f32 + 0.5) / w as f32 * screen.width();
                let py = screen.min.y + (y as f32 + 0.5) / h as f32 * screen.height();
                let u = ((px - map.rect.min.x) / map.rect.width().max(1.0)).clamp(0.0, 1.0);
                let v = ((py - map.rect.min.y) / map.rect.height().max(1.0)).clamp(0.0, 1.0);
                // Bilinear, like the wallpaper's own texture filter: the
                // parallax scenes are small and a nearest upscale would show
                // as blocks under the glass.
                let sx = (u * (fw - 1) as f32).clamp(0.0, (fw - 1) as f32);
                let sy = (v * (fh - 1) as f32).clamp(0.0, (fh - 1) as f32);
                let (x0, y0) = (sx as usize, sy as usize);
                let (x1, y1) = ((x0 + 1).min(fw - 1), (y0 + 1).min(fh - 1));
                let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
                let at = |x: usize, y: usize| pixels[y * fw + x];
                let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
                let mix = |p: u8, q: u8, r: u8, s: u8| {
                    let top = p as f32 + (q as f32 - p as f32) * fx;
                    let bottom = r as f32 + (s as f32 - r as f32) * fx;
                    (top + (bottom - top) * fy).round().clamp(0.0, 255.0) as u8
                };
                let i = (y * w + x) * 4;
                out[i] = mix(a.r(), b.r(), c.r(), d.r());
                out[i + 1] = mix(a.g(), b.g(), c.g(), d.g());
                out[i + 2] = mix(a.b(), b.b(), c.b(), d.b());
                out[i + 3] = 255;
            }
        }
        native.set_content(w as u32, h as u32, out);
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

    /// Whether the panels should actually ask for glass: the setting is on and
    /// there is a wallpaper (or a scene that will render on the first tick).
    pub fn glass_on(&self) -> bool {
        self.settings.glass && (self.blur.is_some() || self.settings.kind == Kind::Scene)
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
        self.blur = None;
        self.rim_blur = None;
        self.blur_pending = true;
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
                // render immediately so the glass has something to blur this frame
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
            self.blur_pending = true;
        }
        // pickers and image decoders deliver on their own threads
        if let Some(rx) = &self.loader {
            if let Ok(done) = rx.try_recv() {
                self.loader = None;
                match done {
                    Loaded::Still(img) => {
                        self.gif = None;
                        self.set_frame(ctx, img);
                        self.blur_pending = true;
                    }
                    Loaded::Gif(frames) => {
                        let first = frames[0].0.clone();
                        let next = Instant::now() + frames[0].1;
                        self.gif = Some(GifPlay { frames, index: 0, next });
                        self.set_frame(ctx, first);
                        self.blur_pending = true;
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
                self.push_frame(ctx);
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
                self.blur_pending = true;
            }
            schedule = gif.next.saturating_duration_since(Instant::now()).max(Duration::from_millis(16));
        } else if self.frame.is_some() {
            animated = self.settings.parallax && delta.length() > 0.001;
            schedule = Duration::from_millis(16);
        }
        if let Some(img) = next {
            self.set_frame(ctx, img);
        }

        // the frost follows the scene, but not on every frame
        let key = ((self.settings.blur * 10.0) as i32, self.screen.width() as i32);
        if key != self.blur_key {
            self.blur_key = key;
            self.blur_pending = true;
        }
        if self.blur_pending && (self.settings.kind == Kind::Image || self.gif.is_none() || self.last_blur.elapsed() >= Duration::from_millis(100)) {
            self.make_blur(ctx);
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
                self.settings.kind = kind;
                if let Some(root) = &self.root {
                    self.settings.path = store_path(root, &path);
                } else {
                    self.settings.path = path.display().to_string();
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
        self.push_frame(ctx);
    }

    /// Prints the raw frame with the effect in force and puts it on screen.
    fn push_frame(&mut self, ctx: &egui::Context) {
        let Some(raw) = self.raw.as_ref() else { return };
        let light = !ctx.global_style().visuals.dark_mode;
        let mut img = raw.clone();
        effects::apply(&mut img, &self.settings.effect, &self.settings.intensity, &self.settings.density, self.settings.fade, light);
        self.fx_key = effects::key(&self.settings.effect, &self.settings.intensity, &self.settings.density, self.settings.fade, light);
        let options = if self.settings.kind == Kind::Scene { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
        match &mut self.sharp {
            Some(tex) => tex.set(img.clone(), options),
            None => self.sharp = Some(ctx.load_texture("ateliet-wallpaper", img.clone(), options)),
        }
        self.frame = Some(img);
        self.blur_pending = true;
        self.update_native_content();
    }

    fn make_blur(&mut self, ctx: &egui::Context) {
        let Some(src) = &self.frame else { return };
        let target = if src.size()[0] < 320 { src.size()[0] } else { 320 };
        let radius = self.settings.blur * target as f32 / self.screen.width().max(1.0);
        let out = blur::frost(src, target, radius);
        let n = out.pixels().len().max(1) as f32;
        self.luma = out.pixels().iter().map(|c| (c.r() as f32 * 0.2126 + c.g() as f32 * 0.7152 + c.b() as f32 * 0.0722) / 255.0).sum::<f32>() / n;
        let rim = blur::frost(src, target, (radius * 0.42).max(0.8));
        match &mut self.blur {
            Some(tex) => tex.set(out, TextureOptions::LINEAR),
            None => self.blur = Some(ctx.load_texture("ateliet-wallpaper-blur", out, TextureOptions::LINEAR)),
        }
        match &mut self.rim_blur {
            Some(tex) => tex.set(rim, TextureOptions::LINEAR),
            None => self.rim_blur = Some(ctx.load_texture("ateliet-wallpaper-lens", rim, TextureOptions::LINEAR)),
        }
        self.blur_pending = false;
        self.last_blur = Instant::now();
    }

    /// Paint the sharp wallpaper under every panel. Call before any panel.
    pub fn paint(&mut self, ctx: &egui::Context) {
        if let Some(native) = &self.native {
            native.begin_frame();
        }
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
        // A new picture crossfades over the one it replaces for 320 ms.
        let mut fading = false;
        if let Some((old, started)) = &self.old {
            let t = (started.elapsed().as_secs_f32() / 0.32).clamp(0.0, 1.0);
            if t < 1.0 {
                painter.image(old.id(), mapping.rect, Mapping::FULL, Color32::WHITE);
                fading = true;
            }
        }
        let alpha = if fading {
            if let Some((_, started)) = &self.old {
                (started.elapsed().as_secs_f32() / 0.32 * 255.0) as u8
            } else {
                255
            }
        } else {
            255
        };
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

    /// The glass surface of a panel. The panel's frame must be transparent;
    /// this paints the whole `ui.clip_rect()` before its content. `delta`
    /// lets sidebars be a little more paper than the page in the centre.
    pub fn glass_at(&mut self, ui: &egui::Ui, fill: Color32, p: Palette, delta: f32) {
        let rect = ui.clip_rect();
        self.glass_rect(ui, rect, fill, p, delta, 0.0, 0.0);
    }

    /// A rounded, floating pane of glass. The area outside it keeps the sharp
    /// wallpaper, which is what makes the pane read as a slab instead of a
    /// tinted rectangle.
    pub fn glass_card(&mut self, ui: &egui::Ui, rect: Rect, fill: Color32, p: Palette, delta: f32, radius: f32) {
        self.glass_rect(ui, rect, fill, p, delta, radius, 0.0);
    }

    /// A pane whose left and right edges dissolve into the scene instead of
    /// ending on a line: the reading veil of a backdrop theme.
    pub fn glass_veil(&mut self, ui: &egui::Ui, rect: Rect, fill: Color32, p: Palette, delta: f32, radius: f32, feather: f32) {
        self.glass_rect(ui, rect, fill, p, delta, radius, feather);
    }

    fn glass_rect(&mut self, ui: &egui::Ui, rect: Rect, fill: Color32, p: Palette, delta: f32, radius: f32, _feather: f32) {
        if !p.glass || self.blur.is_none() || self.frame.is_none() {
            ui.painter().rect_filled(rect, 0.0, fill);
            return;
        }
        // A dark scene under a light theme (and a bright one under a dark
        // theme) gets a little more paper, so text keeps its contrast.
        let mut alpha = p.veil + delta;
        if (!p.dark && self.luma < 0.38) || (p.dark && self.luma > 0.62) {
            alpha += 0.10;
        }
        let alpha = alpha.clamp(0.0, 0.85);

        if let Some(native) = &self.native {
            let screen = ui.ctx().content_rect();
            let (cw, ch) = native.size();
            if cw > 0 && ch > 0 {
                let scale = cw as f32 / screen.width().max(1.0);
                let pane = liquid::Pane { x: (rect.min.x - screen.min.x) * scale, y: (rect.min.y - screen.min.y) * scale, w: rect.width() * scale, h: rect.height() * scale, radius: radius.max(0.0) * scale };
                let tint = [fill.r() as f32 / 255.0, fill.g() as f32 / 255.0, fill.b() as f32 / 255.0, alpha];
                native.add_pane(pane, tint, p.dark, self.settings.blur, scale);
                ui.painter().add(wgpu_glass::callback(native.clone(), rect, radius.max(0.0)));
                let r = radius.max(0.0);
                ui.painter().rect_stroke(rect.shrink(0.5), r, egui::Stroke::new(1.0_f32, crate::theme::veil(egui::Color32::WHITE, if p.dark { 0.22 } else { 0.38 })), egui::StrokeKind::Inside);
                ui.painter().rect_stroke(rect.shrink(1.6), (r - 1.0).max(0.0), egui::Stroke::new(1.0_f32, egui::Color32::from_black_alpha(if p.dark { 38 } else { 16 })), egui::StrokeKind::Inside);
                return;
            }
        }
        #[cfg(feature = "glow-glass")]
        if let Some(shader) = &self.glass {
            let cap = rect.expand(48.0).intersect(ui.ctx().content_rect());
            let args = glass::Args {
                radius: radius.max(0.0),
                tint: fill,
                veil: alpha,
                dark: p.dark,
                frost: self.settings.blur,
                pane: [rect.min.x - cap.min.x, rect.min.y - cap.min.y, rect.width(), rect.height()],
            };
            ui.painter().add(egui::Shape::Callback(glass::callback(shader.clone(), cap, args)));
            // The lit outer line and the darkened hairline just inside it:
            // the edge that reads as glass even over a flat backdrop.
            let r = if radius > 0.0 { radius } else { 0.0 };
            ui.painter().rect_stroke(rect.shrink(0.5), r, egui::Stroke::new(1.0_f32, crate::theme::veil(egui::Color32::WHITE, if p.dark { 0.22 } else { 0.38 })), egui::StrokeKind::Inside);
            ui.painter().rect_stroke(rect.shrink(1.6), (r - 1.0).max(0.0), egui::Stroke::new(1.0_f32, egui::Color32::from_black_alpha(if p.dark { 38 } else { 16 })), egui::StrokeKind::Inside);
            return;
        }

        // CPU fallback for other renderers and for tests. Premultiply in
        // gamma space: egui blends sRGB values here, and a linear premultiply
        // of white turns a 30% veil almost opaque.
        let painter = ui.painter().clone();
        let uv = self.mapping.uv(rect);
        let bend = self.settings.bend;
        glass_image(&painter, self.blur.as_ref().unwrap().id(), rect, uv, bend, Color32::WHITE);
        if self.settings.detail > 0.001 {
            if let Some(sharp) = &self.sharp {
                glass_image(&painter, sharp.id(), rect, uv, bend, Color32::from_rgba_premultiplied((self.settings.detail * 255.0) as u8, (self.settings.detail * 255.0) as u8, (self.settings.detail * 255.0) as u8, (self.settings.detail * 255.0) as u8));
            }
        }
        if self.settings.dim > 0.0 {
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha((self.settings.dim * 0.65 * 255.0) as u8));
        }
        painter.rect_filled(rect, 0.0, crate::theme::veil(fill, alpha));

        // a sheen from the top and a shadow at the bottom
        let sheen = (rect.height() * 0.42).min(90.0);
        if sheen > 2.0 {
            let mut mesh = egui::Mesh::default();
            let top = Color32::from_rgba_premultiplied(if p.dark { 8 } else { 14 }, if p.dark { 8 } else { 14 }, if p.dark { 8 } else { 14 }, if p.dark { 8 } else { 14 });
            let clear = Color32::TRANSPARENT;
            mesh.vertices.push(egui::epaint::Vertex { pos: rect.left_top(), uv: egui::epaint::WHITE_UV, color: top });
            mesh.vertices.push(egui::epaint::Vertex { pos: rect.right_top(), uv: egui::epaint::WHITE_UV, color: top });
            mesh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(rect.left(), rect.top() + sheen), uv: egui::epaint::WHITE_UV, color: clear });
            mesh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(rect.right(), rect.top() + sheen), uv: egui::epaint::WHITE_UV, color: clear });
            mesh.indices = vec![0, 1, 2, 2, 1, 3];
            painter.add(egui::Shape::mesh(mesh));
        }
        painter.hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0_f32, Color32::from_black_alpha(if p.dark { 60 } else { 16 })));
        painter.hline(rect.x_range(), rect.top() + 0.5, egui::Stroke::new(1.0_f32, crate::theme::veil(Color32::WHITE, if p.dark { 0.08 } else { 0.14 })));
        painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0_f32, p.border.gamma_multiply(0.55)), egui::StrokeKind::Inside);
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
fn glass_image(painter: &egui::Painter, tex: egui::TextureId, rect: Rect, uv: Rect, bend: f32, tint: Color32) {
    const N: usize = 14;
    let mut mesh = egui::Mesh::with_texture(tex);
    for j in 0..=N {
        let ty = j as f32 / N as f32;
        for i in 0..=N {
            let tx = i as f32 / N as f32;
            let dx = tx - 0.5;
            let dy = ty - 0.5;
            let r2 = dx * dx + dy * dy;
            let f = 1.0 + bend * 0.035 * r2;
            let sx = (0.5 + dx * f).clamp(0.0, 1.0);
            let sy = (0.5 + dy * f).clamp(0.0, 1.0);
            let pos = Pos2::new(rect.min.x + rect.width() * tx, rect.min.y + rect.height() * ty);
            let u = uv.min.x + uv.width() * sx;
            let v = uv.min.y + uv.height() * sy;
            mesh.vertices.push(egui::epaint::Vertex { pos, uv: Pos2::new(u, v), color: tint });
        }
    }
    for j in 0..N {
        for i in 0..N {
            let a = (j * (N + 1) + i) as u32;
            let b = a + 1;
            let c = a + (N as u32 + 1);
            let d = c + 1;
            mesh.indices.extend_from_slice(&[a, b, c, c, b, d]);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The presets offered in Aparência. They set both the theme and the backdrop;
/// the settings page applies the appearance part.
pub const PRESETS: [(&str, &str, bool, &str, &str); 12] = [
    ("papel", "Papel", false, "", "O Ateliet como ele nasceu: papel claro, sem fundo."),
    ("shire", "Condado", false, "shire", "A toca na colina e a árvore do balanço, sob um véu de leitura."),
    ("shire-noite", "Condado, noite", true, "shire", "O Condado à noite: estrelas, vaga-lumes e janelas acesas."),
    ("koi", "Lago de carpas", false, "koi", "Um lago visto de cima, com ondulações e carpas."),
    ("dunas", "Dunas", false, "dunes", "Dunas em dither sob um sol terracota."),
    ("vidro", "Vidro claro", false, "z-violet-dusk", "Vidro fosco sobre o crepúsculo do Zeron."),
    ("noite", "Vidro escuro", true, "z-lighthouse", "Vidro escuro sobre o farol do Zeron."),
    ("aurora", "Aurora", true, "z-aurora", "Vidro escuro sob a aurora do Zeron."),
    ("zeron-violeta", "Crepúsculo", false, "z-violet-dusk", "As camadas do Zeron sob um céu violeta."),
    ("zeron-farol", "Farol", true, "z-lighthouse", "O farol do Zeron em camadas, à noite."),
    ("reticula", "Alvorada em retícula", false, "theme-halftone-dawn", "A cena oficial Halftone Dawn do theme-examples do Claude."),
    ("reticula-noite", "Crepúsculo em retícula", true, "theme-halftone-dusk", "A versão noturna oficial do theme-examples."),
];

pub fn preset(id: &str) -> Option<(bool, String, Settings, Option<[u8; 3]>)> {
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
        s.glass = false;
    } else {
        s.kind = Kind::Scene;
        s.scene = scene.to_string();
        s.glass = true;
        s.veil = if *dark { 0.18 } else { 0.20 };
        s.blur = 14.0;
        s.detail = 0.14;
        s.dim = if *dark { 0.14 } else { 0.03 };
        s.bend = 0.42;
        s.layout = match *scene {
            "shire" | "koi" | "dunes" | "z-violet-dusk" | "z-lighthouse" | "theme-halftone-dawn" | "theme-halftone-dusk" => "column".to_string(),
            _ => "continuous".to_string(),
        };
        if *scene == "shire" {
            s.effect = "dither".to_string();
            s.intensity = "subtle".to_string();
            s.fade = false;
            s.veil = if *dark { 0.26 } else { 0.24 };
            s.blur = 13.0;
            s.detail = 0.24;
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
