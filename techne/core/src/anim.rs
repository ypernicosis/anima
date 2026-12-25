//! Shared animation engine: keyframe tracks over time, with linear, smooth
//! (smoothstep), constant (hold) and Bezier interpolation.
//!
//! This module is the single home of the key maths. The 3D modeler
//! (`model::anim`) re-exports it so `.tmodel` files keep their exact shape,
//! and the cinema's 3D stage, camera and light tracks (`anim3d`) use the
//! generic [`Track`] on top of the same interpolation rules.
//!
//! A keyframe may carry an explicit [`EaseCurve`] (a cubic Bezier with two
//! handles, from `motion`). When present with `Interp::Bezier`, its curve
//! shapes the segment leaving that key; `Interp::Ease` keeps the historical
//! smoothstep so old files do not move. Outside the keyed range the track
//! clamps to the first/last key (the behavior a playhead wants).

use crate::motion::EaseCurve;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interp {
    #[default]
    Linear,
    Ease,
    Constant,
    /// Cubic Bezier shaped by the key's `ease` handles (falls back to an
    /// ease-in-out curve when no explicit handles were set).
    Bezier,
}

impl Interp {
    pub const ALL: [Interp; 4] = [Interp::Linear, Interp::Ease, Interp::Constant, Interp::Bezier];

    pub fn label(self) -> &'static str {
        match self {
            Interp::Linear => "linear",
            Interp::Ease => "suave",
            Interp::Constant => "constante",
            Interp::Bezier => "bézier",
        }
    }
}

/// Smoothstep: `3t² - 2t³`, zero slope at 0 and 1.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Maps raw segment progress (0..1) through the key's interpolation.
/// `ease` is only consulted for `Interp::Bezier`.
pub fn interpolate_progress(interp: Interp, curve: Option<&EaseCurve>, raw: f32) -> f32 {
    let t = raw.clamp(0.0, 1.0);
    match interp {
        Interp::Linear => t,
        Interp::Ease => ease(t),
        Interp::Constant => 0.0,
        Interp::Bezier => curve.map(|c| c.eval(t)).unwrap_or_else(|| EaseCurve::EASE_IN_OUT.eval(t)),
    }
}

/// A value that can live on an animation track.
pub trait AnimValue: Clone + PartialEq {
    fn lerp(self, other: Self, t: f32) -> Self;
}

impl AnimValue for f32 {
    fn lerp(self, other: Self, t: f32) -> Self {
        self + (other - self) * t
    }
}

impl AnimValue for [f32; 2] {
    fn lerp(self, other: Self, t: f32) -> Self {
        [self[0] + (other[0] - self[0]) * t, self[1] + (other[1] - self[1]) * t]
    }
}

impl AnimValue for [f32; 3] {
    fn lerp(self, other: Self, t: f32) -> Self {
        [
            self[0] + (other[0] - self[0]) * t,
            self[1] + (other[1] - self[1]) * t,
            self[2] + (other[2] - self[2]) * t,
        ]
    }
}

impl AnimValue for [f32; 4] {
    fn lerp(self, other: Self, t: f32) -> Self {
        [
            self[0] + (other[0] - self[0]) * t,
            self[1] + (other[1] - self[1]) * t,
            self[2] + (other[2] - self[2]) * t,
            self[3] + (other[3] - self[3]) * t,
        ]
    }
}

/// One key of a generic channel track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackKey<T> {
    pub time: f32,
    pub value: T,
    #[serde(default)]
    pub interp: Interp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<EaseCurve>,
}

impl<T: Clone> TrackKey<T> {
    pub fn new(time: f32, value: T, interp: Interp) -> TrackKey<T> {
        TrackKey { time, value, interp, ease: None }
    }
}

/// A sorted list of keys for any scalar or vector channel (camera focal
/// length, light intensity/color, object location, etc.).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track<T> {
    pub keys: Vec<TrackKey<T>>,
}

impl<T> Default for Track<T> {
    fn default() -> Self {
        Track { keys: Vec::new() }
    }
}

impl<T: AnimValue> Track<T> {
    pub fn new() -> Track<T> {
        Track::default()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn duration(&self) -> f32 {
        self.keys.last().map(|k| k.time).unwrap_or(0.0)
    }

    /// Inserts a key, replacing one already at the same time (within 1 ms).
    /// Returns true when it replaced an existing key.
    pub fn insert(&mut self, key: TrackKey<T>) -> bool {
        let key = TrackKey { time: key.time.max(0.0), ..key };
        if let Some(existing) = self.keys.iter_mut().find(|k| (k.time - key.time).abs() < 1e-3) {
            *existing = key;
            return true;
        }
        self.keys.push(key);
        self.sort();
        false
    }

    pub fn sort(&mut self) {
        self.keys.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    }

    pub fn remove_at(&mut self, time: f32) -> bool {
        let before = self.keys.len();
        self.keys.retain(|k| (k.time - time).abs() >= 1e-3);
        before != self.keys.len()
    }

    pub fn key_at(&self, time: f32) -> Option<&TrackKey<T>> {
        self.keys.iter().find(|k| (k.time - time).abs() < 1e-3)
    }

    pub fn key_at_mut(&mut self, time: f32) -> Option<&mut TrackKey<T>> {
        self.keys.iter_mut().find(|k| (k.time - time).abs() < 1e-3)
    }

    /// Sets the interpolation of the key at `time`; returns false when absent.
    pub fn set_interp_at(&mut self, time: f32, interp: Interp) -> bool {
        let Some(k) = self.key_at_mut(time) else { return false };
        k.interp = interp;
        if interp != Interp::Bezier {
            k.ease = None;
        } else if k.ease.is_none() {
            k.ease = Some(EaseCurve::EASE_IN_OUT);
        }
        true
    }

    /// Sets the outgoing Bezier handles of the key at `time` (normalized
    /// cubic curve control points). Promotes the key to `Interp::Bezier`.
    pub fn set_bezier_at(&mut self, time: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> bool {
        let Some(k) = self.key_at_mut(time) else { return false };
        k.interp = Interp::Bezier;
        k.ease = Some(EaseCurve::Bezier {
            x1: x1.clamp(0.0, 1.0),
            y1,
            x2: x2.clamp(0.0, 1.0),
            y2,
        });
        true
    }

    /// Evaluates the track at `time` (seconds). `None` only when empty.
    pub fn evaluate(&self, time: f32) -> Option<T> {
        let first = self.keys.first()?;
        let last = self.keys.last()?;
        if self.keys.len() == 1 || time <= first.time {
            return Some(first.value.clone());
        }
        if time >= last.time {
            return Some(last.value.clone());
        }
        let mut i = 0;
        while i + 1 < self.keys.len() && self.keys[i + 1].time <= time {
            i += 1;
        }
        let a = &self.keys[i];
        let b = &self.keys[(i + 1).min(self.keys.len() - 1)];
        let span = (b.time - a.time).max(1e-6);
        let raw = ((time - a.time) / span).clamp(0.0, 1.0);
        let t = interpolate_progress(a.interp, a.ease.as_ref(), raw);
        Some(a.value.clone().lerp(b.value.clone(), t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_track_interpola_e_arredonda_as_pontas() {
        let mut tr: Track<[f32; 3]> = Track::new();
        tr.insert(TrackKey::new(0.0, [0.0, 0.0, 0.0], Interp::Linear));
        tr.insert(TrackKey::new(2.0, [4.0, 2.0, -2.0], Interp::Linear));
        assert_eq!(tr.evaluate(-1.0), Some([0.0, 0.0, 0.0]));
        assert_eq!(tr.evaluate(5.0), Some([4.0, 2.0, -2.0]));
        let mid = tr.evaluate(1.0).unwrap();
        assert!((mid[0] - 2.0).abs() < 1e-5 && (mid[2] + 1.0).abs() < 1e-5);
        assert_eq!(Track::<f32>::new().evaluate(0.0), None);
    }

    #[test]
    fn interpolacao_suave_constante_e_bezier() {
        assert!((interpolate_progress(Interp::Ease, None, 0.25) - 0.15625).abs() < 1e-6);
        assert_eq!(interpolate_progress(Interp::Constant, None, 0.9), 0.0);
        let c = EaseCurve::BACK_OUT;
        let v = interpolate_progress(Interp::Bezier, Some(&c), 0.7);
        assert!((v - c.eval(0.7)).abs() < 1e-6);
        // no explicit curve: ease-in-out fallback
        let fb = interpolate_progress(Interp::Bezier, None, 0.5);
        assert!((fb - 0.5).abs() < 1e-5);
    }

    #[test]
    fn alcas_bezier_definem_a_curva_da_chave() {
        let mut tr: Track<f32> = Track::new();
        tr.insert(TrackKey::new(0.0, 0.0, Interp::Linear));
        tr.insert(TrackKey::new(2.0, 100.0, Interp::Linear));
        // pull the first key's handles up -> value runs ahead of linear
        assert!(tr.set_bezier_at(0.0, 0.1, 0.9, 0.2, 1.0));
        let k = tr.key_at(0.0).unwrap();
        assert_eq!(k.interp, Interp::Bezier);
        assert!(matches!(k.ease, Some(EaseCurve::Bezier { .. })));
        let v = tr.evaluate(1.0).unwrap();
        assert!(v > 60.0, "a alça adianta a curva: {v}");
        // replacing back to linear drops the handles
        tr.set_interp_at(0.0, Interp::Linear);
        assert!(tr.key_at(0.0).unwrap().ease.is_none());
        assert!((tr.evaluate(1.0).unwrap() - 50.0).abs() < 1e-4);
        // serialization round-trip keeps the handles
        tr.set_bezier_at(0.0, 0.25, 0.9, 0.75, 0.1);
        let back: Track<f32> = serde_json::from_str(&serde_json::to_string(&tr).unwrap()).unwrap();
        assert_eq!(back, tr);
    }

    #[test]
    fn chaves_ordenadas_substituem_no_mesmo_tempo() {
        let mut tr: Track<f32> = Track::new();
        assert!(!tr.insert(TrackKey::new(2.0, 20.0, Interp::Linear)));
        assert!(!tr.insert(TrackKey::new(0.0, 0.0, Interp::Linear)));
        assert!(tr.insert(TrackKey::new(0.0, 5.0, Interp::Ease)));
        assert_eq!(tr.len(), 2);
        assert_eq!(tr.keys[0].value, 5.0);
        assert_eq!(tr.keys[0].interp, Interp::Ease);
        assert!(tr.remove_at(0.0));
        assert_eq!(tr.len(), 1);
    }
}
