//! Frame-by-frame 2D animation on the cinema timeline, reusing the visual
//! studio's drawing document (`.storyboard`, `.clip`/PSD imports and images).
//!
//! The document stays a `BoardDoc`: drawings are its frames, their hold is
//! the frame's `duration` in frames (the exposure sheet / x-sheet), and the
//! layer stack already carries line art, colour and background layers. This
//! module adds the animation view on top: sheet cells, holds and loops,
//! layer roles, a cached frame renderer with onion skin / light table, and
//! image-sequence export. Video/MP4 export happens through the unified NLE
//! (a `ClipSource::Animation2D`) or the render queue.

use crate::board::clip::board_from_clip;
use crate::board::compose::{self, Options, Pictures};
use crate::board::doc::BoardDoc;
use crate::board::tile::{encode_png, mul255, unpremultiply};
use crate::board::paint::{apply_image, Mode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

pub const FORMAT: &str = "techne.anim2d/1";
pub const ALLOWED_EXTENSIONS: [&str; 7] = ["storyboard", "clip", "psd", "psb", "png", "jpg", "jpeg"];

fn default_fps() -> u32 {
    24
}

/// What a drawing layer is for, in the animator's terms (line art, colour,
/// background). The role is a label for the x-sheet/list and can be set by
/// hand; rendering always composites the real layer stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawingRole {
    #[default]
    Other,
    LineArt,
    Color,
    Background,
}

impl DrawingRole {
    pub const ALL: [DrawingRole; 4] = [
        DrawingRole::LineArt,
        DrawingRole::Color,
        DrawingRole::Background,
        DrawingRole::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DrawingRole::LineArt => "arte-final",
            DrawingRole::Color => "cor",
            DrawingRole::Background => "fundo",
            DrawingRole::Other => "outra",
        }
    }

    /// Heuristic used until the animator assigns a role by hand.
    pub fn classify(name: &str, kind: &str) -> DrawingRole {
        let low = name.to_lowercase();
        if low.contains("fundo") || low.contains("background") || low.contains("bg") || low.contains("paper") || low.contains("papel") || kind == "paper" {
            return DrawingRole::Background;
        }
        if low.contains("line") || low.contains("linha") || low.contains("arte-final") || low.contains("traço") || low.contains("traco") || low.contains("tinta") || low.contains("ink") {
            return DrawingRole::LineArt;
        }
        if low.contains("cor") || low.contains("color") || low.contains("paint") || low.contains("pintura") || low.contains("sombra") || low.contains("shadow") {
            return DrawingRole::Color;
        }
        DrawingRole::Other
    }
}

/// One drawing in the exposure sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExposureCell {
    /// Index of the drawing frame inside the storyboard.
    pub drawing: usize,
    pub name: String,
    /// First video frame of this hold (at the animation fps).
    pub start_frame: u32,
    /// How many video frames this drawing is held.
    pub hold_frames: u32,
    pub start_time: f64,
    pub duration: f64,
    /// Layer ids bottom-to-top for this drawing.
    pub layers: Vec<String>,
    /// Layer names with roles, bottom-to-top (what the x-sheet lists).
    pub layer_rows: Vec<LayerRow>,
    pub notes: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerRow {
    pub id: String,
    pub name: String,
    pub role: DrawingRole,
    pub visible: bool,
    pub opacity: f32,
    pub kind: String,
}

/// The exposure sheet (x-sheet) of a 2D animation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExposureSheet {
    pub fps: u32,
    pub total_frames: u32,
    pub duration: f64,
    pub cells: Vec<ExposureCell>,
    /// Loop range in drawing indices (inclusive), and the frame range.
    pub loop_start: usize,
    pub loop_end: usize,
    pub loop_on: bool,
}

impl ExposureSheet {
    /// Video frame where the loop region begins/ends (ends exclusive).
    pub fn loop_range_frames(&self) -> Option<(u32, u32)> {
        if !self.loop_on || self.cells.is_empty() {
            return None;
        }
        let a = self.cells.get(self.loop_start)?;
        let b = self.cells.get(self.loop_end.max(self.loop_start))?;
        let end = b.start_frame + b.hold_frames;
        if end > a.start_frame {
            Some((a.start_frame, end))
        } else {
            None
        }
    }

    /// Wraps a video frame into the loop region (when the loop is on and the
    /// playhead passed it).
    pub fn wrap_frame(&self, frame: u32) -> u32 {
        let Some((a, b)) = self.loop_range_frames() else { return frame.min(self.total_frames.saturating_sub(1)) };
        if frame < b || frame < a || b <= a {
            frame
        } else {
            a + (frame - a) % (b - a)
        }
    }

    /// Video frame -> drawing cell index at the wrapped time.
    pub fn cell_at_frame(&self, frame: u32) -> Option<usize> {
        if self.cells.is_empty() {
            return None;
        }
        let f = self.wrap_frame(frame.min(self.total_frames.saturating_sub(1)));
        self.cells
            .iter()
            .position(|c| f >= c.start_frame && f < c.start_frame + c.hold_frames)
            .or_else(|| self.cells.len().checked_sub(1))
    }

    pub fn cell_at_time(&self, time: f64) -> Option<usize> {
        if self.cells.is_empty() {
            return None;
        }
        let t = time.max(0.0);
        if let Some((a, b)) = self.loop_range_frames() {
            let ta = a as f64 / self.fps.max(1) as f64;
            let tb = b as f64 / self.fps.max(1) as f64;
            let t2 = if t >= tb && tb > ta { ta + (t - ta) % (tb - ta) } else { t };
            return self.cell_at_frame((t2 * self.fps.max(1) as f64).floor() as u32);
        }
        let f = (t * self.fps.max(1) as f64).floor() as u32;
        self.cell_at_frame(f)
    }

    /// Number of video frames covered by the sheet.
    pub fn hold_of(&self, drawing: usize) -> Option<u32> {
        self.cells.get(drawing).map(|c| c.hold_frames)
    }
}

/// A 2D animation saved in the cinema project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Animation2D {
    #[serde(default)]
    pub format: String,
    pub id: u64,
    pub name: String,
    /// Vault-relative or absolute source: `.storyboard`, `.clip`, `.psd/.psb`
    /// or an image (one-drawing animation).
    pub source: String,
    #[serde(default = "default_fps")]
    pub fps: u32,
    /// Where the animation starts on the unified timeline, in seconds.
    #[serde(default)]
    pub start: f64,
    /// Loop range in drawing indices (inclusive).
    #[serde(default)]
    pub loop_start: usize,
    #[serde(default)]
    pub loop_end: usize,
    #[serde(default)]
    pub loop_on: bool,
    /// Persisted preview toggle: onion skin (papel-cebola).
    #[serde(default)]
    pub onion: bool,
    #[serde(default)]
    pub onion_before: usize,
    #[serde(default)]
    pub onion_after: usize,
    #[serde(default)]
    pub light_table: bool,
    /// Manual layer roles (layer id -> role); unlisted layers use the name
    /// heuristic.
    #[serde(default)]
    pub roles: Vec<(String, DrawingRole)>,
}

impl Default for Animation2D {
    fn default() -> Self {
        Animation2D {
            format: FORMAT.into(),
            id: 0,
            name: "animação 2d".into(),
            source: String::new(),
            fps: default_fps(),
            start: 0.0,
            loop_start: 0,
            loop_end: 0,
            loop_on: false,
            onion: false,
            onion_before: 1,
            onion_after: 1,
            light_table: false,
            roles: Vec::new(),
        }
    }
}

fn resolve(root: &Path, source: &str) -> std::path::PathBuf {
    let p = Path::new(source);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    }
}

/// Loads a drawing source into a `BoardDoc`. `.clip`/PSD become a one-frame
/// layered storyboard (same importers as the visual studio); images become a
/// new animatic with the picture on its drawing layer.
pub fn load_board(root: &Path, source: &str, fps: u32) -> Result<(BoardDoc, String), String> {
    let abs = resolve(root, source);
    let ext = abs
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let fps = fps.max(1);
    match ext.as_str() {
        "storyboard" => {
            let doc = BoardDoc::open(&abs)?;
            Ok((doc, String::new()))
        }
        "clip" => {
            let bytes = std::fs::read(&abs).map_err(|e| format!("{source}: {e}"))?;
            let clip = crate::clipstudio::read(&bytes).map_err(|e| format!("{source}: {e}"))?;
            let (doc, approx) = board_from_clip(&clip, fps);
            let note = crate::board::clip::summary(&clip, &approx);
            Ok((doc, note))
        }
        "psd" | "psb" => {
            let bytes = std::fs::read(&abs).map_err(|e| format!("{source}: {e}"))?;
            let d = crate::psd::document(&bytes).map_err(|e| format!("{source}: {e}"))?;
            let (doc, approx) = board_from_clip(&d, fps);
            let note = crate::board::clip::summary(&d, &approx);
            Ok((doc, note))
        }
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => {
            let bytes = std::fs::read(&abs).map_err(|e| format!("{source}: {e}"))?;
            let img = image::load_from_memory(&bytes).map_err(|e| format!("{source}: imagem inválida: {e}"))?.to_rgba8();
            let (w, h) = (img.width().max(1), img.height().max(1));
            let mut doc = BoardDoc::new("animatic", w, h, crate::board::doc::PAPER, fps);
            doc.board["kind"] = json!("animatic");
            doc.board["frames"][0]["duration"] = json!(fps * 2);
            let layer = doc.active_layer(0);
            doc.layer_mut(&layer)["name"] = json!("imagem");
            let mut px = img.into_raw();
            for p in px.chunks_exact_mut(4) {
                let a = p[3] as u32;
                for c in p.iter_mut().take(3) {
                    *c = mul255(*c as u32, a) as u8;
                }
            }
            apply_image(&mut doc, &layer, 0, 0, w as usize, h as usize, &px, 1.0, Mode::Over);
            doc.mark_frame(0);
            Ok((doc, String::new()))
        }
        other => Err(format!(
            "{source}: formato 2D não suportado (.{other}); use .storyboard, .clip, .psd/.psb ou imagem"
        )),
    }
}

impl Animation2D {
    pub fn new(id: u64, name: &str, source: &str) -> Animation2D {
        Animation2D { id, name: name.into(), source: source.into(), ..Default::default() }
    }

    /// Opens a source and builds the cinema animation record with its fps,
    /// initial loop covering every drawing and onion configuration.
    pub fn from_source(root: &Path, id: u64, name: &str, source: &str) -> Result<Animation2D, String> {
        let (doc, _) = load_board(root, source, default_fps())?;
        let n = doc.frame_count().max(1);
        Ok(Animation2D {
            id,
            name: name.into(),
            source: source.into(),
            fps: doc.fps().max(1),
            loop_end: n - 1,
            ..Default::default()
        })
    }

    pub fn layer_role(&self, doc: &BoardDoc, layer_id: &str) -> DrawingRole {
        if let Some((_, r)) = self.roles.iter().find(|(id, _)| id == layer_id) {
            return *r;
        }
        let l = doc.layer(layer_id);
        let name = l["name"].as_str().unwrap_or("");
        let kind = l["kind"].as_str().unwrap_or("raster");
        DrawingRole::classify(name, kind)
    }

    pub fn set_layer_role(&mut self, layer_id: &str, role: DrawingRole) {
        if let Some(e) = self.roles.iter_mut().find(|(id, _)| id == layer_id) {
            e.1 = role;
        } else {
            self.roles.push((layer_id.to_string(), role));
        }
    }

    /// Builds the exposure sheet from the document's frames and durations.
    pub fn sheet(&self, doc: &BoardDoc) -> ExposureSheet {
        let fps = self.fps.max(1);
        let mut cells = Vec::new();
        let mut frame_cursor = 0u32;
        for i in 0..doc.frame_count() {
            let f = doc.frame(i);
            let hold = f["duration"].as_f64().unwrap_or(fps as f64 * 2.0).round().max(1.0) as u32;
            let layers = doc.frame_layers(i);
            let layer_rows = layers
                .iter()
                .map(|id| {
                    let l = doc.layer(id);
                    LayerRow {
                        id: id.clone(),
                        name: l["name"].as_str().unwrap_or("camada").to_string(),
                        role: self.layer_role(doc, id),
                        visible: l["visible"].as_bool().unwrap_or(true),
                        opacity: l["opacity"].as_f64().unwrap_or(1.0) as f32,
                        kind: l["kind"].as_str().unwrap_or("raster").to_string(),
                    }
                })
                .collect();
            cells.push(ExposureCell {
                drawing: i,
                name: f["name"].as_str().unwrap_or("").to_string(),
                start_frame: frame_cursor,
                hold_frames: hold,
                start_time: frame_cursor as f64 / fps as f64,
                duration: hold as f64 / fps as f64,
                layers,
                layer_rows,
                notes: f["notes"].clone(),
            });
            frame_cursor += hold;
        }
        let total_frames = frame_cursor;
        let last = cells.len().saturating_sub(1);
        ExposureSheet {
            fps,
            total_frames,
            duration: total_frames as f64 / fps as f64,
            cells,
            loop_start: self.loop_start.min(last),
            loop_end: self.loop_end.min(last).max(self.loop_start.min(last)),
            loop_on: self.loop_on,
        }
    }

    /// Writes the onion settings into the document's `onion` block so the
    /// shared compositor draws ghosts exactly like the paint studio.
    pub fn configure_onion(&self, doc: &mut BoardDoc) {
        doc.board["onion"]["enabled"] = json!(self.onion);
        doc.board["onion"]["before"] = json!(self.onion_before.clamp(0, 8));
        doc.board["onion"]["after"] = json!(self.onion_after.clamp(0, 8));
        if doc.board["onion"]["opacity"].as_f64().is_none() {
            doc.board["onion"]["opacity"] = json!(0.3);
        }
    }

    /// Changes one drawing's hold (frames, at this animation's fps).
    pub fn set_hold(&self, doc: &mut BoardDoc, drawing: usize, frames: u32) -> bool {
        if drawing >= doc.frame_count() {
            return false;
        }
        doc.board["frames"][drawing]["duration"] = json!(frames.max(1));
        doc.mark_frame(drawing);
        doc.touch();
        true
    }

    /// Adds `delta` frames to a drawing's hold (never below one frame).
    pub fn nudge_hold(&self, doc: &mut BoardDoc, drawing: usize, delta: i32) -> bool {
        if drawing >= doc.frame_count() {
            return false;
        }
        let cur = doc.frame(drawing)["duration"].as_f64().unwrap_or(24.0).round().max(1.0) as i32;
        self.set_hold(doc, drawing, (cur + delta).max(1) as u32)
    }

    /// The document file with the updated hold, written atomically.
    pub fn save_board(doc: &mut BoardDoc, path: &Path) -> Result<(), String> {
        let mut pics = Pictures::default();
        doc.save(path, |d, i| compose::thumbnail_png(d, &mut pics, i))
    }

    /// Number of video frames at the animation fps.
    pub fn total_frames(&self, doc: &BoardDoc) -> u32 {
        self.sheet(doc).total_frames
    }

    pub fn total_duration(&self, doc: &BoardDoc) -> f64 {
        self.sheet(doc).duration
    }
}

/// Straight RGBA rendering of one drawing with optional onion/light table.
pub fn render_drawing(
    doc: &mut BoardDoc,
    pics: &mut Pictures,
    anim: &Animation2D,
    drawing: usize,
    width: u32,
    height: u32,
    onion: bool,
    light_table: bool,
) -> Option<Vec<u8>> {
    if doc.frame_count() == 0 {
        return None;
    }
    let frame = drawing.min(doc.frame_count() - 1);
    anim.configure_onion(doc);
    let (w, h) = (doc.width() as usize, doc.height() as usize);
    let opts = Options {
        background: light_table,
        onion: onion && anim.onion,
        overlay: None,
        exporting: false,
    };
    let px = compose::region(doc, pics, frame, 0, 0, w, h, &opts);
    let straight = unpremultiply(&px);
    let img = image::RgbaImage::from_raw(w as u32, h as u32, straight)?;
    let out = if width > 0 && height > 0 && (width != w as u32 || height != h as u32) {
        image::imageops::resize(&img, width, height, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    Some(out.into_raw())
}

/// Cached 2D animation playback/renderer: loads the source once and renders
/// any time (holds/loops) at the requested size.
pub struct Renderer2D {
    pub doc: BoardDoc,
    pub pics: Pictures,
    pub anim: Animation2D,
    pub note: String,
}

impl Renderer2D {
    pub fn open(root: &Path, anim: &Animation2D) -> Result<Renderer2D, String> {
        let (doc, note) = load_board(root, &anim.source, anim.fps.max(1))?;
        Ok(Renderer2D { doc, pics: Pictures::default(), anim: anim.clone(), note })
    }

    pub fn sheet(&self) -> ExposureSheet {
        self.anim.sheet(&self.doc)
    }

    pub fn render_drawing(&mut self, drawing: usize, width: u32, height: u32, onion: bool, light_table: bool) -> Option<Vec<u8>> {
        render_drawing(&mut self.doc, &mut self.pics, &self.anim, drawing, width, height, onion, light_table)
    }

    /// Renders at local time (seconds), following holds and the loop range.
    pub fn render_at(&mut self, local_time: f64, width: u32, height: u32, onion: bool, light_table: bool) -> Option<Vec<u8>> {
        let sheet = self.sheet();
        let cell = sheet.cell_at_time(local_time)?;
        let drawing = sheet.cells.get(cell)?.drawing;
        self.render_drawing(drawing, width, height, onion, light_table)
    }

    /// Renders a video frame index directly (for frame-by-frame stepping).
    pub fn render_frame(&mut self, frame: u32, width: u32, height: u32, onion: bool, light_table: bool) -> Option<Vec<u8>> {
        let sheet = self.sheet();
        let cell = sheet.cell_at_frame(frame)?;
        let drawing = sheet.cells.get(cell)?.drawing;
        self.render_drawing(drawing, width, height, onion, light_table)
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        Animation2D::save_board(&mut self.doc, path)
    }
}

impl Animation2D {
    /// Exports one PNG per drawing in the exposure order (`0001.png`...), at
    /// full canvas or scaled by `scale` (1.0 = original).
    pub fn export_sequence(&self, root: &Path, out_dir: &Path, scale: f32, transparent: bool) -> Result<Vec<std::path::PathBuf>, String> {
        std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
        let (mut doc, _) = load_board(root, &self.source, self.fps.max(1))?;
        let mut pics = Pictures::default();
        let scale = scale.clamp(0.05, 4.0);
        let mut out = Vec::new();
        for i in 0..doc.frame_count() {
            let (sw, sh, px) = crate::board::export::frame_rgba(&mut doc, &mut pics, i, scale, true, transparent);
            let png = encode_png(&px, sw, sh);
            let path = out_dir.join(format!("{:04}.png", i + 1));
            std::fs::write(&path, png).map_err(|e| e.to_string())?;
            out.push(path);
        }
        Ok(out)
    }

    /// Renders one frame at local time (loads the source each call; for
    /// sequences use [`Renderer2D`] or the NLE export).
    pub fn render_at(&self, root: &Path, local_time: f64, width: u32, height: u32, onion: bool) -> Result<Vec<u8>, String> {
        let mut r = Renderer2D::open(root, self)?;
        r.render_at(local_time, width, height, onion, self.light_table)
            .ok_or_else(|| "não consegui desenhar o quadro 2D".to_string())
    }
}


impl Animation2D {
    /// Makes an editable `.storyboard` copy of this animation (used when the
    /// source was a `.clip`/PSD/image) and returns the updated record.
    pub fn to_storyboard(&self, root: &Path, rel: &str) -> Result<Animation2D, String> {
        let (mut doc, _) = load_board(root, &self.source, self.fps.max(1))?;
        let abs = resolve(root, rel);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        Animation2D::save_board(&mut doc, &abs)?;
        let mut out = self.clone();
        out.source = rel.to_string();
        out.loop_end = doc.frame_count().saturating_sub(1);
        Ok(out)
    }

    /// Exports the exposure sheet as an animated GIF (one image per drawing,
    /// its hold as the frame delay).
    pub fn export_gif(&self, root: &Path, out: &Path, max_width: u32) -> Result<usize, String> {
        use image::codecs::gif::{GifEncoder, Repeat};
        use image::{Delay, Frame};
        let mut r = Renderer2D::open(root, self)?;
        let sheet = r.sheet();
        if sheet.cells.is_empty() {
            return Err("a animação não tem desenhos".into());
        }
        let (dw, dh) = (r.doc.width().max(1), r.doc.height().max(1));
        let scale = if max_width == 0 || max_width >= dw {
            1.0
        } else {
            max_width as f32 / dw as f32
        };
        let w = ((dw as f32 * scale).round() as u32).max(1);
        let h = ((dh as f32 * scale).round() as u32).max(1);
        if let Some(dir) = out.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
        }
        let file = std::fs::File::create(out).map_err(|e| e.to_string())?;
        let mut enc = GifEncoder::new(file);
        enc.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
        let fps = self.fps.max(1) as f64;
        let mut count = 0;
        for cell in &sheet.cells {
            let rgba = r
                .render_drawing(cell.drawing, w, h, false, true)
                .ok_or_else(|| "não consegui desenhar o quadro 2D".to_string())?;
            let img = image::RgbaImage::from_raw(w, h, rgba).ok_or_else(|| "quadro 2D inválido".to_string())?;
            let delay_ms = ((cell.hold_frames as f64 * 1000.0 / fps).round() as u32).max(10);
            let frame = Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1));
            enc.encode_frame(frame).map_err(|e| e.to_string())?;
            count += 1;
        }
        Ok(count)
    }

    /// Exports the animation directly to MP4 with ffmpeg (same encoder and
    /// settings as the cinema exporter, holds expanded to video frames).
    pub fn export_mp4(
        &self,
        root: &Path,
        out: &Path,
        scale: f32,
        settings: Option<&crate::nle::ExportSettings>,
        progress: &mut dyn FnMut(f32),
    ) -> Result<std::path::PathBuf, String> {
        use std::io::Write as _;
        let ff = crate::board::export::ffmpeg_path().ok_or_else(|| {
            let hint = if cfg!(windows) { "winget install Gyan.FFmpeg" } else if cfg!(target_os = "macos") { "brew install ffmpeg" } else { "sudo apt install ffmpeg" };
            format!("Para exportar o filme, instale o ffmpeg ({hint}).")
        })?;
        let mut r = Renderer2D::open(root, self)?;
        let sheet = r.sheet();
        if sheet.cells.is_empty() {
            return Err("a animação não tem desenhos".into());
        }
        let settings = settings.cloned().unwrap_or_default();
        let (w, h) = settings.dims(r.doc.width(), r.doc.height(), scale.clamp(0.05, 4.0));
        let fps = self.fps.max(1) as f64;
        let total_frames = sheet.total_frames.max(1);
        if let Some(dir) = out.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
        }
        let mut cmd = crate::util::command(&ff);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &format!("{fps:.3}"), "-i", "-"]);
        for a in settings.ffmpeg_codec_args() {
            cmd.arg(a);
        }
        if out.extension().map(|e| e.to_string_lossy().to_lowercase()).is_some_and(|e| e == "mp4" || e == "mov") {
            cmd.args(["-movflags", "+faststart"]);
        }
        cmd.arg(out);
        cmd.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let mut stdin = child.stdin.take().ok_or("ffmpeg sem stdin")?;
        let mut done = 0u32;
        for cell in &sheet.cells {
            let rgba = r
                .render_drawing(cell.drawing, w, h, false, true)
                .ok_or_else(|| "não consegui desenhar o quadro 2D".to_string())?;
            let copies = cell.hold_frames.max(1).min(total_frames.saturating_sub(done).max(1));
            for _ in 0..copies {
                stdin.write_all(&rgba).map_err(|e| format!("ffmpeg fechou: {e}"))?;
                done += 1;
                progress((done as f32 / total_frames as f32).min(1.0));
                if done >= total_frames {
                    break;
                }
            }
            if done >= total_frames {
                break;
            }
        }
        drop(stdin);
        let o = child.wait_with_output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("o ffmpeg falhou").trim().to_string());
        }
        Ok(out.to_path_buf())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storyboard_with_two_drawings(dir: &Path) -> String {
        let mut doc = BoardDoc::new("animatic", 160, 90, crate::board::doc::PAPER, 12);
        doc.board["frames"][0]["duration"] = json!(4);
        doc.board["frames"][0]["name"] = json!("pose A");
        let l0 = doc.active_layer(0);
        doc.tile_mut(&l0, 0, 0).dab(20.0, 20.0, 4.0, 1.0, [20, 20, 20], 1.0, crate::board::tile::DabMode::Over);
        let n = doc.add_frame(1);
        doc.board["frames"][n]["duration"] = json!(8);
        doc.board["frames"][n]["name"] = json!("pose B");
        let l1 = doc.active_layer(n);
        doc.tile_mut(&l1, 0, 0).dab(80.0, 40.0, 4.0, 1.0, [200, 30, 30], 1.0, crate::board::tile::DabMode::Over);
        doc.layer_mut(&l0)["name"] = json!("line art");
        let mut pics = Pictures::default();
        let path = dir.join("anim.storyboard");
        doc.save(&path, |d, i| compose::thumbnail_png(d, &mut pics, i)).unwrap();
        "anim.storyboard".into()
    }

    #[test]
    fn a_folha_de_exposicao_le_holds_e_mapeia_tempo_para_desenho() {
        let d = tempfile::tempdir().unwrap();
        let src = storyboard_with_two_drawings(d.path());
        let anim = Animation2D::from_source(d.path(), 1, "anim", &src).unwrap();
        assert_eq!(anim.fps, 12);
        assert_eq!(anim.loop_end, 1);
        let (doc, _) = load_board(d.path(), &src, 12).unwrap();
        let sheet = anim.sheet(&doc);
        assert_eq!(sheet.cells.len(), 2);
        assert_eq!((sheet.cells[0].hold_frames, sheet.cells[1].hold_frames), (4, 8));
        assert_eq!(sheet.total_frames, 12);
        assert!((sheet.duration - 1.0).abs() < 1e-9);
        assert_eq!(sheet.cell_at_frame(0), Some(0));
        assert_eq!(sheet.cell_at_frame(3), Some(0));
        assert_eq!(sheet.cell_at_frame(4), Some(1));
        assert_eq!(sheet.cell_at_time(0.34), Some(1));
        // layer roles from names
        assert_eq!(sheet.cells[0].layer_rows.iter().any(|l| l.role == DrawingRole::LineArt), true);
        assert!(DrawingRole::classify("BG fundo", "raster") == DrawingRole::Background);
        assert!(DrawingRole::classify("cores", "raster") == DrawingRole::Color);
    }

    #[test]
    fn loop_corta_no_intervalo_escolhido_e_repete() {
        let d = tempfile::tempdir().unwrap();
        let src = storyboard_with_two_drawings(d.path());
        let mut anim = Animation2D::from_source(d.path(), 1, "anim", &src).unwrap();
        anim.loop_on = true;
        anim.loop_start = 1;
        anim.loop_end = 1;
        let (doc, _) = load_board(d.path(), &src, 12).unwrap();
        let sheet = anim.sheet(&doc);
        assert_eq!(sheet.loop_range_frames(), Some((4, 12)));
        // frames after the final drawing wrap into the loop (4..12)
        assert_eq!(sheet.cell_at_frame(12), Some(1));
        assert_eq!(sheet.cell_at_frame(15), Some(1));
        assert_eq!(sheet.wrap_frame(0), 0, "antes do loop fica onde está");
        anim.loop_start = 0;
        anim.loop_end = 0;
        let sheet = anim.sheet(&doc);
        assert_eq!(sheet.loop_range_frames(), Some((0, 4)));
        assert_eq!(sheet.cell_at_frame(5), Some(0));
        assert_eq!(sheet.cell_at_frame(9), Some(0));
    }

    #[test]
    fn segurar_um_desenho_muda_a_duracao_e_salva() {
        let d = tempfile::tempdir().unwrap();
        let src = storyboard_with_two_drawings(d.path());
        let anim = Animation2D::from_source(d.path(), 1, "anim", &src).unwrap();
        let (mut doc, _) = load_board(d.path(), &src, 12).unwrap();
        assert!(anim.nudge_hold(&mut doc, 0, 3));
        assert_eq!(anim.sheet(&doc).cells[0].hold_frames, 7);
        assert_eq!(anim.sheet(&doc).cells[1].start_frame, 7);
        assert!(anim.set_hold(&mut doc, 1, 2));
        assert_eq!(anim.sheet(&doc).total_frames, 9);
        assert!(!anim.set_hold(&mut doc, 9, 1));
        Animation2D::save_board(&mut doc, &d.path().join("anim.storyboard")).unwrap();
        let reloaded = BoardDoc::open(&d.path().join("anim.storyboard")).unwrap();
        assert_eq!(reloaded.frame(0)["duration"], json!(7));
        assert_eq!(reloaded.frame(1)["duration"], json!(2));
    }

    #[test]
    fn renderiza_desenho_com_papel_cebola_e_mesa_de_luz() {
        let d = tempfile::tempdir().unwrap();
        let src = storyboard_with_two_drawings(d.path());
        let anim = Animation2D::from_source(d.path(), 1, "anim", &src).unwrap();
        let mut r = Renderer2D::open(d.path(), &anim).unwrap();
        let a = r.render_frame(0, 160, 90, false, true).unwrap();
        let b = r.render_frame(8, 160, 90, false, true).unwrap();
        assert_ne!(a, b, "desenhos diferentes mudam o quadro");
        // at frame 5 we are on drawing B (hold 4..12); onion shows A's ink
        let plain = r.render_drawing(1, 160, 90, false, true).unwrap();
        let mut with_onion = anim.clone();
        with_onion.onion = true;
        with_onion.onion_before = 1;
        let mut r2 = Renderer2D::open(d.path(), &with_onion).unwrap();
        let ghost = r2.render_drawing(1, 160, 90, true, true).unwrap();
        assert_ne!(plain, ghost, "o papel-cebola desenha o quadro anterior");
        // light table off keeps alpha outside the paper transparent
        let no_table = r.render_drawing(0, 160, 90, false, false).unwrap();
        assert_eq!(no_table.len(), 160 * 90 * 4);
        // render_at follows holds: 0.35 s * 12 = frame 4 -> drawing B
        let at = r.render_at(0.35, 80, 45, false, true).unwrap();
        let b_small = r.render_drawing(1, 80, 45, false, true).unwrap();
        assert_eq!(at, b_small);
    }

    #[test]
    fn exporta_sequencia_de_pngs() {
        let d = tempfile::tempdir().unwrap();
        let src = storyboard_with_two_drawings(d.path());
        let anim = Animation2D::from_source(d.path(), 1, "anim", &src).unwrap();
        let out_dir = d.path().join("seq");
        let files = anim.export_sequence(d.path(), &out_dir, 0.5, false).unwrap();
        assert_eq!(files.len(), 2);
        for (i, f) in files.iter().enumerate() {
            assert!(f.is_file(), "{f:?}");
            let img = image::open(f).unwrap();
            assert_eq!((img.width(), img.height()), (80, 45), "seq {i}");
        }
    }

    #[test]
    fn imagem_vira_animacao_de_um_desenho() {
        let d = tempfile::tempdir().unwrap();
        let img = image::RgbaImage::from_pixel(32, 20, image::Rgba([10, 200, 30, 255]));
        img.save(d.path().join("quadro.png")).unwrap();
        let anim = Animation2D::from_source(d.path(), 2, "quadro", "quadro.png").unwrap();
        assert_eq!(anim.fps, 24);
        let mut r = Renderer2D::open(d.path(), &anim).unwrap();
        assert_eq!(r.sheet().cells.len(), 1);
        assert_eq!(r.doc.width(), 32);
        let px = r.render_drawing(0, 32, 20, false, true).unwrap();
        assert_eq!(&px[0..3], &[10, 200, 30]);
    }

    #[test]
    fn formato_2d_desconhecido_da_erro_claro() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("x.svg"), "<svg/>").unwrap();
        let e = Animation2D::from_source(d.path(), 1, "x", "x.svg").unwrap_err();
        assert!(e.contains(".storyboard") && e.contains(".clip"), "{e}");
    }

    #[test]
    fn exporta_gif_e_mp4_da_animacao_e_converte_em_storyboard_editavel() {
        let d = tempfile::tempdir().unwrap();
        let src = storyboard_with_two_drawings(d.path());
        let anim = Animation2D::from_source(d.path(), 1, "anim", &src).unwrap();
        let gif = d.path().join("anim.gif");
        let n = anim.export_gif(d.path(), &gif, 96).unwrap();
        assert_eq!(n, 2);
        let bytes = std::fs::read(&gif).unwrap();
        assert!(bytes.starts_with(b"GIF89a"), "cabeçalho GIF");
        assert!(bytes.len() > 64);
        let decoded = image::open(&gif).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (96, 54));

        if crate::board::export::ffmpeg_path().is_some() {
            let mp4 = d.path().join("anim.mp4");
            let mut last = 0.0;
            anim.export_mp4(d.path(), &mp4, 0.5, None, &mut |p| last = p).unwrap();
            assert!(last > 0.99);
            let info = crate::media::video_info(&mp4).unwrap();
            assert_eq!((info.width, info.height), (80, 44), "{info:?}");
            assert!(info.seconds > 0.8, "{info:?}");
        }

        // an image source materialized into a .storyboard becomes editable
        let img = image::RgbaImage::from_pixel(32, 20, image::Rgba([90, 40, 200, 255]));
        img.save(d.path().join("quadro.png")).unwrap();
        let from_img = Animation2D::from_source(d.path(), 2, "quadro", "quadro.png").unwrap();
        let converted = from_img.to_storyboard(d.path(), "Storyboard/quadro.storyboard").unwrap();
        assert!(converted.source.ends_with(".storyboard"));
        assert!(d.path().join("Storyboard/quadro.storyboard").is_file());
        let (doc, _) = load_board(d.path(), &converted.source, 24).unwrap();
        assert_eq!(doc.width(), 32);
        let reloaded = Animation2D::from_source(d.path(), 3, "quadro", &converted.source).unwrap();
        assert!(reloaded.source.ends_with(".storyboard"));
    }

}
