//! The unified cinema timeline (NLE): video/audio tracks with clips whose
//! sources are video, audio, images, titles, solids, 3D stages, 2D drawings
//! and the project's own motion composition.
//!
//! Editing operations are pure data (split/cut, trim, move, ripple delete,
//! ripple trim, slice, speed, transitions). Rendering composites tracks in
//! straight RGBA at the requested size, caches 2D/3D/image/LUT work in
//! [`RenderCache`], mixes audio through the DAW decoder (`daw::render`) and
//! encodes through the system `ffmpeg`. Frames can be written to a per-job
//! cache directory and reused after an interrupted render.

use crate::anim2d::Renderer2D;
use crate::anim3d::StageRenderer;
use crate::color::{load_grade_lut, ColorGrade, Lut3D};
use crate::compositor::{Comp, RenderCache, TextSpec};
use crate::media;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

pub const NLE_FORMAT: &str = "techne.nle/1";
pub const AUDIO_RATE: u32 = 48_000;

fn one() -> f32 {
    1.0
}
fn default_enabled() -> bool {
    true
}
fn default_crf() -> u32 {
    18
}
fn default_codec() -> String {
    "h264".into()
}
fn default_audio_bitrate() -> u32 {
    192
}

// ── export settings ─────────────────────────────────────────────────────────

/// Output configuration of the cinema exporter (codec, bitrate/CRF and
/// optional resolution). Stored in the project and snapshotted into each
/// render queue job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportSettings {
    /// `h264`, `h265`/`hevc` or `vp9`.
    #[serde(default = "default_codec")]
    pub codec: String,
    /// Video bitrate in kbps; `0` uses CRF quality instead.
    #[serde(default)]
    pub bitrate_kbps: u32,
    #[serde(default = "default_crf")]
    pub crf: u32,
    /// Output width (None keeps the composition width).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Output height (None keeps the composition height).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default = "default_audio_bitrate")]
    pub audio_bitrate_kbps: u32,
}

impl Default for ExportSettings {
    fn default() -> Self {
        ExportSettings {
            codec: default_codec(),
            bitrate_kbps: 0,
            crf: default_crf(),
            width: None,
            height: None,
            audio_bitrate_kbps: default_audio_bitrate(),
        }
    }
}

impl ExportSettings {
    pub const CODECS: [(&'static str, &'static str); 4] = [
        ("h264", "H.264 (libx264)"),
        ("h265", "H.265/HEVC (libx265)"),
        ("vp9", "VP9 (libvpx-vp9)"),
        ("mpeg4", "MPEG-4 (mpeg4)"),
    ];

    pub fn codec_label(&self) -> &'static str {
        match self.codec.to_lowercase().as_str() {
            "h265" | "hevc" | "libx265" => "h265",
            "vp9" | "libvpx-vp9" => "vp9",
            "mpeg4" | "mpeg-4" => "mpeg4",
            _ => "h264",
        }
    }

    /// Output dimensions before the proxy scale: explicit (width,height)
    /// preserving aspect when only one side is set.
    pub fn base_dims(&self, comp_w: u32, comp_h: u32) -> (u32, u32) {
        match (self.width, self.height) {
            (Some(w), Some(h)) => (w.max(16), h.max(16)),
            (Some(w), None) => {
                let w = w.max(16);
                (w, ((comp_h as f64 * w as f64 / comp_w.max(1) as f64).round() as u32).max(2))
            }
            (None, Some(h)) => {
                let h = h.max(16);
                (((comp_w as f64 * h as f64 / comp_h.max(1) as f64).round() as u32).max(2), h)
            }
            (None, None) => (comp_w.max(2), comp_h.max(2)),
        }
    }

    /// Final even dimensions with the proxy scale applied.
    pub fn dims(&self, comp_w: u32, comp_h: u32, proxy_scale: f32) -> (u32, u32) {
        let (bw, bh) = self.base_dims(comp_w, comp_h);
        let s = proxy_scale.clamp(0.05, 4.0);
        ((((bw as f32 * s).round() as u32) & !1).max(2), (((bh as f32 * s).round() as u32) & !1).max(2))
    }

    /// Arguments selecting the video encoder/quality for ffmpeg.
    pub fn ffmpeg_codec_args(&self) -> Vec<String> {
        let mut v = vec!["-c:v".to_string()];
        match self.codec_label() {
            "h265" => {
                v.push("libx265".into());
                v.extend(["-preset".into(), "veryfast".into()]);
                if self.bitrate_kbps > 0 {
                    v.extend(["-b:v".into(), format!("{}k", self.bitrate_kbps)]);
                } else {
                    v.extend(["-crf".into(), self.crf.clamp(0, 51).to_string()]);
                }
                v.extend(["-tag:v".into(), "hvc1".into()]);
            }
            "vp9" => {
                v.push("libvpx-vp9".into());
                if self.bitrate_kbps > 0 {
                    v.extend(["-b:v".into(), format!("{}k", self.bitrate_kbps)]);
                } else {
                    v.extend(["-b:v".into(), "0".into(), "-crf".into(), self.crf.clamp(0, 63).to_string()]);
                }
            }
            "mpeg4" => {
                v.push("mpeg4".into());
                if self.bitrate_kbps > 0 {
                    v.extend(["-b:v".into(), format!("{}k", self.bitrate_kbps)]);
                }
                let q = self.crf.clamp(1, 31).to_string();
                v.extend(["-q:v".into(), q]);
            }
            _ => {
                v.push("libx264".into());
                v.extend(["-preset".into(), "veryfast".into()]);
                if self.bitrate_kbps > 0 {
                    v.extend(["-b:v".into(), format!("{}k", self.bitrate_kbps), "-maxrate".into(), format!("{}k", self.bitrate_kbps), "-bufsize".into(), format!("{}k", (self.bitrate_kbps * 2).max(64))]);
                } else {
                    v.extend(["-crf".into(), self.crf.clamp(0, 51).to_string()]);
                }
            }
        }
        v.extend(["-pix_fmt".into(), "yuv420p".into()]);
        v
    }
}

// ── tracks and clips ────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    #[default]
    Video,
    Audio,
}

impl TrackKind {
    pub fn label(self) -> &'static str {
        match self {
            TrackKind::Video => "vídeo",
            TrackKind::Audio => "áudio",
        }
    }
}

/// A clip source on the unified timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClipSource {
    Video { path: String },
    Audio { path: String },
    Image { path: String },
    Title { text: TextSpec },
    Solid { color: [f32; 3] },
    /// The project's own motion composition layers (`Comp::layers`).
    Motion,
    /// A 3D stage in `Comp::stages3d` (by id).
    Stage3D { stage: u64 },
    /// A 2D animation in `Comp::anim2d` (by id).
    Animation2D { anim: u64 },
}

impl Default for ClipSource {
    fn default() -> Self {
        ClipSource::Solid { color: [0.0, 0.0, 0.0] }
    }
}

impl ClipSource {
    pub fn label(&self) -> &'static str {
        match self {
            ClipSource::Video { .. } => "vídeo",
            ClipSource::Audio { .. } => "áudio",
            ClipSource::Image { .. } => "imagem",
            ClipSource::Title { .. } => "título",
            ClipSource::Solid { .. } => "sólido",
            ClipSource::Motion => "motion",
            ClipSource::Stage3D { .. } => "cena 3D",
            ClipSource::Animation2D { .. } => "animação 2D",
        }
    }

    pub fn is_audio(&self) -> bool {
        matches!(self, ClipSource::Audio { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    CrossDissolve,
    DipToBlack,
    WipeLeft,
    WipeRight,
}

impl TransitionKind {
    pub const ALL: [TransitionKind; 4] = [
        TransitionKind::CrossDissolve,
        TransitionKind::DipToBlack,
        TransitionKind::WipeLeft,
        TransitionKind::WipeRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TransitionKind::CrossDissolve => "dissolver",
            TransitionKind::DipToBlack => "para o preto",
            TransitionKind::WipeLeft => "cortina p/ esquerda",
            TransitionKind::WipeRight => "cortina p/ direita",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: f64,
}

impl Transition {
    pub fn new(kind: TransitionKind, duration: f64) -> Transition {
        Transition { kind, duration: duration.max(0.01) }
    }
}

/// One clip on a track. `start`/`duration` are timeline seconds; `offset` is
/// source seconds at the clip's head; `speed` maps timeline seconds to source
/// seconds (`source = offset + (t - start) * speed`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: u64,
    pub name: String,
    pub start: f64,
    pub duration: f64,
    #[serde(default)]
    pub offset: f64,
    #[serde(default = "one")]
    pub speed: f32,
    #[serde(default)]
    pub source: ClipSource,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default = "one")]
    pub volume: f32,
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default)]
    pub transition_in: Option<Transition>,
    #[serde(default)]
    pub transition_out: Option<Transition>,
    #[serde(default)]
    pub grade: ColorGrade,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

impl Default for Clip {
    fn default() -> Self {
        Clip {
            id: 0,
            name: String::new(),
            start: 0.0,
            duration: 1.0,
            offset: 0.0,
            speed: 1.0,
            source: ClipSource::default(),
            opacity: 1.0,
            volume: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            transition_in: None,
            transition_out: None,
            grade: ColorGrade::default(),
            enabled: true,
        }
    }
}

impl Clip {
    pub fn new(name: &str, source: ClipSource, start: f64, duration: f64) -> Clip {
        Clip {
            name: name.into(),
            source,
            start: start.max(0.0),
            duration: duration.max(0.01),
            ..Default::default()
        }
    }

    pub fn end(&self) -> f64 {
        self.start + self.duration
    }

    pub fn active(&self, t: f64) -> bool {
        self.enabled && t >= self.start - 1e-9 && t < self.end() - 1e-9
    }

    /// Gain envelope from fade-in/fade-out at local timeline seconds.
    pub fn fade_gain(&self, local: f64) -> f32 {
        let mut g = 1.0f32;
        if self.fade_in > 1e-9 && local < self.fade_in {
            g *= (local / self.fade_in).clamp(0.0, 1.0) as f32;
        }
        let rem = self.duration - local;
        if self.fade_out > 1e-9 && rem < self.fade_out {
            g *= (rem / self.fade_out).clamp(0.0, 1.0) as f32;
        }
        g.clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NleTrack {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub kind: TrackKind,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default = "one")]
    pub volume: f32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub clips: Vec<Clip>,
}

impl NleTrack {
    pub fn new(id: u64, name: &str, kind: TrackKind) -> NleTrack {
        NleTrack {
            id,
            name: name.into(),
            kind,
            enabled: true,
            opacity: 1.0,
            volume: 1.0,
            muted: false,
            clips: Vec::new(),
        }
    }
}

/// The timeline: tracks (bottom-to-top for video), master grade and ids.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NleTimeline {
    #[serde(default = "default_nle_format")]
    pub format: String,
    #[serde(default)]
    pub tracks: Vec<NleTrack>,
    #[serde(default)]
    pub master_grade: ColorGrade,
    #[serde(default)]
    pub next_track_id: u64,
    #[serde(default)]
    pub next_clip_id: u64,
}

fn default_nle_format() -> String {
    NLE_FORMAT.into()
}

impl Default for NleTimeline {
    fn default() -> Self {
        NleTimeline {
            format: NLE_FORMAT.into(),
            tracks: Vec::new(),
            master_grade: ColorGrade::default(),
            next_track_id: 1,
            next_clip_id: 1,
        }
    }
}

impl NleTimeline {
    pub fn new() -> NleTimeline {
        NleTimeline::default()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.iter().all(|t| t.clips.is_empty())
    }

    /// Longest clip end in seconds.
    pub fn duration(&self) -> f64 {
        self.tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .map(|c| c.end())
            .fold(0.0, f64::max)
    }

    pub fn add_track(&mut self, kind: TrackKind, name: &str) -> u64 {
        let id = self.next_track_id.max(1);
        self.next_track_id = id + 1;
        let name = if name.trim().is_empty() {
            format!("{} {}", kind.label(), self.tracks.len() + 1)
        } else {
            name.to_string()
        };
        self.tracks.push(NleTrack::new(id, &name, kind));
        id
    }

    pub fn track(&self, id: u64) -> Option<&NleTrack> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn track_mut(&mut self, id: u64) -> Option<&mut NleTrack> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    pub fn track_index(&self, id: u64) -> Option<usize> {
        self.tracks.iter().position(|t| t.id == id)
    }

    pub fn remove_track(&mut self, id: u64) -> bool {
        let before = self.tracks.len();
        self.tracks.retain(|t| t.id != id);
        before != self.tracks.len()
    }

    fn mint_clip_id(&mut self) -> u64 {
        let max = self.tracks.iter().flat_map(|t| t.clips.iter()).map(|c| c.id).max().unwrap_or(0);
        let id = self.next_clip_id.max(max + 1).max(1);
        self.next_clip_id = id + 1;
        id
    }

    /// Adds a clip to a track (mints its id). Returns the clip id.
    pub fn add_clip(&mut self, track_id: u64, mut clip: Clip) -> Option<u64> {
        let id = self.mint_clip_id();
        clip.id = id;
        clip.start = clip.start.max(0.0);
        clip.duration = clip.duration.max(0.01);
        clip.speed = clip.speed.clamp(0.05, 16.0);
        let track = self.tracks.iter_mut().find(|t| t.id == track_id)?;
        track.clips.push(clip);
        track.clips.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
        Some(id)
    }

    pub fn add_clip_source(&mut self, track_id: u64, name: &str, source: ClipSource, start: f64, duration: f64) -> Option<u64> {
        self.add_clip(track_id, Clip::new(name, source, start, duration))
    }

    pub fn find_clip(&self, clip_id: u64) -> Option<(usize, usize)> {
        for (ti, t) in self.tracks.iter().enumerate() {
            if let Some(ci) = t.clips.iter().position(|c| c.id == clip_id) {
                return Some((ti, ci));
            }
        }
        None
    }

    pub fn clip(&self, clip_id: u64) -> Option<&Clip> {
        let (ti, ci) = self.find_clip(clip_id)?;
        self.tracks.get(ti)?.clips.get(ci)
    }

    pub fn clip_mut(&mut self, clip_id: u64) -> Option<&mut Clip> {
        let (ti, ci) = self.find_clip(clip_id)?;
        self.tracks.get_mut(ti)?.clips.get_mut(ci)
    }

    pub fn remove_clip(&mut self, clip_id: u64) -> Option<Clip> {
        let (ti, ci) = self.find_clip(clip_id)?;
        let track = self.tracks.get_mut(ti)?;
        Some(track.clips.remove(ci))
    }

    /// Splits a clip at timeline time `at` (cut/slice). Returns the new
    /// right-hand clip id, or None when `at` is not inside the clip.
    pub fn split_clip(&mut self, clip_id: u64, at: f64) -> Option<u64> {
        let (ti, ci) = self.find_clip(clip_id)?;
        let old = self.tracks.get(ti)?.clips.get(ci)?.clone();
        let eps = 1e-4;
        if at <= old.start + eps || at >= old.end() - eps {
            return None;
        }
        let mut left = old.clone();
        let mut right = old.clone();
        left.duration = at - left.start;
        left.fade_out = left.fade_out.min(left.duration);
        left.transition_out = None;
        right.id = self.mint_clip_id();
        right.start = at;
        right.offset = old.offset + (at - old.start) * old.speed as f64;
        right.duration = old.end() - at;
        right.fade_in = right.fade_in.min(right.duration);
        right.transition_in = None;
        let track = self.tracks.get_mut(ti)?;
        track.clips[ci] = left;
        let insert_at = (ci + 1).min(track.clips.len());
        track.clips.insert(insert_at, right);
        let new_id = track.clips[insert_at].id;
        Some(new_id)
    }

    /// Splits every clip crossing `at` on a track (the "fatiar" gesture).
    pub fn slice_track(&mut self, track_id: u64, at: f64) -> usize {
        let ids: Vec<u64> = self
            .track(track_id)
            .map(|t| t.clips.iter().filter(|c| c.start < at && at < c.end()).map(|c| c.id).collect())
            .unwrap_or_default();
        let mut n = 0;
        for id in ids {
            if self.split_clip(id, at).is_some() {
                n += 1;
            }
        }
        n
    }

    /// Trims a clip to `[new_start, new_end]` on the timeline. Trimming the
    /// head adjusts the source offset (bounded by offset >= 0); the tail
    /// simply shortens. Returns true when the range was valid and changed.
    pub fn trim_clip(&mut self, clip_id: u64, new_start: f64, new_end: f64) -> bool {
        let Some(clip) = self.clip_mut(clip_id) else { return false };
        let old_start = clip.start;
        let speed = clip.speed.max(0.05) as f64;
        let mut ns = new_start.max(0.0);
        let ne = new_end.max(ns + 0.02);
        if ns < old_start {
            // extend head: needs source before the current offset
            let max_extend = clip.offset / speed;
            ns = ns.max(old_start - max_extend);
            clip.offset = (clip.offset - (old_start - ns) * speed).max(0.0);
        } else if ns > old_start {
            clip.offset += (ns - old_start) * speed;
        }
        clip.start = ns;
        clip.duration = (ne - ns).max(0.02);
        clip.fade_in = clip.fade_in.min(clip.duration);
        clip.fade_out = clip.fade_out.min(clip.duration);
        for tr in [clip.transition_in.as_mut(), clip.transition_out.as_mut()].into_iter().flatten() {
            tr.duration = tr.duration.min(clip.duration);
        }
        true
    }

    /// Moves a clip to a new timeline start (keeps source offset/duration).
    pub fn move_clip(&mut self, clip_id: u64, new_start: f64) -> bool {
        let Some(clip) = self.clip_mut(clip_id) else { return false };
        clip.start = new_start.max(0.0);
        true
    }

    /// Removes a clip and closes the gap on its track (ripple delete).
    pub fn ripple_delete(&mut self, clip_id: u64) -> bool {
        let Some((ti, ci)) = self.find_clip(clip_id) else { return false };
        let track = &mut self.tracks[ti];
        let removed = track.clips.remove(ci);
        let gap = removed.duration;
        let cut_at = removed.start;
        for c in track.clips.iter_mut() {
            if c.start >= removed.start + removed.duration - 1e-6 {
                c.start = (c.start - gap).max(cut_at).max(0.0);
            }
        }
        true
    }

    /// Trims the tail of a clip and ripples the following clips on the track
    /// by the same delta.
    pub fn ripple_trim_end(&mut self, clip_id: u64, new_end: f64) -> bool {
        let Some((ti, ci)) = self.find_clip(clip_id) else { return false };
        let track = &mut self.tracks[ti];
        let old = track.clips[ci].clone();
        let ne = new_end.max(old.start + 0.02);
        let delta = ne - old.end();
        track.clips[ci].duration = ne - old.start;
        track.clips[ci].fade_out = track.clips[ci].fade_out.min(track.clips[ci].duration);
        for c in track.clips.iter_mut().skip(ci + 1) {
            if c.start >= old.end() - 1e-6 {
                c.start = (c.start + delta).max(ne).max(0.0);
            }
        }
        true
    }

    /// Changes playback speed keeping the same source span (so duration
    /// scales inversely with speed).
    pub fn set_speed(&mut self, clip_id: u64, speed: f32) -> bool {
        let Some(clip) = self.clip_mut(clip_id) else { return false };
        let new_speed = speed.clamp(0.05, 16.0);
        let old_speed = clip.speed.max(0.05);
        if (new_speed - old_speed).abs() < 1e-6 {
            return false;
        }
        let source_span = clip.duration * old_speed as f64;
        clip.speed = new_speed;
        clip.duration = (source_span / new_speed as f64).max(0.02);
        clip.fade_in = clip.fade_in.min(clip.duration);
        clip.fade_out = clip.fade_out.min(clip.duration);
        true
    }

    pub fn set_transition_in(&mut self, clip_id: u64, tr: Option<Transition>) -> bool {
        let Some(clip) = self.clip_mut(clip_id) else { return false };
        clip.transition_in = tr.map(|mut t| {
            t.duration = t.duration.clamp(0.01, clip.duration);
            t
        });
        true
    }

    pub fn set_transition_out(&mut self, clip_id: u64, tr: Option<Transition>) -> bool {
        let Some(clip) = self.clip_mut(clip_id) else { return false };
        clip.transition_out = tr.map(|mut t| {
            t.duration = t.duration.clamp(0.01, clip.duration);
            t
        });
        true
    }

    /// Adds a title clip on a track.
    pub fn add_title(&mut self, track_id: u64, text: TextSpec, start: f64, duration: f64) -> Option<u64> {
        let name = if text.text.trim().is_empty() { "título".into() } else { text.text.lines().next().unwrap_or("título").to_string() };
        self.add_clip(track_id, Clip::new(&name, ClipSource::Title { text }, start, duration))
    }
}

// ── rendering ───────────────────────────────────────────────────────────────

/// Caches owned by the NLE renderer (kept inside `RenderCache`).
#[derive(Default)]
pub struct NleCache {
    pub(crate) anim2d: HashMap<u64, Renderer2D>,
    pub(crate) stage3d: HashMap<u64, StageRenderer>,
    pub(crate) images: HashMap<String, Option<image::RgbaImage>>,
    pub(crate) luts: HashMap<String, Option<Lut3D>>,
    /// Rendered timeline frames (straight RGBA), bounded to 64 MiB. Lets
    /// scrubbing/playback and the queue reuse already composited frames.
    pub(crate) frames: HashMap<(i64, u32, u32), Vec<u8>>,
    pub(crate) frames_bytes: usize,
}

impl NleCache {
    pub fn clear(&mut self) {
        self.anim2d.clear();
        self.stage3d.clear();
        self.images.clear();
        self.luts.clear();
        self.frames.clear();
        self.frames_bytes = 0;
    }

    pub fn cached_frames(&self) -> usize {
        self.frames.len()
    }
}

const FRAME_CACHE_CAP: usize = 64 * 1024 * 1024;

fn resolve(root: &Path, rel: &str) -> PathBuf {
    let p = Path::new(rel);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    }
}

fn premult_to_straight(premul: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(premul.len());
    for px in premul.chunks_exact(4) {
        let a = px[3] as u16;
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            out.extend_from_slice(&[
                ((px[0] as u16 * 255) / a).min(255) as u8,
                ((px[1] as u16 * 255) / a).min(255) as u8,
                ((px[2] as u16 * 255) / a).min(255) as u8,
                px[3],
            ]);
        }
    }
    out
}

fn fit_rgba(img: &image::RgbaImage, w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w.max(1), h.max(1));
    if img.width() == w && img.height() == h {
        return img.as_raw().clone();
    }
    let scale = (w as f32 / img.width() as f32).min(h as f32 / img.height() as f32);
    let nw = ((img.width() as f32 * scale).round() as u32).max(1);
    let nh = ((img.height() as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(img, nw, nh, image::imageops::FilterType::Lanczos3);
    let mut out = vec![0u8; (w * h * 4) as usize];
    let ox = ((w - nw) / 2) as usize;
    let oy = ((h - nh) / 2) as usize;
    for y in 0..nh as usize {
        let sy = y.min(resized.height() as usize - 1);
        for x in 0..nw as usize {
            let s = (sy * resized.width() as usize + x.min(resized.width() as usize - 1)) * 4;
            let d = ((oy + y) * w as usize + (ox + x)) * 4;
            out[d..d + 4].copy_from_slice(&resized.as_raw()[s..s + 4]);
        }
    }
    out
}

fn resize_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    if sw == dw && sh == dh && src.len() == (dw * dh * 4) as usize {
        return src.to_vec();
    }
    if let Some(img) = image::RgbaImage::from_raw(sw.max(1), sh.max(1), src.to_vec()) {
        if sw == dw && sh == dh {
            return img.into_raw();
        }
        return image::imageops::resize(&img, dw.max(1), dh.max(1), image::imageops::FilterType::Triangle).into_raw();
    }
    vec![0u8; (dw * dh * 4) as usize]
}

fn render_raw_clip(
    comp: &Comp,
    clip: &Clip,
    timeline_time: f64,
    w: u32,
    h: u32,
    root: &Path,
    cache: &mut RenderCache,
) -> Option<Vec<u8>> {
    let local = (timeline_time - clip.start).clamp(0.0, clip.duration.max(0.0));
    let source_time = (clip.offset + local * clip.speed.max(0.05) as f64).max(0.0);
    match &clip.source {
        ClipSource::Video { path } => media::video_frame(&resolve(root, path), source_time, (w, h)),
        ClipSource::Image { path } => {
            let key = path.clone();
            if !cache.nle.images.contains_key(&key) {
                let abs = resolve(root, path);
                let img = image::open(&abs).ok().map(|i| i.to_rgba8());
                cache.nle.images.insert(key.clone(), img);
            }
            cache.nle.images.get(&key).and_then(|o| o.as_ref()).map(|img| fit_rgba(img, w, h))
        }
        ClipSource::Solid { color } => {
            let rgba = [
                (color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                255,
            ];
            let mut out = vec![0u8; (w * h * 4) as usize];
            for p in out.chunks_exact_mut(4) {
                p.copy_from_slice(&rgba);
            }
            Some(out)
        }
        ClipSource::Title { text } => {
            let size_scale = (h as f32 / comp.height.max(1) as f32).max(0.05);
            crate::compositor::render_title_rgba(text, w, h, size_scale)
        }
        ClipSource::Motion => {
            let scale = w as f32 / comp.width.max(1) as f32;
            let pix = comp.render_motion_layers(root, source_time, scale, cache)?;
            let straight = premult_to_straight(pix.data());
            Some(resize_rgba(&straight, pix.width(), pix.height(), w, h))
        }
        ClipSource::Stage3D { stage } => {
            let def = comp.stages3d.iter().find(|s| s.id == *stage)?;
            if !cache.nle.stage3d.contains_key(stage) {
                let r = StageRenderer::open(root, def).ok()?;
                cache.nle.stage3d.insert(*stage, r);
            }
            let r = cache.nle.stage3d.get_mut(stage)?;
            r.render_frame(source_time, w, h).ok()
        }
        ClipSource::Animation2D { anim } => {
            let def = comp.anim2d.iter().find(|a| a.id == *anim)?;
            if !cache.nle.anim2d.contains_key(anim) {
                let r = Renderer2D::open(root, def).ok()?;
                cache.nle.anim2d.insert(*anim, r);
            }
            let r = cache.nle.anim2d.get_mut(anim)?;
            r.render_at(source_time, w, h, false, false)
        }
        ClipSource::Audio { .. } => Some(vec![0u8; (w * h * 4) as usize]),
    }
}

fn apply_grade_cached(grade: &ColorGrade, rgba: &mut [u8], root: &Path, cache: &mut RenderCache) {
    if grade.is_identity() {
        return;
    }
    let lut = if let Some(rel) = &grade.lut {
        let key = rel.clone();
        if !cache.nle.luts.contains_key(&key) {
            let parsed = load_grade_lut(root, grade).ok().flatten();
            cache.nle.luts.insert(key.clone(), parsed);
        }
        cache.nle.luts.get(&key).and_then(|o| o.as_ref())
    } else {
        None
    };
    grade.apply(rgba, lut);
}

fn finish_clip_frame(clip: &Clip, timeline_time: f64, mut rgba: Vec<u8>, root: &Path, cache: &mut RenderCache) -> Vec<u8> {
    let local = (timeline_time - clip.start).clamp(0.0, clip.duration.max(0.0));
    let alpha = (clip.opacity.clamp(0.0, 1.0) * clip.fade_gain(local)).clamp(0.0, 1.0);
    if alpha < 0.999 {
        for p in rgba.chunks_exact_mut(4) {
            p[3] = (p[3] as f32 * alpha).round() as u8;
        }
    }
    apply_grade_cached(&clip.grade, &mut rgba, root, cache);
    rgba
}

fn render_clip_frame(
    comp: &Comp,
    clip: &Clip,
    timeline_time: f64,
    w: u32,
    h: u32,
    root: &Path,
    cache: &mut RenderCache,
) -> Option<Vec<u8>> {
    let raw = render_raw_clip(comp, clip, timeline_time, w, h, root, cache)?;
    Some(finish_clip_frame(clip, timeline_time, raw, root, cache))
}

fn mix_rgba(a: &[u8], b: &[u8], p: f32) -> Vec<u8> {
    let p = p.clamp(0.0, 1.0);
    let q = 1.0 - p;
    let mut out = vec![0u8; b.len().min(a.len())];
    for i in (0..out.len()).step_by(4) {
        for c in 0..4 {
            out[i + c] = (a[i + c] as f32 * q + b[i + c] as f32 * p).round() as u8;
        }
    }
    out
}

fn transition_mix(prev: Option<&[u8]>, next: &[u8], kind: TransitionKind, p: f32, w: u32, h: u32) -> Vec<u8> {
    let n = next.len();
    let transparent = vec![0u8; n];
    let a = prev.unwrap_or(&transparent);
    let p = p.clamp(0.0, 1.0);
    match kind {
        TransitionKind::CrossDissolve => mix_rgba(a, next, p),
        TransitionKind::DipToBlack => {
            let mut out = vec![0u8; n];
            if p < 0.5 {
                let f = 1.0 - p * 2.0;
                for i in (0..n).step_by(4) {
                    for c in 0..3 {
                        out[i + c] = (a[i + c] as f32 * f).round() as u8;
                    }
                    out[i + 3] = a[i + 3];
                }
            } else {
                let f = (p - 0.5) * 2.0;
                for i in (0..n).step_by(4) {
                    for c in 0..3 {
                        out[i + c] = (next[i + c] as f32 * f).round() as u8;
                    }
                    out[i + 3] = (next[i + 3] as f32 * f).round() as u8;
                }
            }
            out
        }
        TransitionKind::WipeLeft | TransitionKind::WipeRight => {
            let split = (w as f32 * p).round() as u32;
            let mut out = vec![0u8; n];
            for y in 0..h {
                for x in 0..w {
                    let reveal = if kind == TransitionKind::WipeLeft { x < split } else { x >= w.saturating_sub(split) };
                    let i = ((y * w + x) * 4) as usize;
                    let src = if reveal { next } else { a };
                    out[i..i + 4].copy_from_slice(&src[i..i + 4]);
                }
            }
            out
        }
    }
}

fn composite_over(dst: &mut [u8], src: &[u8], opacity: f32) {
    let o = opacity.clamp(0.0, 1.0);
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let sa = (s[3] as f32 / 255.0) * o;
        if sa <= 0.0 {
            continue;
        }
        let da = d[3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            continue;
        }
        for c in 0..3 {
            let sc = s[c] as f32 / 255.0;
            let dc = d[c] as f32 / 255.0;
            let v = (sc * sa + dc * da * (1.0 - sa)) / out_a;
            d[c] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        d[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

fn render_track_frame(
    comp: &Comp,
    track: &NleTrack,
    timeline_time: f64,
    w: u32,
    h: u32,
    root: &Path,
    cache: &mut RenderCache,
) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for (i, clip) in track.clips.iter().enumerate() {
        if !clip.active(timeline_time) {
            continue;
        }
        let Some(mut frame) = render_clip_frame(comp, clip, timeline_time, w, h, root, cache) else { continue };
        // incoming transition blends over the previous clip (held at its end)
        if let Some(tr) = &clip.transition_in {
            let elapsed = timeline_time - clip.start;
            if tr.duration > 1e-6 && elapsed < tr.duration {
                let p = (elapsed / tr.duration).clamp(0.0, 1.0) as f32;
                let prev = track.clips[..i]
                    .iter()
                    .rev()
                    .find(|c| c.enabled && c.end() <= clip.start + 1e-3)
                    .and_then(|pc| render_clip_frame(comp, pc, clip.start + elapsed, w, h, root, cache));
                frame = transition_mix(prev.as_deref(), &frame, tr.kind, p, w, h);
            }
        }
        // outgoing transition blends into the next clip's first frame
        if let Some(tr) = &clip.transition_out {
            let remaining = clip.end() - timeline_time;
            if tr.duration > 1e-6 && remaining < tr.duration {
                let p = (1.0 - remaining / tr.duration).clamp(0.0, 1.0) as f32;
                let next = track.clips[i + 1..]
                    .iter()
                    .find(|c| c.enabled && c.start >= clip.end() - 1e-3)
                    .and_then(|nc| render_clip_frame(comp, nc, nc.start, w, h, root, cache));
                if let Some(next) = next {
                    frame = transition_mix(Some(&frame), &next, tr.kind, p, w, h);
                }
            }
        }
        composite_over(&mut buf, &frame, 1.0);
    }
    buf
}

/// Renders the unified timeline as straight RGBA at `w`×`h` and `time`.
pub fn render_timeline_rgba(
    comp: &Comp,
    edit: &NleTimeline,
    root: &Path,
    time: f64,
    w: u32,
    h: u32,
    cache: &mut RenderCache,
) -> Vec<u8> {
    let (w, h) = (w.max(1), h.max(1));
    let key = ((time.max(0.0) * 10_000.0).round() as i64, w, h);
    if let Some(frame) = cache.nle.frames.get(&key) {
        return frame.clone();
    }
    let bg = comp.background;
    let bg8 = [
        (bg[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (bg[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (bg[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        (bg[3].clamp(0.0, 1.0) * 255.0).round() as u8,
    ];
    let mut out = vec![0u8; (w * h * 4) as usize];
    for p in out.chunks_exact_mut(4) {
        p.copy_from_slice(&bg8);
    }
    for track in &edit.tracks {
        if track.kind != TrackKind::Video || !track.enabled {
            continue;
        }
        let frame = render_track_frame(comp, track, time, w, h, root, cache);
        composite_over(&mut out, &frame, track.opacity);
    }
    apply_grade_cached(&edit.master_grade, &mut out, root, cache);
    if !out.is_empty() && cache.nle.frames_bytes + out.len() <= FRAME_CACHE_CAP {
        cache.nle.frames_bytes += out.len();
        cache.nle.frames.insert(key, out.clone());
    }
    out
}

/// Renders one timeline frame as a `Pixmap` (premultiplied), the shape
/// `Comp::render` returns to the viewer and the exporter.
pub fn render_timeline_pixmap(
    comp: &Comp,
    edit: &NleTimeline,
    root: &Path,
    time: f64,
    scale: f32,
    cache: &mut RenderCache,
) -> Option<tiny_skia::Pixmap> {
    let scale = scale.clamp(0.05, 4.0);
    let w = ((comp.width as f32 * scale).round() as u32).max(1);
    let h = ((comp.height as f32 * scale).round() as u32).max(1);
    // Use the output aspect for clip sizes: same as comp when scale is uniform.
    let rgba = render_timeline_rgba(comp, edit, root, time, w, h, cache);
    let mut premul = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        let a = px[3] as u16;
        premul.push(((px[0] as u16 * a) / 255) as u8);
        premul.push(((px[1] as u16 * a) / 255) as u8);
        premul.push(((px[2] as u16 * a) / 255) as u8);
        premul.push(px[3]);
    }
    tiny_skia::Pixmap::from_vec(premul, tiny_skia::IntSize::from_wh(w, h)?)
}

// ── audio ───────────────────────────────────────────────────────────────────

/// Mixes every audio clip on audio tracks (plus video clips placed on audio
/// tracks and the legacy `Comp::audio` field) into interleaved stereo f32 at
/// `rate`. Returns `(samples, has_audio)`.
pub fn mix_audio(comp: &Comp, edit: &NleTimeline, root: &Path, rate: u32) -> Result<(Vec<f32>, bool), String> {
    let rate = rate.max(8000);
    let duration = comp.duration.max(edit.duration()).max(0.01);
    let frames = (duration * rate as f64).ceil().max(1.0) as usize;
    let mut out = vec![0.0f32; frames * 2];
    let mut decoded: HashMap<String, Vec<f32>> = HashMap::new();
    let mut any = false;

    let add_clip = |source: &str, start: f64, dur: f64, offset: f64, speed: f32, gain: f32, fade_in: f64, fade_out: f64, decoded: &mut HashMap<String, Vec<f32>>, out: &mut Vec<f32>| {
        let abs = resolve(root, source);
        if !abs.is_file() {
            return;
        }
        let key = abs.to_string_lossy().into_owned();
        if !decoded.contains_key(&key) {
            let Ok(d) = crate::daw::render::decode(&abs) else { return };
            decoded.insert(key.clone(), d.stereo_at(rate));
        }
        let Some(src) = decoded.get(&key) else { return };
        let sframes = src.len() / 2;
        if sframes == 0 {
            return;
        }
        let a = (start.max(0.0) * rate as f64).floor() as usize;
        let b = (((start + dur).min(duration)) * rate as f64).ceil() as usize;
        let speed = speed.max(0.05) as f64;
        for i in a.min(frames)..b.min(frames) {
            let t = i as f64 / rate as f64;
            let lt = t - start;
            let mut g = gain;
            if fade_in > 1e-9 && lt < fade_in {
                g *= (lt / fade_in).clamp(0.0, 1.0) as f32;
            }
            let rem = dur - lt;
            if fade_out > 1e-9 && rem < fade_out {
                g *= (rem / fade_out).clamp(0.0, 1.0) as f32;
            }
            let st = (offset + lt * speed).max(0.0) * rate as f64;
            let i0 = st.floor() as isize;
            let frac = (st - i0 as f64) as f32;
            let sample = |idx: isize, ch: usize| -> f32 {
                if idx < 0 || idx >= sframes as isize {
                    0.0
                } else {
                    src[idx as usize * 2 + ch]
                }
            };
            for ch in 0..2 {
                let s0 = sample(i0, ch);
                let s1 = sample(i0 + 1, ch);
                let v = s0 + (s1 - s0) * frac;
                out[i * 2 + ch] += v * g;
            }
        }
    };

    for track in &edit.tracks {
        if !track.enabled || track.muted {
            continue;
        }
        // Audio tracks take Audio and Video clips; Video tracks also carry
        // the sound embedded in a video clip (like a NLE's linked audio).
        for clip in &track.clips {
            if !clip.enabled || clip.duration <= 0.0 {
                continue;
            }
            let source = match &clip.source {
                ClipSource::Audio { path } => path.clone(),
                ClipSource::Video { path } if track.kind == TrackKind::Video || track.kind == TrackKind::Audio => path.clone(),
                _ => continue,
            };
            if !resolve(root, &source).is_file() {
                continue;
            }
            add_clip(&source, clip.start, clip.duration, clip.offset, clip.speed, clip.volume * track.volume, clip.fade_in, clip.fade_out, &mut decoded, &mut out);
            any = true;
        }
    }
    if !comp.audio.is_empty() && resolve(root, &comp.audio).is_file() {
        add_clip(&comp.audio, 0.0, comp.duration, 0.0, 1.0, 1.0, 0.0, 0.0, &mut decoded, &mut out);
        any = true;
    }
    if !any {
        return Ok((Vec::new(), false));
    }
    Ok((out, true))
}

// ── export / resume cache ───────────────────────────────────────────────────

/// Reads a cached straight-RGBA frame or renders and stores it atomically.
/// The cache file name is `frame_XXXXXXXX.rgba`; a file with the expected
/// byte size is trusted and reused (this is what makes a resumed render skip
/// frames already drawn).
pub fn cached_frame(
    cache_dir: &Path,
    index: u64,
    w: u32,
    h: u32,
    render: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    let need = (w as usize) * (h as usize) * 4;
    let path = cache_dir.join(format!("frame_{:08}.rgba", index));
    if let Ok(bytes) = std::fs::read(&path) {
        if bytes.len() == need {
            return Ok(bytes);
        }
    }
    let bytes = render()?;
    if bytes.len() != need {
        return Err(format!("quadro {index} com {} bytes, esperado {need}", bytes.len()));
    }
    std::fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    let tmp = cache_dir.join(format!(".frame_{:08}.rgba.tmp", index));
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn ffmpeg_path() -> Result<PathBuf, String> {
    crate::board::export::ffmpeg_path().ok_or_else(|| {
        let hint = if cfg!(windows) { "winget install Gyan.FFmpeg" } else if cfg!(target_os = "macos") { "brew install ffmpeg" } else { "sudo apt install ffmpeg" };
        format!("Para exportar o filme, instale o ffmpeg ({hint}).")
    })
}

/// Encodes the unified timeline directly (straight frames from the renderer,
/// mixed audio via the DAW decoder, codec/bitrate/resolution from settings).
pub fn export_unified_mp4(
    comp: &Comp,
    edit: &NleTimeline,
    root: &Path,
    out: &Path,
    scale: f32,
    settings: Option<&ExportSettings>,
    cache_dir: Option<&Path>,
    progress: &mut dyn FnMut(f32),
) -> Result<PathBuf, String> {
    let ff = ffmpeg_path()?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let settings = settings.cloned().unwrap_or_else(|| comp.export.clone());
    let (w, h) = settings.dims(comp.width, comp.height, scale);
    let fps = comp.fps.clamp(1.0, 120.0);
    let duration = comp.duration.max(edit.duration()).max(1.0 / fps);
    let total = (duration * fps).ceil().max(1.0) as u64;

    // audio track (mixed by our DAW engine into a temporary WAV)
    let (samples, has_audio) = mix_audio(comp, edit, root, AUDIO_RATE)?;
    let mut audio_tmp: Option<tempfile::NamedTempFile> = None;
    if has_audio {
        let tmp = tempfile::Builder::new().prefix("techne-mix-").suffix(".wav").tempfile().map_err(|e| e.to_string())?;
        crate::daw::render::write_wav(tmp.path(), &samples, AUDIO_RATE, crate::daw::render::Depth::Pcm16)?;
        audio_tmp = Some(tmp);
    }

    let mut cmd = crate::util::command(&ff);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &format!("{fps:.3}"), "-i", "-"]);
    if let Some(tmp) = &audio_tmp {
        cmd.arg("-i").arg(tmp.path());
        cmd.args(["-map", "0:v", "-map", "1:a", "-c:a", "aac", "-b:a", &format!("{}k", settings.audio_bitrate_kbps.max(32)), "-shortest"]);
    }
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
    let mut cache = RenderCache::default();
    if let Some(dir) = cache_dir {
        let _ = std::fs::create_dir_all(dir);
    }
    let frame_start = std::time::Instant::now();
    let _ = frame_start;
    for i in 0..total {
        let t = i as f64 / fps;
        let bytes = if let Some(dir) = cache_dir {
            cached_frame(dir, i, w, h, || Ok(render_timeline_rgba(comp, edit, root, t, w, h, &mut cache)))?
        } else {
            render_timeline_rgba(comp, edit, root, t, w, h, &mut cache)
        };
        stdin.write_all(&bytes).map_err(|e| format!("ffmpeg fechou: {e}"))?;
        progress((i + 1) as f32 / total as f32);
    }
    drop(stdin);
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("o ffmpeg falhou").trim().to_string());
    }
    if let Some(dir) = cache_dir {
        // Successful render: the frame cache is no longer needed.
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(out.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim2d::Animation2D;
    use crate::anim3d::{LightAnim, Stage3D};
    use crate::model::{io as mio, Main, Primitive};
    use crate::model::scene::Transform;
    use crate::model::anim::Interp;
    use crate::compositor::LayerKind;
    use motor::math::v3;

    fn solid_clip(color: [f32; 3], start: f64, dur: f64) -> Clip {
        Clip::new("sólido", ClipSource::Solid { color }, start, dur)
    }

    #[test]
    fn edicao_cortar_fatiar_aparar_mover_ripple_e_velocidade() {
        let mut tl = NleTimeline::new();
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let a = tl.add_clip(v1, solid_clip([1.0, 0.0, 0.0], 0.0, 4.0)).unwrap();
        let b = tl.add_clip(v1, solid_clip([0.0, 1.0, 0.0], 4.0, 2.0)).unwrap();
        // cortar em 2 s
        let a2 = tl.split_clip(a, 2.0).unwrap();
        assert_eq!(tl.track(v1).unwrap().clips.len(), 3);
        assert!((tl.clip(a).unwrap().duration - 2.0).abs() < 1e-9);
        let right = tl.clip(a2).unwrap();
        assert!((right.start - 2.0).abs() < 1e-9);
        assert!((right.offset - 2.0).abs() < 1e-9);
        assert!((right.duration - 2.0).abs() < 1e-9);
        // fatiar a track em 5 s quebra o clipe verde
        let n = tl.slice_track(v1, 5.0);
        assert!(n >= 1);
        // aparar a cabeça do primeiro clipe: offset acompanha
        let left_id = {
            let mut id = 0;
            for c in &tl.track(v1).unwrap().clips {
                if (c.start - 0.0).abs() < 1e-9 { id = c.id; }
            }
            id
        };
        assert!(tl.trim_clip(left_id, 0.5, 1.5));
        let c = tl.clip(left_id).unwrap();
        assert!((c.start - 0.5).abs() < 1e-9);
        assert!((c.duration - 1.0).abs() < 1e-9);
        assert!((c.offset - 0.5).abs() < 1e-9);
        // mover
        assert!(tl.move_clip(left_id, 1.0));
        assert!((tl.clip(left_id).unwrap().start - 1.0).abs() < 1e-9);
        // ripple delete do segundo clipe (em 2..4) fecha 2 s
        let before_b = tl.clip(b).unwrap().start;
        assert!(tl.ripple_delete(a2));
        assert!((tl.clip(b).unwrap().start - (before_b - 2.0)).abs() < 1e-9);
        // velocidade dobra o tempo do clipe
        let dur_b = tl.clip(b).unwrap().duration;
        assert!(tl.set_speed(b, 2.0));
        assert!((tl.clip(b).unwrap().duration - dur_b / 2.0).abs() < 1e-9);
        assert!(tl.clip(b).unwrap().speed == 2.0);
        // ripple trim end
        let end_b = tl.clip(b).unwrap().end();
        let c_after = tl.add_clip(v1, solid_clip([0.0, 0.0, 1.0], end_b + 1.0, 1.0)).unwrap();
        assert!(tl.ripple_trim_end(b, end_b - 0.25));
        assert!((tl.clip(c_after).unwrap().start - (end_b + 0.75)).abs() < 1e-9);
        // transição e título
        let title_track = tl.add_track(TrackKind::Video, "títulos");
        let t = tl.add_title(title_track, TextSpec { text: "oi".into(), ..Default::default() }, 0.0, 1.0).unwrap();
        assert!(tl.set_transition_in(t, Some(Transition::new(TransitionKind::CrossDissolve, 0.2))));
        assert!(tl.clip(t).unwrap().transition_in.is_some());
        // round-trip do JSON
        let back: NleTimeline = serde_json::from_str(&serde_json::to_string(&tl).unwrap()).unwrap();
        assert_eq!(back, tl);
    }

    #[test]
    fn renderiza_clipes_e_transicoes_na_timeline() {
        let d = tempfile::tempdir().unwrap();
        let mut comp = Comp::new("nle", 32, 18, 10.0, 1.0);
        comp.background = [0.0, 0.0, 0.0, 1.0];
        let mut tl = NleTimeline::new();
        let v = tl.add_track(TrackKind::Video, "V1");
        let a = tl.add_clip(v, solid_clip([1.0, 0.0, 0.0], 0.0, 0.5)).unwrap();
        let b = tl.add_clip(v, solid_clip([0.0, 0.0, 1.0], 0.5, 0.5)).unwrap();
        // sem transição, 0.25 é vermelho puro; 0.75 é azul puro
        let px = |tl: &NleTimeline, t: f64| {
            let mut cache = RenderCache::default();
            render_timeline_rgba(&comp, tl, d.path(), t, 32, 18, &mut cache)
        };
        let red = px(&tl, 0.25);
        assert_eq!(&red[0..4], &[255, 0, 0, 255]);
        let blue = px(&tl, 0.75);
        assert_eq!(&blue[0..4], &[0, 0, 255, 255]);
        // transição de entrada em B (0.2 s): no meio (0.6) mistura vermelho/azul
        tl.set_transition_in(b, Some(Transition::new(TransitionKind::CrossDissolve, 0.2)));
        let mid = px(&tl, 0.6);
        assert!(mid[0] > 80 && mid[0] < 180 && mid[2] > 80 && mid[2] < 180, "mistura: {:?}", &mid[0..4]);
        // dip to black no meio fica perto do preto
        tl.set_transition_in(b, Some(Transition::new(TransitionKind::DipToBlack, 0.2)));
        let dip = px(&tl, 0.6);
        assert!(dip[0] < 120 && dip[2] < 120, "{:?}", &dip[0..4]);
        // opacidade do clipe e fade
        let mut tl2 = NleTimeline::new();
        let v2 = tl2.add_track(TrackKind::Video, "V1");
        let c = tl2.add_clip(v2, solid_clip([1.0, 1.0, 1.0], 0.0, 1.0)).unwrap();
        tl2.clip_mut(c).unwrap().opacity = 0.5;
        let p = px(&tl2, 0.5);
        assert!((p[0] as i32 - 128).abs() <= 2, "{:?}", &p[0..4]);
        tl2.clip_mut(c).unwrap().fade_out = 0.5;
        let p2 = px(&tl2, 0.9);
        assert!(p2[0] < 40, "fade para fora: {:?}", &p2[0..4]);
        let _ = a;
    }

    #[test]
    fn clipes_de_motion_3d_2d_e_video_compoem_na_mesma_linha_do_tempo() {
        let d = tempfile::tempdir().unwrap();
        let mut comp = Comp::new("unificado", 48, 32, 5.0, 1.2);
        comp.background = [0.0, 0.0, 0.0, 1.0];
        // motion: uma camada sólida verde no centro
        let li = comp.add(LayerKind::Solid { color: [0.0, 0.8, 0.1] });
        comp.layers[li].transform.position = crate::compositor::Animated::new([24.0, 16.0]);
        comp.layers[li].transform.scale = crate::compositor::Animated::new([50.0, 50.0]);
        // 3D: cubo animado
        let mut main = Main::new();
        let id = main.add_primitive(Primitive::Cube, 1.5);
        if let Some(o) = main.object_mut(id) { o.name = "cubo".into(); }
        mio::save(&main, &d.path().join("cena.tmodel")).unwrap();
        let mut stage = Stage3D::from_source(d.path(), 1, "cena", "cena.tmodel").unwrap();
        stage.key_object("cubo", 0.0, &Transform { location: v3(-1.0, 0.0, 0.0), ..Default::default() }, Interp::Linear);
        stage.key_object("cubo", 1.0, &Transform { location: v3(1.0, 0.0, 0.0), ..Default::default() }, Interp::Ease);
        comp.stages3d.push(stage);
        // 2D: storyboard com um desenho vermelho
        let mut doc = crate::board::doc::BoardDoc::new("animatic", 48, 32, crate::board::doc::PAPER, 5);
        doc.board["frames"][0]["duration"] = serde_json::json!(5);
        let layer = doc.active_layer(0);
        doc.tile_mut(&layer, 0, 0).dab(10.0, 10.0, 4.0, 1.0, [220, 20, 20], 1.0, crate::board::tile::DabMode::Over);
        let mut pics = crate::board::compose::Pictures::default();
        doc.save(&d.path().join("desenho.storyboard"), |d, i| crate::board::compose::thumbnail_png(d, &mut pics, i)).unwrap();
        let anim = Animation2D::from_source(d.path(), 1, "desenho", "desenho.storyboard").unwrap();
        comp.anim2d.push(anim);
        // vídeo: gera um clipe azul com ffmpeg (se instalado)
        let video_path = d.path().join("azul.mp4");
        let mut has_video = false;
        if let Some(ff) = crate::board::export::ffmpeg_path() {
            has_video = crate::util::command(&ff)
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=blue:s=48x32:r=5:d=1", "-pix_fmt", "yuv420p"])
                .arg(&video_path)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }
        // timeline: motion 0..0.3, 3D 0.3..0.6, 2D 0.6..0.9, vídeo 0.9..1.2
        let mut tl = NleTimeline::new();
        let v = tl.add_track(TrackKind::Video, "V1");
        tl.add_clip(v, Clip::new("motion", ClipSource::Motion, 0.0, 0.3));
        tl.add_clip(v, Clip::new("3d", ClipSource::Stage3D { stage: 1 }, 0.3, 0.3));
        tl.add_clip(v, Clip::new("2d", ClipSource::Animation2D { anim: 1 }, 0.6, 0.3));
        if has_video {
            tl.add_clip(v, Clip::new("vídeo", ClipSource::Video { path: "azul.mp4".into() }, 0.9, 0.3));
        }
        comp.edit = Some(tl.clone());
        let mut cache = RenderCache::default();
        // motion: pixel central esverdeado
        let f0 = render_timeline_rgba(&comp, &tl, d.path(), 0.15, 48, 32, &mut cache);
        let center = |rgba: &[u8]| {
            let i = (16 * 48 + 24) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        let c0 = center(&f0);
        assert!(c0[1] > 120 && c0[0] < 80, "motion verde: {c0:?}");
        // 3D: algum pixel não preto
        let f1 = render_timeline_rgba(&comp, &tl, d.path(), 0.45, 48, 32, &mut cache);
        assert!(f1.chunks_exact(4).any(|p| p[0] > 20 || p[1] > 20 || p[2] > 20), "3D desenha");
        // 2D: a mancha vermelha aparece (canvas tem fundo de papel se light_table; aqui transparente + dab)
        let f2 = render_timeline_rgba(&comp, &tl, d.path(), 0.75, 48, 32, &mut cache);
        assert!(f2.chunks_exact(4).any(|p| p[0] > 100 && p[1] < 100), "2D vermelho desenha");
        if has_video {
            let f3 = render_timeline_rgba(&comp, &tl, d.path(), 1.05, 48, 32, &mut cache);
            assert!(f3.chunks_exact(4).any(|p| p[2] > 150 && p[0] < 100), "vídeo azul desenha");
        }
        // Comp::render usa a timeline unificada quando há clipes
        let pix = comp.render(d.path(), 0.15, 1.0, &mut cache).unwrap();
        assert_eq!((pix.width(), pix.height()), (48, 32));
        let data = pix.data();
        let i = (16 * 48 + 24) * 4;
        assert!(data[i + 1] > data[i], "Comp::render usa a timeline");
    }

    #[test]
    fn audio_mistura_volume_fades_e_exporta_mp4_configuravel() {
        let Some(_) = crate::board::export::ffmpeg_path() else { return };
        let d = tempfile::tempdir().unwrap();
        // um tom senoidal de 1 s em WAV
        let rate = 48000u32;
        let mut samples = vec![0.0f32; (rate as usize) * 2];
        for i in 0..rate as usize {
            let v = (i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.3;
            samples[i * 2] = v;
            samples[i * 2 + 1] = v;
        }
        crate::daw::render::write_wav(&d.path().join("tom.wav"), &samples, rate, crate::daw::render::Depth::Pcm16).unwrap();
        let mut comp = Comp::new("som", 64, 36, 10.0, 0.4);
        comp.background = [0.0, 0.0, 0.0, 1.0];
        let mut tl = NleTimeline::new();
        let v = tl.add_track(TrackKind::Video, "V1");
        tl.add_clip(v, solid_clip([0.9, 0.2, 0.1], 0.0, 0.4));
        let au = tl.add_track(TrackKind::Audio, "A1");
        let ac = tl.add_clip(au, Clip::new("tom", ClipSource::Audio { path: "tom.wav".into() }, 0.0, 0.4)).unwrap();
        tl.clip_mut(ac).unwrap().fade_in = 0.1;
        tl.clip_mut(ac).unwrap().volume = 0.5;
        let (mix, has) = mix_audio(&comp, &tl, d.path(), 48000).unwrap();
        assert!(has);
        assert_eq!(mix.len(), (0.4 * 48000.0) as usize * 2);
        assert!(mix.iter().any(|v| v.abs() > 0.01));
        assert!(mix[0].abs() < 0.01, "fade in começa do silêncio");
        tl.track_mut(au).unwrap().muted = true;
        let (mix2, _) = mix_audio(&comp, &tl, d.path(), 48000).unwrap();
        assert!(mix2.iter().all(|v| v.abs() < 1e-6), "trilha mutada silencia");
        tl.track_mut(au).unwrap().muted = false;
        comp.edit = Some(tl.clone());

        // export MP4 com resolução e bitrate configurados
        let settings = ExportSettings { codec: "h264".into(), bitrate_kbps: 500, crf: 18, width: Some(48), height: Some(32), audio_bitrate_kbps: 128 };
        assert_eq!(settings.dims(64, 36, 1.0), (48, 32));
        assert_eq!(settings.dims(64, 36, 0.5), (24, 16));
        let out = d.path().join("Filmes/saida.mp4");
        let cache_dir = d.path().join("cache");
        let mut prog = Vec::new();
        export_unified_mp4(&comp, &tl, d.path(), &out, 1.0, Some(&settings), Some(&cache_dir), &mut |p| prog.push(p)).unwrap();
        assert!(out.is_file());
        assert!(prog.last().copied().unwrap_or(0.0) > 0.99);
        let info = media::video_info(&out).unwrap();
        assert_eq!((info.width, info.height), (48, 32), "{info:?}");
        assert!(info.audio, "o MP4 leva o áudio misturado");
        assert!(!cache_dir.exists(), "cache de quadros é limpo após sucesso");
    }

    #[test]
    fn cache_de_quadros_retoma_sem_redesenhar() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("job");
        let bytes = vec![77u8; 4 * 2 * 4];
        let mut called = 0;
        let got = cached_frame(&dir, 3, 4, 2, || Ok(bytes.clone())).unwrap();
        assert_eq!(got, bytes);
        assert_eq!(std::fs::read(dir.join("frame_00000003.rgba")).unwrap(), bytes);
        // second call reuses the file and never runs the render closure
        let got2 = cached_frame(&dir, 3, 4, 2, || {
            called += 1;
            Err("não devia renderizar de novo".into())
        })
        .unwrap();
        assert_eq!(got2, bytes);
        assert_eq!(called, 0);
        // wrong-sized cache is replaced
        std::fs::write(dir.join("frame_00000004.rgba"), b"curto").unwrap();
        let got3 = cached_frame(&dir, 4, 4, 2, || Ok(bytes.clone())).unwrap();
        assert_eq!(got3, bytes);
    }

    #[test]
    fn fluxo_de_aceite_3d_2d_motion_video_audio_salva_exporta_e_reabre() {
        use crate::compositor::{Animated, LayerKind, ShapeKind, ShapeSpec};
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        // 1) modelo 3D do visual studio (.tmodel)
        let mut main = Main::new();
        let cube = main.add_primitive(Primitive::Cube, 1.5);
        if let Some(o) = main.object_mut(cube) { o.name = "cubo".into(); }
        mio::save(&main, &root.join("cubo.tmodel")).unwrap();
        // 2) desenho do visual studio (.storyboard) com dois desenhos e holds
        let mut doc = crate::board::doc::BoardDoc::new("animatic", 96, 54, crate::board::doc::PAPER, 5);
        doc.board["frames"][0]["duration"] = serde_json::json!(3);
        let l0 = doc.active_layer(0);
        doc.tile_mut(&l0, 0, 0).dab(20.0, 20.0, 5.0, 1.0, [220, 20, 20], 1.0, crate::board::tile::DabMode::Over);
        let n = doc.add_frame(1);
        doc.board["frames"][n]["duration"] = serde_json::json!(3);
        let l1 = doc.active_layer(n);
        doc.tile_mut(&l1, 0, 0).dab(70.0, 30.0, 5.0, 1.0, [20, 20, 220], 1.0, crate::board::tile::DabMode::Over);
        let mut pics = crate::board::compose::Pictures::default();
        doc.save(&root.join("desenho.storyboard"), |d, i| crate::board::compose::thumbnail_png(d, &mut pics, i)).unwrap();
        // 3) vídeo curto (ffmpeg) e 4) áudio WAV
        let ff = crate::board::export::ffmpeg_path();
        let has_video = if let Some(ff) = &ff {
            crate::util::command(ff)
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=blue:s=96x54:r=5:d=1", "-pix_fmt", "yuv420p"])
                .arg(root.join("video.mp4"))
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        } else { false };
        let rate = 48000u32;
        let mut tone = vec![0.0f32; rate as usize];
        for i in 0..rate as usize {
            tone[i] = (i as f32 / rate as f32 * 330.0 * std::f32::consts::TAU).sin() * 0.2;
        }
        crate::daw::render::write_wav(&root.join("tom.wav"), &tone, rate, crate::daw::render::Depth::Pcm16).unwrap();

        // projeto de cinema unificado
        let mut comp = Comp::new("aceite", 96, 54, 5.0, 1.2);
        comp.background = [0.0, 0.0, 0.0, 1.0];
        // motion: forma animada
        let li = comp.add(LayerKind::Shape { shape: ShapeSpec { kind: ShapeKind::Rect { w: 32.0, h: 20.0, round: 0.0 }, fill: [0.1, 0.8, 0.2, 1.0], ..Default::default() } });
        comp.layers[li].transform.position = Animated::new([48.0, 27.0]);
        comp.layers[li].opacity.set(0.0, 0.0, crate::compositor::Interp::Linear);
        comp.layers[li].opacity.set(0.3, 100.0, crate::compositor::Interp::Linear);
        // 3D: stage a partir do .tmodel + chaves de objeto/câmera/luz
        let mut stage = Stage3D::from_source(root, 1, "cubo", "cubo.tmodel").unwrap();
        stage.key_object("cubo", 0.0, &Transform { location: v3(-1.0, 0.0, 0.0), ..Default::default() }, Interp::Linear);
        stage.key_object("cubo", 1.0, &Transform { location: v3(1.0, 0.0, 0.0), ..Default::default() }, Interp::Ease);
        let pose = crate::anim3d::CameraPose { location: [4.0, -6.0, 3.0], target: [0.0, 0.0, 0.0], fov: 40.0, ortho: false };
        stage.key_camera(0.0, &pose, Interp::Linear);
        stage.add_light(LightAnim::default());
        comp.stages3d.push(stage);
        // 2D: animação quadro a quadro
        let mut anim = Animation2D::from_source(root, 1, "desenho", "desenho.storyboard").unwrap();
        anim.onion = false;
        comp.anim2d.push(anim);
        // timeline unificada com as quatro fontes + título + áudio
        let mut tl = NleTimeline::new();
        let v = tl.add_track(TrackKind::Video, "V1");
        let m = tl.add_clip(v, Clip::new("motion", ClipSource::Motion, 0.0, 0.3)).unwrap();
        let s = tl.add_clip(v, Clip::new("3d", ClipSource::Stage3D { stage: 1 }, 0.3, 0.3)).unwrap();
        tl.set_transition_in(s, Some(Transition::new(TransitionKind::CrossDissolve, 0.1)));
        let a = tl.add_clip(v, Clip::new("2d", ClipSource::Animation2D { anim: 1 }, 0.6, 0.3)).unwrap();
        if has_video {
            tl.add_clip(v, Clip::new("vídeo", ClipSource::Video { path: "video.mp4".into() }, 0.9, 0.3));
        }
        let titles = tl.add_track(TrackKind::Video, "títulos");
        tl.add_clip(titles, Clip::new("título", ClipSource::Title { text: TextSpec { text: "aceite".into(), size: 14.0, fill: [1.0, 1.0, 1.0, 1.0], ..Default::default() } }, 0.05, 1.1));
        let au = tl.add_track(TrackKind::Audio, "A1");
        let ac = tl.add_clip(au, Clip::new("tom", ClipSource::Audio { path: "tom.wav".into() }, 0.0, 1.2)).unwrap();
        tl.clip_mut(ac).unwrap().fade_out = 0.2;
        tl.clip_mut(ac).unwrap().volume = 0.6;
        comp.edit = Some(tl.clone());
        comp.export = ExportSettings { codec: "h264".into(), bitrate_kbps: 700, crf: 18, width: Some(96), height: Some(54), audio_bitrate_kbps: 128 };
        // confere que cada trecho desenha algo (não é só fundo preto)
        let mut cache = RenderCache::default();
        let bright = |px: &[u8]| px.chunks_exact(4).any(|p| p[0] > 12 || p[1] > 12 || p[2] > 12);
        for t in [0.1, 0.4, 0.7, 1.0] {
            if t > 0.85 && !has_video { continue; }
            let f = render_timeline_rgba(&comp, &tl, root, t, 96, 54, &mut cache);
            assert!(bright(&f), "quadro em {t}s tem conteúdo");
        }
        // salva o .tcinema atômico e reabre sem perdas
        let mut pkg = crate::native::Package::new(crate::native::Kind::Cinema, &comp.name, serde_json::to_value(&comp).unwrap());
        pkg = pkg.with_source("Filmes/aceite.tcinema");
        let path = root.join("Filmes/aceite.tcinema");
        pkg.save(&path).unwrap();
        let back: Comp = serde_json::from_value(crate::native::Package::load(&path).unwrap().content).unwrap();
        assert_eq!(serde_json::to_value(&back).unwrap(), serde_json::to_value(&comp).unwrap(), "projeto reabre sem perdas");
        assert_eq!(back.stages3d.len(), 1);
        assert_eq!(back.anim2d.len(), 1);
        assert_eq!(back.edit.as_ref().unwrap().tracks.len(), 3);
        // exporta pela fila do core (mesma chamada do worker) com cache de retomada
        if ff.is_some() {
            let out = root.join("Filmes/aceite.mp4");
            let cache_dir = root.join("cache-aceite");
            let mut last = 0.0f32;
            comp.export_scaled_with(root, &out, 1.0, Some(&comp.export), Some(&cache_dir), &mut |p| last = p).unwrap();
            assert!(last > 0.99);
            assert!(out.is_file());
            let info = media::video_info(&out).unwrap();
            assert_eq!((info.width, info.height), (96, 54));
            assert!(info.audio, "o MP4 tem a faixa de áudio misturada");
            assert!(info.seconds > 0.9, "{info:?}");
            assert!(!cache_dir.exists());
            let _ = (m, a);
        }
    }

    #[test]
    fn accepts_projeto_unificado_ida_e_volta_sem_perdas() {
        let d = tempfile::tempdir().unwrap();
        let mut comp = Comp::new("filme", 320, 180, 24.0, 3.0);
        comp.layers.push(Default::default());
        let mut tl = NleTimeline::new();
        let v = tl.add_track(TrackKind::Video, "V1");
        tl.add_clip(v, solid_clip([0.2, 0.4, 0.6], 0.0, 3.0));
        tl.master_grade = ColorGrade { exposure: 0.4, saturation: 0.8, ..Default::default() };
        comp.edit = Some(tl.clone());
        comp.export = ExportSettings { codec: "h265".into(), bitrate_kbps: 2400, crf: 20, width: Some(1920), height: Some(1080), audio_bitrate_kbps: 160 };
        let mut pkg = crate::native::Package::new(crate::native::Kind::Cinema, &comp.name, serde_json::to_value(&comp).unwrap());
        pkg = pkg.with_source("Filmes/filme.tcinema");
        let path = d.path().join("Filmes/filme.tcinema");
        pkg.save(&path).unwrap();
        let back = crate::native::Package::load(&path).unwrap();
        let comp2: Comp = serde_json::from_value(back.content).unwrap();
        assert_eq!(serde_json::to_value(&comp2).unwrap(), serde_json::to_value(&comp).unwrap(), "round-trip do projeto unificado sem perdas");
        assert_eq!(comp2.edit.unwrap().tracks[0].clips.len(), 1);
        assert_eq!(comp2.export.codec, "h265");
    }

    #[test]
    fn cache_de_timeline_reusa_quadros_e_limpa() {
        let d = tempfile::tempdir().unwrap();
        let mut comp = Comp::new("cache", 32, 18, 10.0, 1.0);
        comp.background = [0.0, 0.0, 0.0, 1.0];
        comp.add(crate::compositor::LayerKind::Solid { color: [0.8, 0.2, 0.1] });
        let mut tl = NleTimeline::new();
        let v = tl.add_track(TrackKind::Video, "V1");
        tl.add_clip(v, Clip::new("motion", ClipSource::Motion, 0.0, 1.0));
        comp.edit = Some(tl.clone());
        let mut cache = RenderCache::default();
        let a = render_timeline_rgba(&comp, &tl, d.path(), 0.2, 32, 18, &mut cache);
        assert_eq!(cache.nle.cached_frames(), 1);
        let b = render_timeline_rgba(&comp, &tl, d.path(), 0.2, 32, 18, &mut cache);
        assert_eq!(a, b);
        assert_eq!(cache.nle.cached_frames(), 1, "mesmo tempo+size não duplica");
        let _ = render_timeline_rgba(&comp, &tl, d.path(), 0.4, 32, 18, &mut cache);
        assert_eq!(cache.nle.cached_frames(), 2);
        cache.clear();
        assert_eq!(cache.nle.cached_frames(), 0);
        assert!(cache.nle.frames_bytes == 0);
    }

    #[test]
    fn audio_de_video_na_faixa_de_video_entra_na_mixagem_e_mpeg4_exporta() {
        let Some(ff) = crate::board::export::ffmpeg_path() else { return };
        let d = tempfile::tempdir().unwrap();
        let v = d.path().join("com_som.mp4");
        let ok = crate::util::command(&ff)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=green:s=64x36:r=10:d=0.5", "-f", "lavfi", "-i", "sine=frequency=330:duration=0.5", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
            .arg(&v)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok, "gerou vídeo com som");
        let mut comp = Comp::new("v", 64, 36, 10.0, 0.5);
        let mut tl = NleTimeline::new();
        let vt = tl.add_track(TrackKind::Video, "V1");
        tl.add_clip(vt, Clip::new("vídeo", ClipSource::Video { path: "com_som.mp4".into() }, 0.0, 0.5));
        comp.edit = Some(tl.clone());
        let (mix, has) = mix_audio(&comp, &tl, d.path(), 48000).unwrap();
        assert!(has, "o áudio embutido no vídeo da faixa V1 é misturado");
        assert!(mix.chunks_exact(2).any(|s| s[0].abs() > 0.005 || s[1].abs() > 0.005));
        // mpeg4 codec export
        let out = d.path().join("mpeg4.mp4");
        let settings = ExportSettings { codec: "mpeg4".into(), bitrate_kbps: 300, crf: 4, width: Some(64), height: Some(36), audio_bitrate_kbps: 128 };
        let mut p = 0.0;
        export_unified_mp4(&comp, &tl, d.path(), &out, 1.0, Some(&settings), None, &mut |x| p = x).unwrap();
        assert!(p > 0.99);
        let info = media::video_info(&out).unwrap();
        assert_eq!((info.width, info.height), (64, 36));
        assert!(info.audio, "o som do vídeo também atravessa o MP4");
    }

}
