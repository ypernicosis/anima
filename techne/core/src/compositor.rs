//! Cinema: an After Effects-like composition, its keyframes, its frame
//! renderer and the import of EffectCraft `.ecproj` files.
//!
//! The model is deliberately small and serialisable. A comp is a stack of
//! layers (text, solid, shape, image, video) with a transform, opacity keys,
//! a blend mode and a few effects. The renderer draws a frame on the CPU with
//! tiny-skia; the export pipes raw frames to ffmpeg. Everything is pure Rust
//! except the ffmpeg process that encodes the video.

use ab_glyph::{Font, FontRef};
use crate::anim2d::Animation2D;
use crate::anim3d::Stage3D;
use crate::motion::{Bounds, EaseCurve, Response};
use crate::nle::{ExportSettings, NleTimeline};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tiny_skia::{
    BlendMode as SkBlendMode, Color, FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint,
    Rect as SkRect, Stroke, Transform as SkTransform,
};

/// Ticks per second in EffectCraft/After Effects project files.
pub const TICKS: f64 = 254_016_000_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interp {
    Hold,
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

impl Default for Interp {
    fn default() -> Self {
        Interp::EaseInOut
    }
}

impl Interp {
    fn ease(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Interp::Hold => 0.0,
            Interp::Linear => t,
            Interp::EaseIn => t * t,
            Interp::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Interp::EaseInOut => t * t * (3.0 - 2.0 * t),
        }
    }
}

/// A value that can hold keyframes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Animated<T> {
    pub value: T,
    #[serde(default)]
    pub keys: Vec<Key<T>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Key<T> {
    /// Local layer time, in seconds.
    pub time: f64,
    pub value: T,
    #[serde(default)]
    pub interp: Interp,
    /// A pulled curve or a named preset. `None` means the curve implied by
    /// `interp`, so files written before the curve editor keep their easing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<EaseCurve>,
    /// The response tail launched when the animation arrives at this key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<Response>,
}

/// The curve a key eases its outgoing segment with.
pub fn ease_of<T>(key: &Key<T>) -> EaseCurve {
    if let Some(c) = key.ease {
        return c;
    }
    match key.interp {
        Interp::Hold | Interp::Linear => EaseCurve::LINEAR,
        Interp::EaseIn => EaseCurve::Bezier { x1: 0.42, y1: 0.0, x2: 1.0, y2: 1.0 },
        Interp::EaseOut => EaseCurve::Bezier { x1: 0.0, y1: 0.0, x2: 0.58, y2: 1.0 },
        Interp::EaseInOut => EaseCurve::EASE_IN_OUT,
    }
}

impl<T: Copy + Interpolate> Default for Animated<T>
where
    T: Default,
{
    fn default() -> Self {
        Animated { value: T::default(), keys: Vec::new() }
    }
}

impl<T: Copy + Interpolate> Animated<T> {
    pub fn new(value: T) -> Self {
        Animated { value, keys: Vec::new() }
    }

    pub fn animated(&self) -> bool {
        !self.keys.is_empty()
    }

    pub fn at(&self, t: f64) -> T {
        if self.keys.is_empty() {
            return self.value;
        }
        if t <= self.keys[0].time {
            return self.keys[0].value;
        }
        let i = self.keys.partition_point(|k| k.time <= t).saturating_sub(1);
        let a = &self.keys[i];
        let base = match self.keys.get(i + 1) {
            None => a.value,
            Some(b) if a.interp == Interp::Hold || b.time <= a.time => a.value,
            Some(b) => {
                let u = ((t - a.time) / (b.time - a.time)) as f32;
                let f = match a.ease {
                    Some(c) => c.eval(u),
                    // Before the curve editor, a key only had its interpolation;
                    // these are kept exactly so old compositions do not move.
                    None => a.interp.ease(u),
                };
                a.value.lerp(b.value, f)
            }
        };
        // The response rides on top of the interpolation, launched by the
        // velocity with which the animation arrived at this key.
        match a.response {
            Some(r) => {
                let v = self.arrival_velocity(i);
                let gain = (r.amount / 100.0) * r.wave((t - a.time) as f32);
                base.add_scaled(v, gain)
            }
            None => base,
        }
    }

    /// The derivative of the incoming segment at `key` — units per second.
    fn arrival_velocity(&self, key: usize) -> T {
        if key == 0 || key >= self.keys.len() {
            return T::zero();
        }
        let prev = &self.keys[key - 1];
        let a = &self.keys[key];
        if a.time <= prev.time || prev.interp == Interp::Hold {
            return T::zero();
        }
        const EPS: f32 = 1e-3;
        let before = prev.value.lerp(a.value, prev.ease.map(|c| c.eval(1.0 - EPS)).unwrap_or_else(|| prev.interp.ease(1.0 - EPS)));
        a.value.sub(before).scale(1.0 / EPS)
    }

    pub fn set(&mut self, time: f64, value: T, interp: Interp) {
        if let Some(k) = self.keys.iter_mut().find(|k| (k.time - time).abs() < 1e-6) {
            k.value = value;
            k.interp = interp;
        } else {
            self.keys.push(Key { time, value, interp, ease: None, response: None });
            self.keys.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
        }
        self.value = value;
    }

    pub fn key_at(&self, time: f64) -> Option<usize> {
        self.keys.iter().position(|k| (k.time - time).abs() < 1e-6)
    }

    pub fn remove(&mut self, time: f64) -> bool {
        let before = self.keys.len();
        self.keys.retain(|k| (k.time - time).abs() >= 1e-6);
        before != self.keys.len()
    }
}

pub trait Interpolate: Copy {
    fn lerp(self, other: Self, t: f32) -> Self;
    fn sub(self, other: Self) -> Self;
    fn scale(self, k: f32) -> Self;
    fn add_scaled(self, delta: Self, k: f32) -> Self;
    fn zero() -> Self;
}

impl Interpolate for f32 {
    fn lerp(self, other: Self, t: f32) -> Self {
        self + (other - self) * t
    }
    fn sub(self, other: Self) -> Self {
        self - other
    }
    fn scale(self, k: f32) -> Self {
        self * k
    }
    fn add_scaled(self, delta: Self, k: f32) -> Self {
        self + delta * k
    }
    fn zero() -> Self {
        0.0
    }
}

impl Interpolate for [f32; 2] {
    fn lerp(self, other: Self, t: f32) -> Self {
        [self[0] + (other[0] - self[0]) * t, self[1] + (other[1] - self[1]) * t]
    }
    fn sub(self, other: Self) -> Self {
        [self[0] - other[0], self[1] - other[1]]
    }
    fn scale(self, k: f32) -> Self {
        [self[0] * k, self[1] * k]
    }
    fn add_scaled(self, delta: Self, k: f32) -> Self {
        [self[0] + delta[0] * k, self[1] + delta[1] * k]
    }
    fn zero() -> Self {
        [0.0; 2]
    }
}

impl Interpolate for [f32; 3] {
    fn lerp(self, other: Self, t: f32) -> Self {
        [self[0] + (other[0] - self[0]) * t, self[1] + (other[1] - self[1]) * t, self[2] + (other[2] - self[2]) * t]
    }
    fn sub(self, other: Self) -> Self {
        [self[0] - other[0], self[1] - other[1], self[2] - other[2]]
    }
    fn scale(self, k: f32) -> Self {
        [self[0] * k, self[1] * k, self[2] * k]
    }
    fn add_scaled(self, delta: Self, k: f32) -> Self {
        [self[0] + delta[0] * k, self[1] + delta[1] * k, self[2] + delta[2] * k]
    }
    fn zero() -> Self {
        [0.0; 3]
    }
}

impl Interpolate for [f32; 4] {
    fn lerp(self, other: Self, t: f32) -> Self {
        [self[0] + (other[0] - self[0]) * t, self[1] + (other[1] - self[1]) * t, self[2] + (other[2] - self[2]) * t, self[3] + (other[3] - self[3]) * t]
    }
    fn sub(self, other: Self) -> Self {
        [self[0] - other[0], self[1] - other[1], self[2] - other[2], self[3] - other[3]]
    }
    fn scale(self, k: f32) -> Self {
        [self[0] * k, self[1] * k, self[2] * k, self[3] * k]
    }
    fn add_scaled(self, delta: Self, k: f32) -> Self {
        [self[0] + delta[0] * k, self[1] + delta[1] * k, self[2] + delta[2] * k, self[3] + delta[3] * k]
    }
    fn zero() -> Self {
        [0.0; 4]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default = "center2")]
    pub position: Animated<[f32; 2]>,
    #[serde(default = "one2")]
    pub scale: Animated<[f32; 2]>,
    #[serde(default)]
    pub rotation: Animated<f32>,
    #[serde(default)]
    pub anchor: [f32; 2],
}

fn center2() -> Animated<[f32; 2]> {
    Animated::new([0.0, 0.0])
}
fn one2() -> Animated<[f32; 2]> {
    Animated::new([100.0, 100.0])
}

impl Default for Transform {
    fn default() -> Self {
        Transform { position: Animated::new([0.0, 0.0]), scale: Animated::new([100.0, 100.0]), rotation: Animated::new(0.0), anchor: [0.0, 0.0] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    Normal,
    Add,
    Screen,
    Multiply,
    Overlay,
}

impl Default for Blend {
    fn default() -> Self {
        Blend::Normal
    }
}

impl Blend {
    fn sk(self) -> SkBlendMode {
        match self {
            Blend::Normal => SkBlendMode::SourceOver,
            Blend::Add => SkBlendMode::Plus,
            Blend::Screen => SkBlendMode::Screen,
            Blend::Multiply => SkBlendMode::Multiply,
            Blend::Overlay => SkBlendMode::Overlay,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontFace {
    Regular,
    Medium,
    Bold,
    Italic,
}

impl Default for FontFace {
    fn default() -> Self {
        FontFace::Regular
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

impl Default for TextAlign {
    fn default() -> Self {
        TextAlign::Center
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextSpec {
    pub text: String,
    #[serde(default)]
    pub font: FontFace,
    #[serde(default = "text_size")]
    pub size: f32,
    #[serde(default = "white")]
    pub fill: [f32; 4],
    #[serde(default)]
    pub stroke: [f32; 4],
    #[serde(default)]
    pub stroke_width: f32,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub tracking: f32,
    #[serde(default)]
    pub line_height: Option<f32>,
}

fn text_size() -> f32 {
    72.0
}
fn white() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

impl Default for TextSpec {
    fn default() -> Self {
        TextSpec { text: "texto".into(), font: FontFace::Regular, size: 72.0, fill: white(), stroke: [0.0; 4], stroke_width: 0.0, align: TextAlign::Center, tracking: 0.0, line_height: None }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShapeKind {
    Rect { w: f32, h: f32, round: f32 },
    Ellipse { w: f32, h: f32 },
    Polygon { sides: u32, radius: f32 },
    Star { points: u32, outer: f32, inner: f32 },
}

impl Default for ShapeKind {
    fn default() -> Self {
        ShapeKind::Rect { w: 400.0, h: 200.0, round: 0.0 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShapeSpec {
    #[serde(default)]
    pub kind: ShapeKind,
    #[serde(default = "white")]
    pub fill: [f32; 4],
    #[serde(default)]
    pub stroke: [f32; 4],
    #[serde(default)]
    pub stroke_width: f32,
}

impl Default for ShapeSpec {
    fn default() -> Self {
        ShapeSpec { kind: ShapeKind::default(), fill: white(), stroke: [0.0; 4], stroke_width: 0.0 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Effect {
    Blur { radius: f32 },
    Glow { radius: f32, intensity: f32, color: [f32; 4] },
    Shadow { radius: f32, dx: f32, dy: f32, color: [f32; 4] },
    /// The 2D-sprite rim light from the "caveman" technique.
    RimLight { settings: crate::sprite_light::Settings },
    /// A halftone screen over the layer: rings, dots or lines of ink on paper.
    Halftone { settings: crate::halftone::Halftone },
    /// A torn, grainy threshold of the layer: the ink and paper stencil.
    TornEdges { settings: crate::halftone::TornEdges },
}

impl Effect {
    pub fn label(&self) -> &'static str {
        match self {
            Effect::Blur { .. } => "blur",
            Effect::Glow { .. } => "glow",
            Effect::Shadow { .. } => "shadow",
            Effect::RimLight { .. } => "rim light",
            Effect::Halftone { .. } => "retícula",
            Effect::TornEdges { .. } => "bordas rasgadas",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LayerKind {
    Text { text: TextSpec },
    Solid { color: [f32; 3] },
    Shape { shape: ShapeSpec },
    Image { path: String },
    Video { path: String },
    Audio { path: String },
}

impl LayerKind {
    pub fn label(&self) -> &'static str {
        match self {
            LayerKind::Text { .. } => "texto",
            LayerKind::Solid { .. } => "sólido",
            LayerKind::Shape { .. } => "forma",
            LayerKind::Image { .. } => "imagem",
            LayerKind::Video { .. } => "vídeo",
            LayerKind::Audio { .. } => "áudio",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub in_point: f64,
    /// 0 means the end of the composition (relative to `start`).
    #[serde(default)]
    pub out_point: f64,
    #[serde(default)]
    pub kind: Option<LayerKind>,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default = "opacity100")]
    pub opacity: Animated<f32>,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default)]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub enabled: bool,
}

fn opacity100() -> Animated<f32> {
    Animated::new(100.0)
}

impl Default for Layer {
    fn default() -> Self {
        Layer { id: 0, name: "camada".into(), start: 0.0, in_point: 0.0, out_point: 0.0, kind: None, transform: Transform::default(), opacity: opacity100(), blend: Blend::Normal, effects: Vec::new(), enabled: true }
    }
}

impl Layer {
    pub fn local(&self, comp_time: f64) -> f64 {
        comp_time - self.start
    }

    pub fn active(&self, comp_time: f64, comp_duration: f64) -> bool {
        let local = self.local(comp_time);
        let out = if self.out_point > 0.0 { self.out_point } else { comp_duration - self.start };
        local >= self.in_point - 1e-6 && local < out + 1e-6
    }

    pub fn end(&self, comp_duration: f64) -> f64 {
        if self.out_point > 0.0 { self.start + self.out_point } else { comp_duration }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comp {
    pub name: String,
    pub width: u32,
    pub height: u32,
    #[serde(default = "fps30")]
    pub fps: f64,
    #[serde(default = "duration5")]
    pub duration: f64,
    #[serde(default = "black")]
    pub background: [f32; 4],
    #[serde(default)]
    pub layers: Vec<Layer>,
    /// One soundtrack, vault-relative or absolute.
    #[serde(default)]
    pub audio: String,
    /// Beat guides in seconds. Techne keeps them; `.ecproj` does not carry
    /// them back, so they live in the `.tcinema`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<f64>,
    #[serde(default)]
    pub next_id: u64,
    /// Native project format marker (`.tcinema` package content v2).
    #[serde(default = "cinema_format")]
    pub format: String,
    /// Output configuration (codec, bitrate/CRF, optional resolution).
    #[serde(default)]
    pub export: ExportSettings,
    /// 3D stages available to the unified timeline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stages3d: Vec<Stage3D>,
    /// 2D frame-by-frame animations available to the unified timeline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anim2d: Vec<Animation2D>,
    /// Unified NLE timeline. `None` keeps the classic motion-only comp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<NleTimeline>,
}

fn cinema_format() -> String {
    "techne.tcinema/2".into()
}

fn fps30() -> f64 {
    30.0
}
fn duration5() -> f64 {
    5.0
}
fn black() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

impl Default for Comp {
    fn default() -> Self {
        Comp {
            name: "composição".into(),
            width: 1080,
            height: 1920,
            fps: 30.0,
            duration: 5.0,
            background: black(),
            layers: Vec::new(),
            audio: String::new(),
            markers: Vec::new(),
            next_id: 1,
            format: cinema_format(),
            export: ExportSettings::default(),
            stages3d: Vec::new(),
            anim2d: Vec::new(),
            edit: None,
        }
    }
}

impl Comp {
    pub fn new(name: &str, width: u32, height: u32, fps: f64, duration: f64) -> Comp {
        Comp {
            name: name.into(),
            width: width.max(2),
            height: height.max(2),
            fps: fps.max(1.0),
            duration: duration.max(0.1),
            background: black(),
            layers: Vec::new(),
            audio: String::new(),
            markers: Vec::new(),
            next_id: 1,
            format: cinema_format(),
            export: ExportSettings::default(),
            stages3d: Vec::new(),
            anim2d: Vec::new(),
            edit: None,
        }
    }

    /// True when the unified timeline has clips and is the active picture.
    pub fn has_unified_timeline(&self) -> bool {
        self.edit.as_ref().is_some_and(|e| !e.is_empty())
    }

    /// Ensures a unified timeline exists, creating the default video track.
    pub fn ensure_edit(&mut self) -> &mut NleTimeline {
        if self.edit.is_none() {
            let mut tl = NleTimeline::new();
            tl.add_track(crate::nle::TrackKind::Video, "V1");
            self.edit = Some(tl);
        }
        self.edit.as_mut().unwrap()
    }

    pub fn add(&mut self, kind: LayerKind) -> usize {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let name = format!("{} {}", kind.label(), self.layers.len() + 1);
        let mut layer = Layer { id, name, start: 0.0, out_point: 0.0, kind: Some(kind), enabled: true, ..Default::default() };
        layer.transform.position = Animated::new([self.width as f32 / 2.0, self.height as f32 / 2.0]);
        self.layers.push(layer);
        self.layers.len() - 1
    }

    pub fn duration_real(&self) -> f64 {
        let mut d = self.layers.iter().map(|l| l.end(self.duration)).fold(self.duration, f64::max);
        if let Some(edit) = &self.edit {
            d = d.max(edit.duration());
        }
        d.max(0.1)
    }

    pub fn rel(name: &str) -> String {
        format!("Filmes/{}.comp.json", crate::techne::slug(name))
    }

    pub fn load(root: &Path, rel: &str) -> Result<Comp, String> {
        let text = std::fs::read_to_string(root.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("{rel}: {e}"))
    }

    pub fn save(&self, root: &Path, rel: &str) -> Result<(), String> {
        let path = root.join(rel);
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::vault::write_atomic(&path, &text).map_err(|e| e.to_string())
    }

    pub fn list(root: &Path) -> Vec<String> {
        let mut out: Vec<String> = crate::vault::list(root)
            .into_iter()
            .filter(|e| !e.folder && (e.path.to_lowercase().ends_with(".comp.json") || e.path.to_lowercase().ends_with(".ecproj") || e.path.to_lowercase().ends_with(".tcinema")))
            .map(|e| e.path)
            .collect();
        out.sort_by_key(|p| p.to_lowercase());
        out
    }
}

// ── EffectCraft import ────────────────────────────────────────────────────

fn tick(v: &serde_json::Value) -> f64 {
    v.as_f64().unwrap_or(0.0) / TICKS
}

fn prop<'a>(node: &'a serde_json::Value, name: &str) -> Option<&'a serde_json::Value> {
    if node.get("node").and_then(|n| n.as_str()) == Some("Prop") && node.get("match").and_then(|n| n.as_str()) == Some(name) {
        return Some(node);
    }
    if let Some(arr) = node.get("children").and_then(|c| c.as_array()) {
        for c in arr {
            if let Some(p) = prop(c, name) {
                return Some(p);
            }
        }
    }
    None
}

fn group<'a>(node: &'a serde_json::Value, name: &str) -> Option<&'a serde_json::Value> {
    if node.get("node").and_then(|n| n.as_str()) == Some("Group") && node.get("match").and_then(|n| n.as_str()).is_some_and(|m| m.eq_ignore_ascii_case(name)) {
        return Some(node);
    }
    if let Some(arr) = node.get("children").and_then(|c| c.as_array()) {
        for c in arr {
            if let Some(p) = group(c, name) {
                return Some(p);
            }
        }
    }
    None
}

fn f32_of(v: &serde_json::Value) -> f32 {
    v.as_f64().unwrap_or(0.0) as f32
}

fn value2(v: Option<&serde_json::Value>) -> [f32; 2] {
    let Some(x) = v.and_then(|p| p.get("value")).and_then(|x| x.get("v")) else { return [0.0; 2] };
    if let Some(a) = x.as_array() {
        return [a.first().map(f32_of).unwrap_or(0.0), a.get(1).map(f32_of).unwrap_or(0.0)];
    }
    [0.0; 2]
}

fn value1(v: Option<&serde_json::Value>) -> f32 {
    v.and_then(|p| p.get("value")).and_then(|x| x.get("v")).map(f32_of).unwrap_or(0.0)
}

fn value_color(v: Option<&serde_json::Value>) -> [f32; 4] {
    let Some(x) = v.and_then(|p| p.get("value")).and_then(|x| x.get("v")) else { return [1.0; 4] };
    let Some(a) = x.as_array() else { return [1.0; 4] };
    [a.first().map(f32_of).unwrap_or(1.0), a.get(1).map(f32_of).unwrap_or(1.0), a.get(2).map(f32_of).unwrap_or(1.0), a.get(3).map(f32_of).unwrap_or(1.0)]
}

fn interp_of(k: &serde_json::Value) -> Interp {
    let s = k.get("in_interp").and_then(|v| v.as_str()).or_else(|| k.get("out_interp").and_then(|v| v.as_str())).unwrap_or("Bezier");
    match s {
        "Hold" => Interp::Hold,
        "Linear" => Interp::Linear,
        _ => Interp::EaseInOut,
    }
}

fn anim2(v: Option<&serde_json::Value>) -> Animated<[f32; 2]> {
    let Some(p) = v else { return Animated::new([0.0; 2]) };
    let base = value2(Some(p));
    let mut a = Animated::new(base);
    if let Some(keys) = p.get("keys").and_then(|k| k.as_array()) {
        for k in keys {
            let t = tick(k.get("time").unwrap_or(&serde_json::Value::Null));
            let vv = k.get("value").and_then(|x| x.get("v"));
            let val = vv.and_then(|x| x.as_array()).map(|arr| [arr.first().map(f32_of).unwrap_or(0.0), arr.get(1).map(f32_of).unwrap_or(0.0)]).unwrap_or(base);
            a.keys.push(Key { time: t, value: val, interp: interp_of(k), ease: None, response: None });
        }
        a.keys.sort_by(|x, y| x.time.partial_cmp(&y.time).unwrap_or(std::cmp::Ordering::Equal));
    }
    a
}

fn anim1(v: Option<&serde_json::Value>, default: f32) -> Animated<f32> {
    let Some(p) = v else { return Animated::new(default) };
    let base = value1(Some(p));
    let mut a = Animated::new(base);
    if let Some(keys) = p.get("keys").and_then(|k| k.as_array()) {
        for k in keys {
            let t = tick(k.get("time").unwrap_or(&serde_json::Value::Null));
            let val = k.get("value").and_then(|x| x.get("v")).map(f32_of).unwrap_or(base);
            a.keys.push(Key { time: t, value: val, interp: interp_of(k), ease: None, response: None });
        }
        a.keys.sort_by(|x, y| x.time.partial_cmp(&y.time).unwrap_or(std::cmp::Ordering::Equal));
    }
    a
}

fn text_of(node: &serde_json::Value) -> TextSpec {
    let src = prop(node, "sourceText").and_then(|p| p.get("value")).and_then(|v| v.get("v")).cloned().unwrap_or(serde_json::Value::Null);
    let font = match src.get("font").and_then(|v| v.as_str()).unwrap_or("Inter").to_lowercase().as_str() {
        _ if src.get("style").and_then(|s| s.as_str()).unwrap_or("").to_lowercase().contains("bold") => FontFace::Bold,
        _ if src.get("style").and_then(|s| s.as_str()).unwrap_or("").to_lowercase().contains("italic") => FontFace::Italic,
        _ => FontFace::Regular,
    };
    let _ = font;
    let style = src.get("style").and_then(|s| s.as_str()).unwrap_or("").to_lowercase();
    let face = if style.contains("bold") { FontFace::Bold } else if style.contains("italic") { FontFace::Italic } else if style.contains("medium") { FontFace::Medium } else { FontFace::Regular };
    TextSpec {
        text: src.get("text").and_then(|t| t.as_str()).unwrap_or("").to_string(),
        font: face,
        size: src.get("size").and_then(|v| v.as_f64()).unwrap_or(72.0) as f32,
        fill: value_color(Some(&serde_json::json!({"value":{"v":src.get("fill").cloned().unwrap_or(serde_json::json!([1,1,1,1]))}}))),
        stroke: value_color(Some(&serde_json::json!({"value":{"v":src.get("stroke").cloned().unwrap_or(serde_json::json!([0,0,0,1]))}}))),
        stroke_width: src.get("stroke_width").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
        align: match src.get("justify").and_then(|v| v.as_str()).unwrap_or("Center") {
            "Left" => TextAlign::Left,
            "Right" => TextAlign::Right,
            _ => TextAlign::Center,
        },
        tracking: src.get("tracking").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
        line_height: src.get("leading").and_then(|v| v.as_f64()).map(|v| v as f32),
    }
}

fn shape_of(node: &serde_json::Value) -> ShapeSpec {
    let mut spec = ShapeSpec::default();
    if let Some(g) = group(node, "rect") {
        spec.kind = ShapeKind::Rect { w: value2(prop(g, "size")).get(0).copied().unwrap_or(400.0), h: value2(prop(g, "size")).get(1).copied().unwrap_or(200.0), round: value1(prop(g, "roundness")) };
    } else if let Some(g) = group(node, "ellipse") {
        let s = value2(prop(g, "size"));
        spec.kind = ShapeKind::Ellipse { w: s[0].max(1.0), h: s[1].max(1.0) };
    } else if let Some(g) = group(node, "star") {
        spec.kind = ShapeKind::Star {
            points: value1(prop(g, "points")).max(3.0) as u32,
            outer: value1(prop(g, "outerRadius")).max(1.0),
            inner: value1(prop(g, "innerRadius")).max(0.5),
        };
    } else if let Some(g) = group(node, "polystar") {
        spec.kind = ShapeKind::Star {
            points: value1(prop(g, "points")).max(3.0) as u32,
            outer: value1(prop(g, "outerRadius")).max(1.0),
            inner: value1(prop(g, "innerRadius")).max(0.5),
        };
    }
    if let Some(c) = prop(node, "color") {
        spec.fill = value_color(Some(c));
    }
    spec
}

fn blend_of(s: Option<&str>) -> Blend {
    match s.unwrap_or("Normal") {
        "Add" | "Plus" => Blend::Add,
        "Screen" => Blend::Screen,
        "Multiply" => Blend::Multiply,
        "Overlay" => Blend::Overlay,
        _ => Blend::Normal,
    }
}

/// Imports the active composition of an EffectCraft `.ecproj`.
pub fn from_ecproj(text: &str) -> Result<Comp, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let items = v.get("items").and_then(|x| x.as_object()).ok_or("o .ecproj não tem itens")?;
    let active = v.get("activeComp").and_then(|x| x.as_u64()).unwrap_or(0);
    let item = items
        .iter()
        .find(|(k, _)| k.parse::<u64>().ok() == Some(active))
        .map(|(_, v)| v)
        .or_else(|| items.values().find(|it| it.pointer("/kind/type").and_then(|x| x.as_str()) == Some("Comp")))
        .ok_or("o .ecproj não tem uma composição")?;
    let k = item.get("kind").ok_or("composição sem kind")?;
    let mut comp = Comp::new(
        item.get("name").and_then(|x| x.as_str()).unwrap_or("composição"),
        k.get("width").and_then(|x| x.as_u64()).unwrap_or(1080) as u32,
        k.get("height").and_then(|x| x.as_u64()).unwrap_or(1920) as u32,
        k.pointer("/frame_rate/num").and_then(|x| x.as_f64()).unwrap_or(30.0) / k.pointer("/frame_rate/den").and_then(|x| x.as_f64()).unwrap_or(1.0),
        tick(k.get("duration").unwrap_or(&serde_json::Value::Null)).max(0.1),
    );
    if let Some(bg) = k.get("background").and_then(|x| x.as_array()) {
        comp.background = [bg.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32, bg.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32, bg.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32, 1.0];
    }
    let Some(layers) = k.get("layers").and_then(|x| x.as_array()) else { return Ok(comp) };
    for (idx, l) in layers.iter().enumerate() {
        let source = l.get("source").cloned().unwrap_or(serde_json::Value::Null);
        let source_type = source.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let source_item = source.get("item").and_then(|x| x.as_u64()).and_then(|id| items.get(&id.to_string()));
        let mut layer = Layer {
            id: l.get("id").and_then(|x| x.as_u64()).unwrap_or(idx as u64 + 1),
            name: l.get("name").and_then(|x| x.as_str()).unwrap_or("camada").to_string(),
            start: tick(l.get("start_time").unwrap_or(&serde_json::Value::Null)),
            in_point: tick(l.get("in_point").unwrap_or(&serde_json::Value::Null)),
            out_point: tick(l.get("out_point").unwrap_or(&serde_json::Value::Null)),
            blend: blend_of(l.get("blend_mode").and_then(|x| x.as_str())),
            enabled: l.pointer("/switches/video").and_then(|x| x.as_bool()).unwrap_or(true),
            ..Default::default()
        };
        let props = l.get("props").cloned().unwrap_or(serde_json::Value::Null);
        if let Some(t) = props.get("children").and_then(|c| c.as_array()).and_then(|a| a.iter().find(|c| c.get("match").and_then(|m| m.as_str()).is_some_and(|m| m.eq_ignore_ascii_case("transform")))) {
            layer.transform.position = anim2(prop(t, "position"));
            layer.transform.scale = anim2(prop(t, "scale"));
            layer.transform.rotation = anim1(prop(t, "rotation"), 0.0);
            layer.transform.anchor = value2(prop(t, "anchor"));
            layer.opacity = anim1(prop(t, "opacity"), 100.0);
        } else {
            layer.transform.position = anim2(prop(&props, "position"));
            layer.transform.scale = anim2(prop(&props, "scale"));
            layer.transform.rotation = anim1(prop(&props, "rotation"), 0.0);
            layer.opacity = anim1(prop(&props, "opacity"), 100.0);
        }
        match source_type {
            "Text" => layer.kind = Some(LayerKind::Text { text: text_of(&props) }),
            "Shape" => layer.kind = Some(LayerKind::Shape { shape: shape_of(&props) }),
            "Solid" => {
                if let Some(c) = source_item.and_then(|it| it.pointer("/kind/color")).and_then(|c| c.as_array()) {
                    layer.kind = Some(LayerKind::Solid { color: [c.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32, c.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32, c.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32] });
                }
            }
            "Footage" => {
                if let Some(it) = source_item {
                    let path = it.pointer("/kind/path").and_then(|x| x.as_str()).unwrap_or("");
                    match it.pointer("/kind/kind").and_then(|x| x.as_str()).unwrap_or("") {
                        "Audio" => {
                            if comp.audio.is_empty() {
                                comp.audio = path.to_string();
                            }
                            continue;
                        }
                        "Video" => layer.kind = Some(LayerKind::Video { path: path.to_string() }),
                        "Still" | "Image" => layer.kind = Some(LayerKind::Image { path: path.to_string() }),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        if layer.kind.is_some() {
            comp.layers.push(layer);
        }
    }
    comp.next_id = comp.layers.iter().map(|l| l.id).max().unwrap_or(0) + 1;
    Ok(comp)
}

// ── rendering ─────────────────────────────────────────────────────────────

const INTER: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/Inter-Medium.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");
const INTER_ITALIC: &[u8] = include_bytes!("../../assets/fonts/Inter-Italic.ttf");

#[derive(Default)]
pub struct RenderCache {
    images: std::collections::HashMap<String, Pixmap>,
    pub(crate) nle: crate::nle::NleCache,
}

impl RenderCache {
    pub fn clear(&mut self) {
        self.images.clear();
        self.nle.clear();
    }
}

fn color(rgba: [f32; 4]) -> Color {
    Color::from_rgba(rgba[0].clamp(0.0, 1.0), rgba[1].clamp(0.0, 1.0), rgba[2].clamp(0.0, 1.0), rgba[3].clamp(0.0, 1.0)).unwrap_or(Color::TRANSPARENT)
}

fn paint(rgba: [f32; 4], opacity: f32) -> Paint<'static> {
    let mut p = Paint::default();
    let mut c = rgba;
    c[3] *= opacity.clamp(0.0, 1.0);
    p.set_color(color(c));
    p.anti_alias = true;
    p
}

fn font_for(face: FontFace) -> Option<FontRef<'static>> {
    let data: &'static [u8] = match face {
        FontFace::Regular => INTER,
        FontFace::Medium => INTER_MEDIUM,
        FontFace::Bold => INTER_BOLD,
        FontFace::Italic => INTER_ITALIC,
    };
    FontRef::try_from_slice(data).ok()
}

/// A text path in local coordinates, centred on (0,0).
fn text_path(spec: &TextSpec, size_scale: f32) -> Option<tiny_skia::Path> {
    let font = font_for(spec.font)?;
    let upem = font.units_per_em().unwrap_or(1000.0);
    let size = (spec.size * size_scale).max(1.0);
    let sx = size / upem;
    let tracking = spec.tracking * size / 1000.0;
    let lines: Vec<&str> = spec.text.split('\n').collect();
    let line_h = spec.line_height.unwrap_or(spec.size * 1.2) * size_scale;
    let mut builder = PathBuilder::new();
    let mut any = false;
    let mut max_w = 0.0f32;
    let mut widths = Vec::with_capacity(lines.len());
    for line in &lines {
        let mut w = 0.0;
        for c in line.chars() {
            let gid = font.glyph_id(c);
            w += font.h_advance_unscaled(gid) * sx + tracking;
        }
        widths.push(w.max(0.0));
        max_w = max_w.max(w);
    }
    let total_h = line_h * lines.len() as f32;
    let baseline0 = -total_h / 2.0 + font.ascent_unscaled() * sx;
    for (li, line) in lines.iter().enumerate() {
        let line_w = widths[li];
        let mut pen = match spec.align {
            TextAlign::Left => -max_w / 2.0,
            TextAlign::Center => -line_w / 2.0,
            TextAlign::Right => max_w / 2.0 - line_w,
        };
        let baseline = baseline0 + li as f32 * line_h;
        for c in line.chars() {
            let gid = font.glyph_id(c);
            if let Some(outline) = font.outline(gid) {
                let mut last: Option<(f32, f32)> = None;
                for curve in outline.curves {
                    let pts: [(f32, f32); 4] = match curve {
                        ab_glyph::OutlineCurve::Line(a, b) => [(a.x, a.y), (b.x, b.y), (0.0, 0.0), (0.0, 0.0)],
                        ab_glyph::OutlineCurve::Quad(a, b, c) => [(a.x, a.y), (b.x, b.y), (c.x, c.y), (0.0, 0.0)],
                        ab_glyph::OutlineCurve::Cubic(a, b, c, d) => [(a.x, a.y), (b.x, b.y), (c.x, c.y), (d.x, d.y)],
                    };
                    let p0 = (pen + pts[0].0 * sx, baseline - pts[0].1 * sx);
                    match last {
                        Some(l) if (l.0 - p0.0).abs() < 0.01 && (l.1 - p0.1).abs() < 0.01 => {}
                        _ => builder.move_to(p0.0, p0.1),
                    }
                    any = true;
                    match curve {
                        ab_glyph::OutlineCurve::Line(_, b) => {
                            let p = (pen + b.x * sx, baseline - b.y * sx);
                            builder.line_to(p.0, p.1);
                            last = Some(p);
                        }
                        ab_glyph::OutlineCurve::Quad(_, b, c) => {
                            let p1 = (pen + b.x * sx, baseline - b.y * sx);
                            let p2 = (pen + c.x * sx, baseline - c.y * sx);
                            builder.quad_to(p1.0, p1.1, p2.0, p2.1);
                            last = Some(p2);
                        }
                        ab_glyph::OutlineCurve::Cubic(_, b, c, d) => {
                            let p1 = (pen + b.x * sx, baseline - b.y * sx);
                            let p2 = (pen + c.x * sx, baseline - c.y * sx);
                            let p3 = (pen + d.x * sx, baseline - d.y * sx);
                            builder.cubic_to(p1.0, p1.1, p2.0, p2.1, p3.0, p3.1);
                            last = Some(p3);
                        }
                    }
                }
                builder.close();
            }
            pen += font.h_advance_unscaled(gid) * sx + tracking;
        }
    }
    if any { builder.finish() } else { None }
}

/// Renders a title (TextSpec) centred on a transparent frame as straight
/// RGBA. Used by the NLE title clips and reusable by other studio views.
pub fn render_title_rgba(spec: &TextSpec, w: u32, h: u32, size_scale: f32) -> Option<Vec<u8>> {
    let w = w.max(1);
    let h = h.max(1);
    let mut out = Pixmap::new(w, h)?;
    let path = text_path(spec, size_scale.clamp(0.05, 16.0))?;
    let t = SkTransform::from_translate(w as f32 / 2.0, h as f32 / 2.0);
    out.fill_path(&path, &paint(spec.fill, 1.0), FillRule::Winding, t, None);
    if spec.stroke_width > 0.0 && spec.stroke[3] > 0.0 {
        out.stroke_path(&path, &paint(spec.stroke, 1.0), &Stroke { width: spec.stroke_width * size_scale, ..Default::default() }, t, None);
    }
    Some(crate::board::tile::unpremultiply(out.data()))
}

fn shape_path(kind: &ShapeKind, scale: f32) -> Option<tiny_skia::Path> {
    let mut b = PathBuilder::new();
    match kind {
        ShapeKind::Rect { w, h, .. } => {
            let (w, h) = (w * scale, h * scale);
            b.push_rect(SkRect::from_xywh(-w / 2.0, -h / 2.0, w, h)?);
        }
        ShapeKind::Ellipse { w, h } => {
            let (w, h) = (w * scale, h * scale);
            b.push_oval(SkRect::from_xywh(-w / 2.0, -h / 2.0, w, h)?);
        }
        ShapeKind::Polygon { sides, radius } => {
            let n = (*sides).max(3) as f32;
            let r = radius * scale;
            for i in 0..n as u32 {
                let a = i as f32 / n * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let (x, y) = (r * a.cos(), r * a.sin());
                if i == 0 { b.move_to(x, y); } else { b.line_to(x, y); }
            }
            b.close();
        }
        ShapeKind::Star { points, outer, inner } => {
            let n = (*points).max(3);
            for i in 0..n * 2 {
                let r = if i % 2 == 0 { *outer } else { *inner } * scale;
                let a = i as f32 / (n * 2) as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let (x, y) = (r * a.cos(), r * a.sin());
                if i == 0 { b.move_to(x, y); } else { b.line_to(x, y); }
            }
            b.close();
        }
    }
    b.finish()
}

fn pixmap_from_rgba(rgba: &[u8], w: u32, h: u32) -> Option<Pixmap> {
    if rgba.len() != (w as usize * h as usize * 4) { return None; }
    let mut data = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        let a = px[3] as u16;
        data.push(((px[0] as u16 * a) / 255) as u8);
        data.push(((px[1] as u16 * a) / 255) as u8);
        data.push(((px[2] as u16 * a) / 255) as u8);
        data.push(px[3]);
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(w, h)?)
}

fn image_pixmap(path: &Path) -> Option<Pixmap> {
    let img = image::open(path).ok()?;
    let img = if img.width() > 4096 || img.height() > 4096 { img.thumbnail(4096, 4096) } else { img };
    let rgba = img.to_rgba8();
    pixmap_from_rgba(rgba.as_raw(), rgba.width(), rgba.height())
}

fn weighted(p: &Pixmap) -> Vec<f32> {
    p.data().iter().map(|v| *v as f32).collect()
}

fn blur_pixmap(p: &mut Pixmap, radius: f32) {
    let r = radius.round().max(0.0) as i32;
    if r < 1 { return; }
    let (w, h) = (p.width() as i32, p.height() as i32);
    let mut data = weighted(p);
    let mut tmp = vec![0.0f32; data.len()];
    let div = (r * 2 + 1) as f32;
    // horizontal
    for y in 0..h {
        for c in 0..4 {
            let mut acc = 0.0;
            for x in -r..=r {
                let xx = x.clamp(0, w - 1);
                acc += data[((y * w + xx) * 4 + c) as usize];
            }
            for x in 0..w {
                tmp[((y * w + x) * 4 + c) as usize] = acc / div;
                let add = (x + r + 1).clamp(0, w - 1);
                let sub = (x - r).clamp(0, w - 1);
                acc += data[((y * w + add) * 4 + c) as usize] - data[((y * w + sub) * 4 + c) as usize];
            }
        }
    }
    // vertical
    for x in 0..w {
        for c in 0..4 {
            let mut acc = 0.0;
            for y in -r..=r {
                let yy = y.clamp(0, h - 1);
                acc += tmp[((yy * w + x) * 4 + c) as usize];
            }
            for y in 0..h {
                data[((y * w + x) * 4 + c) as usize] = acc / div;
                let add = (y + r + 1).clamp(0, h - 1);
                let sub = (y - r).clamp(0, h - 1);
                acc += tmp[((add * w + x) * 4 + c) as usize] - tmp[((sub * w + x) * 4 + c) as usize];
            }
        }
    }
    for (d, v) in p.data_mut().iter_mut().zip(data) {
        *d = v.clamp(0.0, 255.0) as u8;
    }
}

fn tint(p: &mut Pixmap, rgba: [f32; 4]) {
    let (r, g, b) = ((rgba[0].clamp(0.0, 1.0) * 255.0) as u16, (rgba[1].clamp(0.0, 1.0) * 255.0) as u16, (rgba[2].clamp(0.0, 1.0) * 255.0) as u16);
    for px in p.data_mut().chunks_exact_mut(4) {
        let a = px[3] as u16;
        px[0] = ((r * a) / 255) as u8;
        px[1] = ((g * a) / 255) as u8;
        px[2] = ((b * a) / 255) as u8;
    }
}

/// Runs a filter that wants straight colours over a premultiplied pixmap and
/// puts the result back in tiny-skia's premultiplied form.
fn straight_pixmap(p: &mut Pixmap, f: impl FnOnce(&mut [u8], usize, usize)) {
    let w = p.width() as usize;
    let h = p.height() as usize;
    let mut data = Vec::with_capacity(w * h * 4);
    for px in p.data().chunks_exact(4) {
        let a = px[3] as u16;
        if a == 0 {
            data.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            data.extend_from_slice(&[
                ((px[0] as u16 * 255) / a).min(255) as u8,
                ((px[1] as u16 * 255) / a).min(255) as u8,
                ((px[2] as u16 * 255) / a).min(255) as u8,
                px[3],
            ]);
        }
    }
    f(&mut data, w, h);
    for (d, s) in p.data_mut().chunks_exact_mut(4).zip(data.chunks_exact(4)) {
        let a = s[3] as u16;
        d[0] = ((s[0] as u16 * a) / 255) as u8;
        d[1] = ((s[1] as u16 * a) / 255) as u8;
        d[2] = ((s[2] as u16 * a) / 255) as u8;
        d[3] = s[3];
    }
}

fn pixmap_to_sprite(p: &Pixmap) -> crate::sprite_light::Sprite {
    let mut rgba = Vec::with_capacity(p.data().len());
    for px in p.data().chunks_exact(4) {
        let a = px[3] as u16;
        if a == 0 { rgba.extend_from_slice(&[0, 0, 0, 0]); }
        else { rgba.extend_from_slice(&[((px[0] as u16 * 255) / a).min(255) as u8, ((px[1] as u16 * 255) / a).min(255) as u8, ((px[2] as u16 * 255) / a).min(255) as u8, px[3]]); }
    }
    crate::sprite_light::Sprite::from_rgba(p.width(), p.height(), rgba)
}

fn sprite_to_pixmap(s: &crate::sprite_light::Sprite) -> Option<Pixmap> {
    pixmap_from_rgba(&s.rgba, s.width, s.height)
}

fn resolve(root: &Path, path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.is_absolute() { p.to_path_buf() } else { root.join(p) }
}

impl Comp {
    /// The visual size of a layer's content before its transform.
    pub fn content_size(&self, layer: &Layer, root: &Path) -> [f32; 2] {
        match &layer.kind {
            Some(LayerKind::Solid { .. }) => [self.width as f32, self.height as f32],
            Some(LayerKind::Text { text }) => text_path(text, 1.0).map(|p| {
                let b = p.bounds();
                [b.width(), b.height()]
            }).unwrap_or([0.0, 0.0]),
            Some(LayerKind::Shape { shape }) => shape_path(&shape.kind, 1.0).map(|p| {
                let b = p.bounds();
                [b.width(), b.height()]
            }).unwrap_or([0.0, 0.0]),
            Some(LayerKind::Image { path }) => image::image_dimensions(resolve(root, path)).map(|(w, h)| [w as f32, h as f32]).unwrap_or([self.width as f32, self.height as f32]),
            Some(LayerKind::Video { .. }) => [self.width as f32, self.height as f32],
            Some(LayerKind::Audio { .. }) | None => [0.0, 0.0],
        }
    }

    /// A layer's visual box at a comp time, including scale, anchor and the
    /// axis-aligned extent of its rotation. Used by the align panel.
    pub fn layer_bounds(&self, layer: &Layer, comp_time: f64, root: &Path) -> Bounds {
        let local = layer.local(comp_time);
        let size = self.content_size(layer, root);
        let s = layer.transform.scale.at(local);
        let w = size[0] * s[0].abs() / 100.0;
        let h = size[1] * s[1].abs() / 100.0;
        let rot = layer.transform.rotation.at(local).to_radians();
        let pos = layer.transform.position.at(local);
        let ax = -layer.transform.anchor[0] * s[0] / 100.0;
        let ay = -layer.transform.anchor[1] * s[1] / 100.0;
        let cx = pos[0] + ax * rot.cos() - ay * rot.sin();
        let cy = pos[1] + ax * rot.sin() + ay * rot.cos();
        let bw = w * rot.cos().abs() + h * rot.sin().abs();
        let bh = w * rot.sin().abs() + h * rot.cos().abs();
        Bounds::new(cx, cy, bw, bh)
    }

    fn layer_transform(&self, layer: &Layer, local: f64, scale: f32) -> SkTransform {
        let pos = layer.transform.position.at(local);
        let s = layer.transform.scale.at(local);
        let rot = layer.transform.rotation.at(local);
        let anchor = layer.transform.anchor;
        let mut t = SkTransform::from_scale(scale, scale)
            .pre_concat(SkTransform::from_translate(pos[0], pos[1]))
            .pre_concat(SkTransform::from_rotate(rot))
            .pre_concat(SkTransform::from_scale(s[0] / 100.0, s[1] / 100.0));
        if anchor[0] != 0.0 || anchor[1] != 0.0 {
            t = t.pre_concat(SkTransform::from_translate(-anchor[0], -anchor[1]));
        }
        t
    }

    /// Renders one frame at `time`, at `scale` (1.0 is the comp size).
    /// When the project has a unified timeline with clips, the NLE renders
    /// it; otherwise the classic motion layers render as before.
    pub fn render(&self, root: &Path, time: f64, scale: f32, cache: &mut RenderCache) -> Option<Pixmap> {
        if let Some(edit) = &self.edit {
            if !edit.is_empty() {
                return crate::nle::render_timeline_pixmap(self, edit, root, time, scale, cache);
            }
        }
        self.render_motion_layers(root, time, scale, cache)
    }

    /// Renders only the motion layers of the composition (the source used by
    /// the `Motion` clip of the unified timeline, and by classic comps).
    pub fn render_motion_layers(&self, root: &Path, time: f64, scale: f32, cache: &mut RenderCache) -> Option<Pixmap> {
        let scale = scale.clamp(0.05, 4.0);
        let w = ((self.width as f32 * scale).round() as u32).max(1);
        let h = ((self.height as f32 * scale).round() as u32).max(1);
        let mut out = Pixmap::new(w, h)?;
        out.fill(color(self.background));
        let duration = self.duration.max(0.1);
        for layer in &self.layers {
            if !layer.enabled || !layer.active(time, duration) {
                continue;
            }
            let local = layer.local(time);
            let opacity = (layer.opacity.at(local) / 100.0).clamp(0.0, 1.0);
            if opacity <= 0.001 {
                continue;
            }
            let Some(kind) = &layer.kind else { continue };
            let t = self.layer_transform(layer, local, scale);
            let needs_layer = !layer.effects.is_empty() || layer.blend != Blend::Normal;
            if needs_layer {
                let mut lp = Pixmap::new(w, h)?;
                self.draw_content(&mut lp, kind, t, local, 1.0, cache, root)?;
                for e in &layer.effects {
                    match e {
                        Effect::Blur { radius } => blur_pixmap(&mut lp, radius * scale),
                        Effect::Glow { radius, intensity, color: c } => {
                            let mut g = lp.clone();
                            blur_pixmap(&mut g, radius * scale);
                            tint(&mut g, [c[0], c[1], c[2], 1.0]);
                            out.draw_pixmap(0, 0, g.as_ref(), &PixmapPaint { opacity: (opacity * intensity).clamp(0.0, 1.0), blend_mode: SkBlendMode::Plus, quality: FilterQuality::Bilinear }, SkTransform::identity(), None);
                        }
                        Effect::RimLight { settings } => {
                            let sprite = pixmap_to_sprite(&lp);
                            let lit = crate::sprite_light::render(&sprite, None, settings);
                            if let Some(p) = sprite_to_pixmap(&lit) { lp = p; }
                        }
                        Effect::Shadow { radius, dx, dy, color: c } => {
                            let mut s = lp.clone();
                            for px in s.data_mut().chunks_exact_mut(4) {
                                px[0] = 0; px[1] = 0; px[2] = 0;
                            }
                            blur_pixmap(&mut s, radius * scale);
                            tint(&mut s, [c[0], c[1], c[2], 1.0]);
                            out.draw_pixmap((dx * scale) as i32, (dy * scale) as i32, s.as_ref(), &PixmapPaint { opacity: (opacity * c[3]).clamp(0.0, 1.0), blend_mode: SkBlendMode::SourceOver, quality: FilterQuality::Bilinear }, SkTransform::identity(), None);
                        }
                        Effect::Halftone { settings } => {
                            straight_pixmap(&mut lp, |px, w, h| crate::halftone::halftone(px, w, h, settings, scale));
                        }
                        Effect::TornEdges { settings } => {
                            straight_pixmap(&mut lp, |px, w, h| crate::halftone::torn_edges(px, w, h, settings, scale));
                        }
                    }
                }
                out.draw_pixmap(0, 0, lp.as_ref(), &PixmapPaint { opacity, blend_mode: layer.blend.sk(), quality: FilterQuality::Bilinear }, SkTransform::identity(), None);
            } else {
                self.draw_content(&mut out, kind, t, local, opacity, cache, root)?;
            }
        }
        Some(out)
    }

    fn draw_content(&self, out: &mut Pixmap, kind: &LayerKind, t: SkTransform, local: f64, opacity: f32, cache: &mut RenderCache, root: &Path) -> Option<()> {
        match kind {
            LayerKind::Solid { color: c } => {
                let mut b = PathBuilder::new();
                let (w, h) = (self.width as f32, self.height as f32);
                b.push_rect(SkRect::from_xywh(-w / 2.0, -h / 2.0, w, h)?);
                let path = b.finish()?;
                out.fill_path(&path, &paint([c[0], c[1], c[2], 1.0], opacity), FillRule::Winding, t, None);
            }
            LayerKind::Text { text } => {
                if let Some(path) = text_path(text, 1.0) {
                    out.fill_path(&path, &paint(text.fill, opacity), FillRule::Winding, t, None);
                    if text.stroke_width > 0.0 && text.stroke[3] > 0.0 {
                        out.stroke_path(&path, &paint(text.stroke, opacity), &Stroke { width: text.stroke_width, ..Default::default() }, t, None);
                    }
                }
            }
            LayerKind::Shape { shape } => {
                if let Some(path) = shape_path(&shape.kind, 1.0) {
                    out.fill_path(&path, &paint(shape.fill, opacity), FillRule::Winding, t, None);
                    if shape.stroke_width > 0.0 && shape.stroke[3] > 0.0 {
                        out.stroke_path(&path, &paint(shape.stroke, opacity), &Stroke { width: shape.stroke_width, ..Default::default() }, t, None);
                    }
                }
            }
            LayerKind::Image { path } => {
                let abs = resolve(root, path);
                let key = abs.to_string_lossy().into_owned();
                if !cache.images.contains_key(&key) {
                    if let Some(p) = image_pixmap(&abs) {
                        cache.images.insert(key.clone(), p);
                    }
                }
                if let Some(img) = cache.images.get(&key) {
                    // centre the image on the layer origin
                    let c = SkTransform::from_translate(-(img.width() as f32) / 2.0, -(img.height() as f32) / 2.0);
                    let tt = t.pre_concat(c);
                    out.draw_pixmap(0, 0, img.as_ref(), &PixmapPaint { opacity, blend_mode: SkBlendMode::SourceOver, quality: FilterQuality::Bilinear }, tt, None);
                }
            }
            LayerKind::Video { path } => {
                let abs = resolve(root, path);
                if let Some(px) = crate::media::video_frame(&abs, local, (self.width.max(2), self.height.max(2))) {
                    if let Some(img) = pixmap_from_rgba(&px, self.width, self.height) {
                        let c = SkTransform::from_translate(-(img.width() as f32) / 2.0, -(img.height() as f32) / 2.0);
                        out.draw_pixmap(0, 0, img.as_ref(), &PixmapPaint { opacity, blend_mode: SkBlendMode::SourceOver, quality: FilterQuality::Bilinear }, t.pre_concat(c), None);
                    }
                }
            }
            LayerKind::Audio { .. } => {}
        }
        Some(())
    }

    /// Output dimensions of an export in `proxy` mode (even, at least 2).
    pub fn export_dims(&self, proxy: crate::cinema::ProxyMode) -> (u32, u32) {
        proxy.dims(self.width, self.height)
    }

    /// Renders the comp to an MP4 with ffmpeg. Blocking; call from a worker.
    pub fn export(&self, root: &Path, _rel: &str, out: &Path) -> Result<PathBuf, String> {
        self.export_scaled(root, out, 1.0, &mut |_| {})
    }

    /// Like `export`, but renders at `scale` (the proxy mode's scale, 1.0 for
    /// full size) and calls `progress` with 0..=1 after every frame.
    pub fn export_scaled(&self, root: &Path, out: &Path, scale: f32, progress: &mut dyn FnMut(f32)) -> Result<PathBuf, String> {
        self.export_scaled_with(root, out, scale, None, None, progress)
    }

    /// Export with explicit settings (codec/bitrate/resolution), an optional
    /// per-frame cache directory for resumed renders, and progress. The
    /// unified timeline uses the NLE exporter; classic comps use the direct
    /// compositor pipe with the same output settings.
    pub fn export_scaled_with(
        &self,
        root: &Path,
        out: &Path,
        scale: f32,
        settings: Option<&ExportSettings>,
        cache_dir: Option<&Path>,
        progress: &mut dyn FnMut(f32),
    ) -> Result<PathBuf, String> {
        if let Some(edit) = &self.edit {
            if !edit.is_empty() {
                let set = settings.unwrap_or(&self.export);
                return crate::nle::export_unified_mp4(self, edit, root, out, scale, Some(set), cache_dir, progress);
            }
        }
        self.export_legacy_scaled(root, out, scale, settings.unwrap_or(&self.export), progress)
    }

    fn export_legacy_scaled(
        &self,
        root: &Path,
        out: &Path,
        scale: f32,
        settings: &ExportSettings,
        progress: &mut dyn FnMut(f32),
    ) -> Result<PathBuf, String> {
        let ff = crate::board::export::ffmpeg_path().ok_or_else(|| {
            let hint = if cfg!(windows) { "winget install Gyan.FFmpeg" } else if cfg!(target_os = "macos") { "brew install ffmpeg" } else { "sudo apt install ffmpeg" };
            format!("Para exportar o filme, instale o ffmpeg ({hint}).")
        })?;
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let scale = scale.clamp(0.05, 1.0);
        let (w, h) = settings.dims(self.width, self.height, scale);
        let fps = self.fps.clamp(1.0, 120.0);
        let mut cmd = crate::util::command(&ff);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &format!("{fps:.3}"), "-i", "-"]);
        let audio = if !self.audio.is_empty() {
            let p = resolve(root, &self.audio);
            if p.is_file() { Some(p) } else { None }
        } else { None };
        if let Some(a) = &audio {
            cmd.arg("-i").arg(a);
            cmd.args(["-map", "0:v", "-map", "1:a", "-c:a", "aac", "-b:a", &format!("{}k", settings.audio_bitrate_kbps.max(32)), "-shortest"]);
        }
        for a in settings.ffmpeg_codec_args() {
            cmd.arg(a);
        }
        cmd.args(["-movflags", "+faststart"]);
        cmd.arg(out);
        cmd.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let mut stdin = child.stdin.take().ok_or("ffmpeg sem stdin")?;
        use std::io::Write as _;
        let total = (self.duration * fps).ceil().max(1.0) as u64;
        let mut cache = RenderCache::default();
        let (wu, hu) = (w as usize, h as usize);
        let mut rgba = vec![0u8; wu * hu * 4];
        let render_scale = w as f32 / self.width.max(1) as f32;
        for i in 0..total {
            let t = i as f64 / fps;
            let frame = self.render(root, t, render_scale, &mut cache).ok_or("não consegui desenhar o quadro")?;
            // tiny-skia stores premultiplied pixels; ffmpeg wants straight RGBA.
            // Copied cell by cell so an odd composition size crops to the even
            // encoder size instead of shifting rows.
            let (fw, fh) = (frame.width() as usize, frame.height() as usize);
            let src = frame.data();
            for y in 0..hu.min(fh) {
                for x in 0..wu.min(fw) {
                    let s = &src[(y * fw + x) * 4..][..4];
                    let a = s[3] as u16;
                    let d = &mut rgba[(y * wu + x) * 4..][..4];
                    if a == 0 {
                        d.copy_from_slice(&[0, 0, 0, 0]);
                    } else {
                        d.copy_from_slice(&[((s[0] as u16 * 255) / a).min(255) as u8, ((s[1] as u16 * 255) / a).min(255) as u8, ((s[2] as u16 * 255) / a).min(255) as u8, s[3]]);
                    }
                }
            }
            progress((i + 1) as f32 / total as f32);
            stdin.write_all(&rgba).map_err(|e| format!("ffmpeg fechou: {e}"))?;
        }
        drop(stdin);
        let o = child.wait_with_output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("o ffmpeg falhou").trim().to_string());
        }
        Ok(out.to_path_buf())
    }

    pub fn export_rel(rel: &str) -> String {
        rel.trim_end_matches(".comp.json")
            .trim_end_matches(".ecproj")
            .trim_end_matches(".tcinema")
            .to_string()
            + ".mp4"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_interpolam_e_seguram() {
        let mut a = Animated::new(0.0f32);
        a.set(0.0, 0.0, Interp::Linear);
        a.set(1.0, 100.0, Interp::Linear);
        assert!((a.at(0.5) - 50.0).abs() < 1e-4, "{}", a.at(0.5));
        a.keys[0].interp = Interp::Hold;
        assert_eq!(a.at(0.5), 0.0);
    }

    #[test]
    fn um_solido_vermelho_desenha() {
        let mut c = Comp::new("teste", 64, 64, 30.0, 1.0);
        c.background = [0.0, 0.0, 0.0, 1.0];
        c.add(LayerKind::Solid { color: [1.0, 0.0, 0.0] });
        let d = tempfile::tempdir().unwrap();
        let mut cache = RenderCache::default();
        let p = c.render(d.path(), 0.0, 1.0, &mut cache).unwrap();
        let px = p.pixel(32, 32).unwrap();
        assert!(px.red() > 200 && px.green() < 20, "{:?}", px);
    }

    #[test]
    fn a_escala_do_preview_nao_encolhe_a_forma_duas_vezes() {
        // A 200×100 comp rendered at 0.5 is 100×50 pixels; a 100×50 rectangle
        // centred on it should reach (40, 25), not stop at half that size.
        let mut c = Comp::new("escala", 200, 100, 30.0, 1.0);
        c.background = [0.0, 0.0, 0.0, 1.0];
        let i = c.add(LayerKind::Shape { shape: ShapeSpec { kind: ShapeKind::Rect { w: 100.0, h: 50.0, round: 0.0 }, fill: [1.0, 1.0, 1.0, 1.0], ..Default::default() } });
        c.layers[i].transform.position = Animated::new([100.0, 50.0]);
        let d = tempfile::tempdir().unwrap();
        let mut cache = RenderCache::default();
        let p = c.render(d.path(), 0.0, 0.5, &mut cache).unwrap();
        let edge = p.pixel(40, 25).unwrap();
        assert!(edge.red() > 200, "a forma deveria chegar à borda do quadro: {edge:?}");
    }

    #[test]
    fn a_halftone_effect_screens_the_layer() {
        let mut c = Comp::new("retícula", 64, 64, 30.0, 1.0);
        c.background = [1.0, 1.0, 1.0, 1.0];
        let idx = c.add(LayerKind::Solid { color: [0.5, 0.5, 0.5] });
        let l = &mut c.layers[idx];
        l.effects.push(Effect::Halftone {
            settings: crate::halftone::Halftone { pattern: crate::halftone::Pattern::Line, size: 8.0, contrast: 0.0, ink: [0.0, 0.0, 0.0, 1.0], paper: [1.0, 1.0, 1.0, 1.0] },
        });
        let d = tempfile::tempdir().unwrap();
        let mut cache = RenderCache::default();
        let p = c.render(d.path(), 0.0, 1.0, &mut cache).unwrap();
        let mut dark = 0;
        let mut light = 0;
        for y in 0..64 {
            let px = p.pixel(32, y).unwrap();
            if px.red() < 60 {
                dark += 1;
            }
            if px.red() > 200 {
                light += 1;
            }
        }
        assert!(dark > 4 && light > 4, "the screen should show ink and paper: {dark} / {light}");
    }

    #[test]
    fn o_ecproj_do_effectcraft_importa_texto_e_chaves() {
        let text = include_str!("../tests/fixtures/ease_test.ecproj");
        let c = from_ecproj(text).unwrap();
        assert_eq!(c.width, 1080);
        assert_eq!(c.height, 1920);
        assert!((c.duration - 2.0).abs() < 1e-6, "{}", c.duration);
        assert_eq!(c.layers.len(), 1);
        let l = &c.layers[0];
        match l.kind.as_ref().unwrap() {
            LayerKind::Text { text } => assert_eq!(text.text, "EASE"),
            k => panic!("esperava texto, veio {k:?}"),
        }
        assert!(l.opacity.animated());
        assert!(l.opacity.at(0.0) < 1.0);
        assert!(l.opacity.at(2.0) > 99.0);
    }

    #[test]
    fn o_ecproj_de_forma_importa_retangulo() {
        let text = include_str!("../tests/fixtures/shape_test.ecproj");
        let c = from_ecproj(text).unwrap();
        assert!(c.layers.iter().any(|l| matches!(l.kind, Some(LayerKind::Shape { .. }))));
    }

    #[test]
    fn o_ecproj_gerado_abre_no_effectcraft() {
        let cli = std::env::var_os("EFFECTCRAFT_CLI").map(std::path::PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".local/bin/effectcraft-cli")).filter(|p| p.is_file()))
            .or_else(|| Some(std::path::PathBuf::from("/Applications/EffectCraft.app/Contents/MacOS/effectcraft-cli")).filter(|p| p.is_file()));
        let Some(cli) = cli else {
            eprintln!("effectcraft-cli ausente: o teste de round-trip foi pulado");
            return;
        };
        let mut c = Comp::new("ROUND_TRIP", 320, 180, 30.0, 2.0);
        c.add(LayerKind::Text { text: TextSpec { text: "TECHNE".into(), size: 40.0, ..Default::default() } });
        c.add(LayerKind::Shape { shape: ShapeSpec { kind: ShapeKind::Rect { w: 100.0, h: 20.0, round: 0.0 }, ..Default::default() } });
        c.add(LayerKind::Solid { color: [0.1, 0.2, 0.3] });
        c.layers[0].opacity.set(0.0, 0.0, Interp::EaseInOut);
        c.layers[0].opacity.set(2.0, 100.0, Interp::EaseInOut);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("round.ecproj");
        std::fs::write(&p, serde_json::to_vec_pretty(&c.to_ecproj()).unwrap()).unwrap();
        let o = crate::util::command(&cli).args(["info", "--project"]).arg(&p).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }

    #[test]
    fn a_curva_puxada_desenha_o_overshoot() {
        let mut a = Animated::new(0.0f32);
        a.set(0.0, 0.0, Interp::EaseInOut);
        a.set(1.0, 100.0, Interp::EaseInOut);
        a.keys[0].ease = Some(EaseCurve::LINEAR);
        assert!((a.at(0.5) - 50.0).abs() < 1e-3, "{}", a.at(0.5));
        a.keys[0].ease = Some(EaseCurve::BACK_OUT);
        let peak = (0..=100).map(|i| a.at(i as f64 / 100.0)).fold(f32::MIN, f32::max);
        assert!(peak > 101.0, "a volta deveria passar da chave: {peak}");
    }

    #[test]
    fn a_resposta_estica_o_valor_depois_da_chave() {
        let mut a = Animated::new(0.0f32);
        a.set(0.0, 0.0, Interp::Linear);
        a.set(0.5, 100.0, Interp::Linear);
        a.keys[1].response = Some(Response { amount: 30.0, frequency: 2.0, decay: 4.0, duration: 1.0, mode: crate::motion::ResponseMode::Oscillate });
        let peak = (50..=120).map(|i| a.at(i as f64 / 100.0)).fold(f32::MIN, f32::max);
        assert!(peak > 104.0, "a cauda deveria passar da chave: {peak}");
        let rest = a.at(1.4);
        assert!((rest - 100.0).abs() < 0.5, "a cauda deve assentar: {rest}");
    }

    #[test]
    fn a_curva_e_a_resposta_sobrevivem_ao_arquivo() {
        let mut c = Comp::new("curvas", 1080, 1920, 30.0, 2.0);
        let i = c.add(LayerKind::Solid { color: [1.0, 0.5, 0.2] });
        c.layers[i].opacity.set(0.0, 0.0, Interp::Linear);
        c.layers[i].opacity.set(1.0, 100.0, Interp::Linear);
        c.layers[i].opacity.keys[0].ease = Some(EaseCurve::BACK_OUT);
        c.layers[i].opacity.keys[1].response = Some(Response { amount: 30.0, frequency: 3.0, decay: 4.0, duration: 0.8, mode: crate::motion::ResponseMode::Impact });
        let text = serde_json::to_string(&c).unwrap();
        let back: Comp = serde_json::from_str(&text).unwrap();
        assert_eq!(back.layers[i].opacity.keys[0].ease, Some(EaseCurve::BACK_OUT));
        assert_eq!(back.layers[i].opacity.keys[1].response, c.layers[i].opacity.keys[1].response);
    }

    #[test]
    fn a_caixa_da_camada_segue_posicao_e_escala() {
        let mut c = Comp::new("caixa", 1080, 1920, 30.0, 2.0);
        let i = c.add(LayerKind::Shape { shape: ShapeSpec { kind: ShapeKind::Rect { w: 200.0, h: 100.0, round: 0.0 }, ..Default::default() } });
        c.layers[i].transform.position = Animated::new([300.0, 400.0]);
        c.layers[i].transform.scale = Animated::new([50.0, 50.0]);
        let d = tempfile::tempdir().unwrap();
        let b = c.layer_bounds(&c.layers[i], 0.0, d.path());
        assert!((b.cx - 300.0).abs() < 1e-3 && (b.cy - 400.0).abs() < 1e-3, "{b:?}");
        assert!((b.w - 100.0).abs() < 1e-3 && (b.h - 50.0).abs() < 1e-3, "{b:?}");
    }

    #[test]
    fn exporta_um_mp4_do_compositor() {
        let Some(_) = crate::board::export::ffmpeg_path() else { return };
        let mut c = Comp::new("teste", 160, 90, 10.0, 0.6);
        c.add(LayerKind::Solid { color: [0.1, 0.2, 0.9] });
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("teste.mp4");
        c.export(d.path(), "Filmes/teste.comp.json", &out).unwrap();
        assert!(out.is_file());
        let info = crate::media::video_info(&out).unwrap();
        assert!((info.width, info.height) == (160, 90), "{info:?}");
        assert!(info.seconds > 0.3, "{info:?}");
    }
}

// ── EffectCraft export ─────────────────────────────────────────────────────

impl Comp {
    /// Writes a `.ecproj` that EffectCraft can open. The subset is the one
    /// this compositor models: text, solid, shape, image/video footage and
    /// keyframed transform/opacity. Effects are left for EffectCraft itself.
    pub fn to_ecproj(&self) -> serde_json::Value {
        use serde_json::json;
        let mut uid = 3u64;
        let mut items = serde_json::Map::new();
        let mut layers = Vec::new();
        let mut next_item = 100u64;
        let scalar = |a: &Animated<f32>| {
            let mut p = json!({ "t": "Scalar", "v": a.value });
            if !a.keys.is_empty() {
                p["keys"] = json!(a.keys.iter().map(|k| json!({
                    "time": (k.time * TICKS).round() as i64,
                    "value": { "t": "Scalar", "v": k.value },
                    "in_interp": interp_name(k.interp), "out_interp": interp_name(k.interp),
                    "in_ease": [{ "speed": 0.5, "influence": 0.75 }],
                    "out_ease": [{ "speed": 0.5, "influence": 0.75 }],
                })).collect::<Vec<_>>());
            }
            p
        };
        let vec3 = |a: &Animated<[f32; 2]>, z: f32| {
            let mut p = json!({ "t": "Vec3", "v": [a.value[0], a.value[1], z] });
            if !a.keys.is_empty() {
                p["keys"] = json!(a.keys.iter().map(|k| json!({
                    "time": (k.time * TICKS).round() as i64,
                    "value": { "t": "Vec3", "v": [k.value[0], k.value[1], z] },
                    "in_interp": interp_name(k.interp), "out_interp": interp_name(k.interp),
                    "in_ease": [{ "speed": 0.5, "influence": 0.75 }],
                    "out_ease": [{ "speed": 0.5, "influence": 0.75 }],
                })).collect::<Vec<_>>());
            }
            p
        };
        for l in &self.layers {
            let id = l.id.max(1);
            let mut children = Vec::new();
            let mut source = json!({ "type": "Shape" });
            match &l.kind {
                Some(LayerKind::Text { text }) => {
                    source = json!({ "type": "Text" });
                    let t = json!({
                        "node": "Group", "uid": uid, "match": "text", "name": "Text",
                        "kind": { "kind": "Plain" }, "enabled": true,
                        "children": [{
                            "node": "Prop", "uid": uid + 1, "match": "sourceText", "name": "Source Text",
                            "value": { "t": "Text", "v": {
                                "text": text.text, "font": "Inter",
                                "style": match text.font { FontFace::Bold => "Bold", FontFace::Italic => "Italic", FontFace::Medium => "Medium", FontFace::Regular => "Regular" },
                                "size": text.size, "fill": text.fill, "stroke": text.stroke,
                                "stroke_width": text.stroke_width, "apply_fill": true,
                                "apply_stroke": text.stroke_width > 0.0, "stroke_over_fill": true,
                                "line_join": "Miter", "tracking": text.tracking, "leading": text.line_height,
                                "justify": match text.align { TextAlign::Left => "Left", TextAlign::Right => "Right", TextAlign::Center => "Center" },
                                "baseline_shift": 0.0, "h_scale": 100.0, "v_scale": 100.0,
                                "faux_bold": false, "faux_italic": false, "all_caps": false, "small_caps": false,
                                "box_size": null, "box_pos": [0.0, 0.0], "tsume": 0.0,
                                "baseline": "Normal", "kerning": "Metrics", "ligatures": true,
                                "tate_chu_yoko": false, "vertical_roman_upright": false,
                                "indent_left": 0.0, "indent_right": 0.0, "indent_first": 0.0,
                                "space_before": 0.0, "space_after": 0.0, "direction": "Ltr",
                                "composer": "EveryLine", "hanging_punctuation": false, "vertical": false
                            } },
                            "ui": { "kind": "Text" }, "spatial": false
                        }]
                    });
                    uid += 2;
                    children.push(t);
                }
                Some(LayerKind::Solid { color }) => {
                    source = json!({ "type": "Solid", "item": next_item });
                    items.insert(next_item.to_string(), json!({ "id": next_item, "name": l.name, "label": "None", "comment": "", "parent": null,
                        "kind": { "type": "Solid", "color": color, "width": self.width, "height": self.height, "pixel_aspect": 1.0 } }));
                    next_item += 1;
                }
                Some(LayerKind::Shape { shape }) => {
                    let (kind_name, group) = match &shape.kind {
                        ShapeKind::Ellipse { w, h } => ("ellipse", json!({
                            "node": "Group", "uid": uid, "match": "ellipse", "name": "Ellipse Path 1",
                            "kind": { "kind": "Indexed" }, "enabled": true,
                            "children": [ { "node": "Prop", "uid": uid + 1, "match": "size", "name": "Size", "value": { "t": "Vec2", "v": [w, h] } } ]
                        })),
                        _ => ("rect", json!({
                            "node": "Group", "uid": uid, "match": "rect", "name": "Rectangle Path 1",
                            "kind": { "kind": "Indexed" }, "enabled": true,
                            "children": [
                                { "node": "Prop", "uid": uid + 1, "match": "size", "name": "Size", "value": { "t": "Vec2", "v": [match &shape.kind { ShapeKind::Rect { w, .. } => *w, _ => 400.0 }, match &shape.kind { ShapeKind::Rect { h, .. } => *h, _ => 200.0 }] } },
                                { "node": "Prop", "uid": uid + 2, "match": "roundness", "name": "Roundness", "value": { "t": "Scalar", "v": match &shape.kind { ShapeKind::Rect { round, .. } => *round, _ => 0.0 } } }
                            ]
                        })),
                    };
                    let _ = kind_name;
                    uid += 3;
                    let fill = json!({
                        "node": "Group", "uid": uid, "match": "fill", "name": "Fill 1", "kind": { "kind": "Indexed" }, "enabled": true,
                        "children": [
                            { "node": "Prop", "uid": uid + 1, "match": "color", "name": "Color", "value": { "t": "Color", "v": shape.fill } },
                            { "node": "Prop", "uid": uid + 2, "match": "opacity", "name": "Opacity", "value": { "t": "Scalar", "v": 100.0 } }
                        ]
                    });
                    uid += 3;
                    let st = json!({
                        "node": "Group", "uid": uid, "match": "transform", "name": "Transform", "kind": { "kind": "Plain" }, "enabled": true,
                        "children": [
                            { "node": "Prop", "uid": uid + 1, "match": "anchor", "name": "Anchor Point", "value": { "t": "Vec2", "v": [0.0, 0.0] } },
                            { "node": "Prop", "uid": uid + 2, "match": "position", "name": "Position", "value": { "t": "Vec2", "v": [0.0, 0.0] } },
                            { "node": "Prop", "uid": uid + 3, "match": "scale", "name": "Scale", "value": { "t": "Vec2", "v": [100.0, 100.0] } },
                            { "node": "Prop", "uid": uid + 4, "match": "rotation", "name": "Rotation", "value": { "t": "Scalar", "v": 0.0 } },
                            { "node": "Prop", "uid": uid + 5, "match": "opacity", "name": "Opacity", "value": { "t": "Scalar", "v": 100.0 } }
                        ]
                    });
                    uid += 6;
                    children.push(json!({
                        "node": "Group", "uid": uid, "match": "contents", "name": "Contents", "kind": { "kind": "Plain" }, "enabled": true,
                        "children": [{ "node": "Group", "uid": uid + 1, "match": "group", "name": "Group 1", "kind": { "kind": "Indexed" }, "enabled": true,
                            "children": [group, fill, st] }]
                    }));
                    uid += 2;
                }
                Some(LayerKind::Image { path }) | Some(LayerKind::Video { path }) => {
                    let video = matches!(l.kind, Some(LayerKind::Video { .. }));
                    source = json!({ "type": "Footage", "item": next_item });
                    items.insert(next_item.to_string(), json!({ "id": next_item, "name": l.name, "label": "None", "comment": "", "parent": null,
                        "kind": { "type": "Footage", "path": path, "kind": if video { "Video" } else { "Still" },
                            "width": self.width, "height": self.height, "pixel_aspect": 1.0,
                            "frame_rate": { "num": self.fps.round().max(1.0) as u32, "den": 1 },
                            "native_rate": null, "duration": (self.duration * TICKS).round() as i64,
                            "has_video": true, "has_audio": false, "alpha": "Ignore", "premul_color": [0.0, 0.0, 0.0],
                            "loop_count": 1, "codec": "", "missing": false } }));
                    next_item += 1;
                }
                Some(LayerKind::Audio { .. }) | None => {}
            }
            let transform = json!({
                "node": "Group", "uid": uid, "match": "transform", "name": "Transform", "kind": { "kind": "Plain" }, "enabled": true,
                "children": [
                    { "node": "Prop", "uid": uid + 1, "match": "anchor", "name": "Anchor Point", "value": { "t": "Vec3", "v": [l.transform.anchor[0], l.transform.anchor[1], 0.0] } },
                    { "node": "Prop", "uid": uid + 2, "match": "position", "name": "Position", "value": vec3(&l.transform.position, 0.0) },
                    { "node": "Prop", "uid": uid + 3, "match": "scale", "name": "Scale", "value": vec3(&l.transform.scale, 100.0) },
                    { "node": "Prop", "uid": uid + 4, "match": "rotation", "name": "Rotation", "value": scalar(&l.transform.rotation) },
                    { "node": "Prop", "uid": uid + 5, "match": "opacity", "name": "Opacity", "value": scalar(&l.opacity) }
                ]
            });
            uid += 6;
            children.push(transform);
            let props = json!({
                "node": "Group", "uid": uid, "match": "layer", "name": l.name, "kind": { "kind": "Plain" }, "enabled": true,
                "children": children
            });
            uid += 1;
            layers.push(json!({
                "id": id, "name": l.name, "source": source, "label": "Blue", "comment": "",
                "start_time": (l.start * TICKS).round() as i64,
                "in_point": (l.in_point * TICKS).round() as i64,
                "out_point": ((if l.out_point > 0.0 { l.out_point } else { self.duration - l.start }) * TICKS).round() as i64,
                "stretch": 100.0,
                "switches": { "video": l.enabled, "audio": false, "solo": false, "locked": false, "shy": false, "collapse": false,
                    "quality": "Best", "sampling": "Bilinear", "effects": true, "frame_blend": "Off", "motion_blur": false,
                    "adjustment": false, "three_d": false, "guide": false },
                "blend_mode": match l.blend { Blend::Add => "Add", Blend::Screen => "Screen", Blend::Multiply => "Multiply", Blend::Overlay => "Overlay", Blend::Normal => "Normal" },
                "preserve_transparency": false, "track_matte": null, "parent": null, "markers": [], "auto_orient": "Off",
                "props": props
            }));
        }
        let comp = json!({
            "id": 1, "name": self.name, "label": "None", "comment": "", "parent": null,
            "kind": {
                "type": "Comp", "width": self.width, "height": self.height, "pixel_aspect": 1.0,
                "frame_rate": { "num": self.fps.round().max(1.0) as u32, "den": 1 },
                "duration": (self.duration * TICKS).round() as i64, "display_start": 0,
                "background": [self.background[0], self.background[1], self.background[2]],
                "work_area": [0, (self.duration * TICKS).round() as i64],
                "markers": [], "shutter_angle": 180.0, "shutter_phase": -90.0,
                "motion_blur_samples": 16, "motion_blur_adaptive_limit": 128,
                "renderer": "Classic3D", "hide_shy": false, "enable_motion_blur": true,
                "enable_frame_blending": true, "draft_3d": false, "preserve_frame_rate": false,
                "preserve_resolution": false, "poster_time": 0,
                "global_light": {
                    "angle": { "uid": 0, "match": "globalLightAngle", "name": "Global Light Angle", "value": { "t": "Scalar", "v": 120.0 }, "ui": { "kind": "Angle" }, "spatial": false },
                    "altitude": { "uid": 0, "match": "globalLightAltitude", "name": "Global Light Altitude", "value": { "t": "Scalar", "v": 30.0 }, "ui": { "kind": "Angle" }, "spatial": false }
                },
                "layers": layers
            }
        });
        items.insert("1".into(), comp);
        json!({
            "savedBy": "0.26.0", "activeComp": 1, "openComps": [1], "schema": 2,
            "settings": {
                "bit_depth": "Bpc8", "linearize": false, "working_space": null, "blend_linear": false,
                "time_display": "Timecode", "frame_start": 0, "audio_sample_rate": 48000,
                "gpu_acceleration": true, "color_engine": "Adobe", "hdr": "Clip", "output_space": null, "working_gamma": 2.2
            },
            "items": items, "next_id": next_item.max(uid) + 1
        })
    }
}

fn interp_name(i: Interp) -> &'static str {
    match i {
        Interp::Hold => "Hold",
        Interp::Linear => "Linear",
        _ => "Bezier",
    }
}
