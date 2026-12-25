//! Object animation: transform keyframes on a time axis.
//!
//! The keyframe engine lives in the shared [`crate::anim`] module now. This
//! module keeps the `.tmodel` vocabulary (`AnimTrack`, `Keyframe`, `Interp`)
//! as re-exports so existing model files and callers keep working, and adds
//! the transform-specific [`Keyframe`] wrapper around the shared easing rules.
//!
//! Every object owns one [`AnimTrack`]: a list of keys sorted by time, each
//! holding the full transform (location, Euler rotation in degrees, scale)
//! plus the interpolation used from that key to the next one:
//!
//! - **linear**   — straight lerp;
//! - **ease**     — smoothstep, zero velocity at both keys;
//! - **constant** — hold the value until the next key (a step);
//! - **bezier**   — cubic curve shaped by the key's `ease` handles.
//!
//! [`AnimTrack::evaluate`] clamps outside the keyed range (first key before,
//! last key after), which is what a timeline playhead wants when it runs past
//! the last key.

use super::scene::Transform;
use crate::anim::{interpolate_progress, AnimValue, Track, TrackKey};
pub use crate::anim::{ease, Interp};
use crate::motion::EaseCurve;
use motor::math::{v3, V3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub time: f32,
    pub location: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
    #[serde(default)]
    pub interp: Interp,
    /// Outgoing Bezier handles (normalized cubic curve control points) for
    /// `Interp::Bezier`; absent on older files and non-Bezier keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<EaseCurve>,
}

#[derive(Clone, Debug, PartialEq)]
struct TransformValue(Transform);

impl AnimValue for TransformValue {
    fn lerp(self, other: Self, t: f32) -> Self {
        TransformValue(lerp_transform(&self.0, &other.0, t))
    }
}

impl Keyframe {
    pub fn from_transform(time: f32, t: &Transform, interp: Interp) -> Keyframe {
        Keyframe {
            time,
            location: t.location.to_arr(),
            rotation: t.rotation.to_arr(),
            scale: t.scale.to_arr(),
            interp,
            ease: if interp == Interp::Bezier {
                Some(EaseCurve::EASE_IN_OUT)
            } else {
                None
            },
        }
    }

    pub fn with_ease(time: f32, t: &Transform, ease: EaseCurve) -> Keyframe {
        Keyframe {
            time,
            location: t.location.to_arr(),
            rotation: t.rotation.to_arr(),
            scale: t.scale.to_arr(),
            interp: Interp::Bezier,
            ease: Some(ease),
        }
    }

    pub fn transform(&self) -> Transform {
        Transform {
            location: v3(self.location[0], self.location[1], self.location[2]),
            rotation: v3(self.rotation[0], self.rotation[1], self.rotation[2]),
            scale: v3(self.scale[0], self.scale[1], self.scale[2]),
        }
    }

    #[allow(dead_code)]
    fn to_generic(&self) -> TrackKey<TransformValue> {
        TrackKey {
            time: self.time,
            value: TransformValue(self.transform()),
            interp: self.interp,
            ease: self.ease.clone(),
        }
    }
}

pub fn lerp_transform(a: &Transform, b: &Transform, t: f32) -> Transform {
    Transform {
        location: a.location.lerp(b.location, t),
        rotation: a.rotation.lerp(b.rotation, t),
        scale: a.scale.lerp(b.scale, t),
    }
}

fn lerp_v(a: [f32; 3], b: [f32; 3], t: f32) -> V3 {
    v3(
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    )
}

/// The keyframes of one object, ordered by time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimTrack {
    pub keys: Vec<Keyframe>,
}

impl AnimTrack {
    pub fn new() -> AnimTrack {
        AnimTrack::default()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Time of the last key (0 when empty).
    pub fn duration(&self) -> f32 {
        self.keys.last().map(|k| k.time).unwrap_or(0.0)
    }

    /// Inserts a key, replacing any key already at that time (within 1 ms)
    /// and keeping the list sorted. Returns true when it replaced a key.
    pub fn insert(&mut self, key: Keyframe) -> bool {
        let key = Keyframe {
            time: key.time.max(0.0),
            ..key
        };
        if let Some(existing) = self
            .keys
            .iter_mut()
            .find(|k| (k.time - key.time).abs() < 1e-3)
        {
            *existing = key;
            return true;
        }
        self.keys.push(key);
        self.keys.sort_by(|a, b| {
            a.time
                .partial_cmp(&b.time)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        false
    }

    pub fn remove_at(&mut self, time: f32) -> bool {
        let before = self.keys.len();
        self.keys.retain(|k| (k.time - time).abs() >= 1e-3);
        self.keys.len() != before
    }

    pub fn key_at(&self, time: f32) -> Option<&Keyframe> {
        self.keys.iter().find(|k| (k.time - time).abs() < 1e-3)
    }

    pub fn key_at_mut(&mut self, time: f32) -> Option<&mut Keyframe> {
        self.keys.iter_mut().find(|k| (k.time - time).abs() < 1e-3)
    }

    /// Changes the interpolation leaving the key at `time`.
    pub fn set_interp_at(&mut self, time: f32, interp: Interp) -> bool {
        let Some(k) = self.key_at_mut(time) else { return false };
        k.interp = interp;
        if interp == Interp::Bezier && k.ease.is_none() {
            k.ease = Some(EaseCurve::EASE_IN_OUT);
        } else if interp != Interp::Bezier {
            k.ease = None;
        }
        true
    }

    /// Sets the outgoing Bezier handles (x1,y1,x2,y2 normalized to the
    /// segment) of the key at `time`, promoting it to `Interp::Bezier`.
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

    /// Copies the track into the generic shared channel form.
    #[allow(dead_code)]
    fn to_track(&self) -> Track<TransformValue> {
        Track { keys: self.keys.iter().map(Keyframe::to_generic).collect() }
    }

    /// Evaluates the track at `time` (seconds). `None` only when there are no
    /// keys; before the first key and after the last one the value is clamped.
    pub fn evaluate(&self, time: f32) -> Option<Transform> {
        let first = self.keys.first()?;
        let last = self.keys.last()?;
        if self.keys.len() == 1 || time <= first.time {
            return Some(first.transform());
        }
        if time >= last.time {
            return Some(last.transform());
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
        Some(Transform {
            location: lerp_v(a.location, b.location, t),
            rotation: lerp_v(a.rotation, b.rotation, t),
            scale: lerp_v(a.scale, b.scale, t),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tf(loc: [f32; 3], rot: [f32; 3], scl: [f32; 3]) -> Transform {
        Transform {
            location: v3(loc[0], loc[1], loc[2]),
            rotation: v3(rot[0], rot[1], rot[2]),
            scale: v3(scl[0], scl[1], scl[2]),
        }
    }

    fn track_with(interp: Interp) -> AnimTrack {
        let mut tr = AnimTrack::new();
        tr.insert(Keyframe::from_transform(
            0.0,
            &tf([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
            interp,
        ));
        tr.insert(Keyframe::from_transform(
            2.0,
            &tf([4.0, 2.0, -2.0], [0.0, 0.0, 90.0], [2.0, 2.0, 2.0]),
            interp,
        ));
        tr
    }

    #[test]
    fn linear_interpola_posicao_rotacao_e_escala_no_meio() {
        let tr = track_with(Interp::Linear);
        let mid = tr.evaluate(1.0).unwrap();
        assert!((mid.location.x - 2.0).abs() < 1e-4);
        assert!((mid.location.y - 1.0).abs() < 1e-4);
        assert!((mid.location.z + 1.0).abs() < 1e-4);
        assert!((mid.rotation.z - 45.0).abs() < 1e-4);
        assert!((mid.scale.x - 1.5).abs() < 1e-4);
        let q = tr.evaluate(0.5).unwrap();
        assert!(
            (q.location.x - 1.0).abs() < 1e-4,
            "a quarter of the way is a quarter of the distance"
        );
        assert!((q.rotation.z - 22.5).abs() < 1e-4);
    }

    #[test]
    fn ease_desacelera_nas_pontas_e_fica_atras_do_linear_no_comeco() {
        let tr = track_with(Interp::Ease);
        let q = tr.evaluate(0.5).unwrap(); // t = 0.25 -> smoothstep = 0.15625
        assert!(
            (q.location.x - 4.0 * 0.15625).abs() < 1e-4,
            "{:?}",
            q.location
        );
        assert!(
            q.location.x < 1.0,
            "ease leaves the first key slower than linear"
        );
        let mid = tr.evaluate(1.0).unwrap();
        assert!(
            (mid.location.x - 2.0).abs() < 1e-4,
            "the midpoint is symmetric"
        );
        let late = tr.evaluate(1.5).unwrap(); // t = 0.75 -> 0.84375
        assert!(
            (late.location.x - 4.0 * 0.84375).abs() < 1e-4,
            "{:?}",
            late.location
        );
        assert!(late.location.x > 3.0, "and arrives gently");
    }

    #[test]
    fn constante_segura_o_valor_ate_a_proxima_chave() {
        let tr = track_with(Interp::Constant);
        for t in [0.0, 0.5, 1.99] {
            let v = tr.evaluate(t).unwrap();
            assert!(v.location.x.abs() < 1e-5, "t={t}: {:?}", v.location);
        }
        let end = tr.evaluate(2.0).unwrap();
        assert!((end.location.x - 4.0).abs() < 1e-5);
    }

    #[test]
    fn fora_do_intervalo_as_chaves_das_pontas_seguram_o_valor() {
        let tr = track_with(Interp::Linear);
        assert_eq!(tr.evaluate(-3.0).unwrap().location, v3(0.0, 0.0, 0.0));
        assert_eq!(tr.evaluate(10.0).unwrap().location, v3(4.0, 2.0, -2.0));
        assert!(
            AnimTrack::new().evaluate(1.0).is_none(),
            "sem chaves não há animação"
        );
    }

    #[test]
    fn tres_chaves_trocam_de_segmento_no_tempo_certo() {
        let mut tr = AnimTrack::new();
        tr.insert(Keyframe::from_transform(
            2.0,
            &tf([4.0, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            Interp::Linear,
        ));
        tr.insert(Keyframe::from_transform(
            0.0,
            &tf([0.0, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            Interp::Linear,
        ));
        tr.insert(Keyframe::from_transform(
            1.0,
            &tf([1.0, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            Interp::Linear,
        ));
        assert_eq!(
            tr.keys.iter().map(|k| k.time).collect::<Vec<_>>(),
            vec![0.0, 1.0, 2.0]
        );
        // 0 -> 1 rises 0..1, then 0 -> 1 rises 1..4 (faster)
        let a = tr.evaluate(0.5).unwrap();
        let b = tr.evaluate(1.5).unwrap();
        assert!((a.location.x - 0.5).abs() < 1e-4);
        assert!((b.location.x - 2.5).abs() < 1e-4);
        assert!((tr.duration() - 2.0).abs() < 1e-5);
    }

    #[test]
    fn inserir_no_mesmo_tempo_substitui_e_remover_tira_a_chave() {
        let mut tr = track_with(Interp::Linear);
        assert!(!tr.insert(Keyframe::from_transform(
            1.0,
            &tf([1.0, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            Interp::Ease
        )));
        assert_eq!(tr.len(), 3);
        assert_eq!(tr.keys[1].time, 1.0);
        assert_eq!(tr.keys[1].interp, Interp::Ease);
        assert!(tr.insert(Keyframe::from_transform(
            1.0,
            &tf([9.0, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            Interp::Constant
        )));
        assert_eq!(tr.len(), 3);
        assert!(tr.key_at(1.0).is_some());
        assert!(tr.remove_at(1.0));
        assert!(tr.key_at(1.0).is_none());
        assert!(!tr.remove_at(1.0));
        assert_eq!(tr.len(), 2);
    }

    #[test]
    fn trilha_ida_e_volta_em_json() {
        let tr = track_with(Interp::Ease);
        let json = serde_json::to_string(&tr).unwrap();
        let back: AnimTrack = serde_json::from_str(&json).unwrap();
        assert_eq!(tr, back);
        // the interpolation defaults to linear when the field is absent
        let minimal =
            r#"{"keys":[{"time":0.0,"location":[0,0,0],"rotation":[0,0,0],"scale":[1,1,1]}]}"#;
        let parsed: AnimTrack = serde_json::from_str(minimal).unwrap();
        assert_eq!(parsed.keys[0].interp, Interp::Linear);
        assert!(parsed.keys[0].ease.is_none());
    }

    #[test]
    fn bezier_com_alcas_entra_e_sobrevive_ao_json() {
        let mut tr = track_with(Interp::Linear);
        // 0 -> 2 advances 0..4; pull handles up to anticipate
        assert!(tr.set_bezier_at(0.0, 0.1, 0.9, 0.2, 1.0));
        assert_eq!(tr.key_at(0.0).unwrap().interp, Interp::Bezier);
        let mid = tr.evaluate(1.0).unwrap();
        assert!(mid.location.x > 2.6, "alça adianta o meio: {:?}", mid.location);
        let json = serde_json::to_string(&tr).unwrap();
        let back: AnimTrack = serde_json::from_str(&json).unwrap();
        assert_eq!(back, tr);
        // generic track conversion yields the same evaluation
        let generic = tr.to_track();
        assert!((generic.evaluate(1.0).unwrap().0.location.x - mid.location.x).abs() < 1e-4);
    }
}
