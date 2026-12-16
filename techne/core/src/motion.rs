//! The motion maths of the cinema: easing curves, the linked response tail
//! and the alignment of layers.
//!
//! The vocabulary comes from EDITKIT's EaseIt and AlignIt — a cubic bezier
//! the user can pull, the named presets around it, and the elastic response
//! that carries the arrival velocity of a key past the key itself. Everything
//! here is pure and testable; `compositor` applies it to keys and layers.

use serde::{Deserialize, Serialize};

/// One easing curve. Bezier covers the pullable presets; elastic and bounce
/// are analytic because no cubic bezier oscillates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EaseCurve {
    Bezier { x1: f32, y1: f32, x2: f32, y2: f32 },
    ElasticIn,
    ElasticOut,
    ElasticInOut,
    BounceIn,
    BounceOut,
    BounceInOut,
}

impl Default for EaseCurve {
    fn default() -> Self {
        EaseCurve::EASE_IN_OUT
    }
}

impl EaseCurve {
    pub const LINEAR: EaseCurve = EaseCurve::Bezier { x1: 0.0, y1: 0.0, x2: 1.0, y2: 1.0 };
    pub const EASE: EaseCurve = EaseCurve::Bezier { x1: 0.25, y1: 0.1, x2: 0.25, y2: 1.0 };
    pub const EASE_IN: EaseCurve = EaseCurve::Bezier { x1: 0.42, y1: 0.0, x2: 1.0, y2: 1.0 };
    pub const EASE_OUT: EaseCurve = EaseCurve::Bezier { x1: 0.0, y1: 0.0, x2: 0.58, y2: 1.0 };
    pub const EASE_IN_OUT: EaseCurve = EaseCurve::Bezier { x1: 0.42, y1: 0.0, x2: 0.58, y2: 1.0 };
    pub const QUAD_IN_OUT: EaseCurve = EaseCurve::Bezier { x1: 0.45, y1: 0.0, x2: 0.55, y2: 1.0 };
    pub const CUBIC_IN_OUT: EaseCurve = EaseCurve::Bezier { x1: 0.65, y1: 0.0, x2: 0.35, y2: 1.0 };
    pub const EXPO_IN_OUT: EaseCurve = EaseCurve::Bezier { x1: 0.87, y1: 0.0, x2: 0.13, y2: 1.0 };
    pub const CIRC_IN_OUT: EaseCurve = EaseCurve::Bezier { x1: 0.85, y1: 0.0, x2: 0.15, y2: 1.0 };
    /// Back Out: the curve passes 1 and returns — a small overshoot.
    pub const BACK_OUT: EaseCurve = EaseCurve::Bezier { x1: 0.34, y1: 1.56, x2: 0.64, y2: 1.0 };
    pub const BACK_IN_OUT: EaseCurve = EaseCurve::Bezier { x1: 0.68, y1: -0.6, x2: 0.32, y2: 1.6 };

    pub fn is_bezier(&self) -> bool {
        matches!(self, EaseCurve::Bezier { .. })
    }

    pub fn bezier(&self) -> Option<[f32; 4]> {
        match *self {
            EaseCurve::Bezier { x1, y1, x2, y2 } => Some([x1, y1, x2, y2]),
            _ => None,
        }
    }

    /// The curve's value at `t` (0..1). May leave 0..1 for the overshooting
    /// presets, which is the point: an overshoot is a value beyond the key.
    pub fn eval(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match *self {
            EaseCurve::Bezier { x1, y1, x2, y2 } => {
                if t <= 0.0 {
                    return 0.0;
                }
                if t >= 1.0 {
                    return 1.0;
                }
                let u = solve_bezier_x(x1, x2, t);
                bezier(0.0, y1, y2, 1.0, u)
            }
            EaseCurve::ElasticIn => {
                if t <= 0.0 || t >= 1.0 {
                    return t;
                }
                let p = 0.3;
                let s = p / 4.0;
                -((2.0_f32).powf(10.0 * (t - 1.0)) * ((t - 1.0 - s) * std::f32::consts::TAU / p).sin())
            }
            EaseCurve::ElasticOut => {
                if t <= 0.0 || t >= 1.0 {
                    return t;
                }
                let p = 0.3;
                let s = p / 4.0;
                (2.0_f32).powf(-10.0 * t) * ((t - s) * std::f32::consts::TAU / p).sin() + 1.0
            }
            EaseCurve::ElasticInOut => {
                if t <= 0.0 || t >= 1.0 {
                    return t;
                }
                let p = 0.45;
                let s = p / 4.0;
                let t = t * 2.0;
                if t < 1.0 {
                    -0.5 * ((2.0_f32).powf(10.0 * (t - 1.0)) * ((t - 1.0 - s) * std::f32::consts::TAU / p).sin())
                } else {
                    (2.0_f32).powf(-10.0 * (t - 1.0)) * ((t - 1.0 - s) * std::f32::consts::TAU / p).sin() * 0.5 + 1.0
                }
            }
            EaseCurve::BounceIn => 1.0 - bounce_out(1.0 - t),
            EaseCurve::BounceOut => bounce_out(t),
            EaseCurve::BounceInOut => {
                if t < 0.5 {
                    (1.0 - bounce_out(1.0 - 2.0 * t)) / 2.0
                } else {
                    (1.0 + bounce_out(2.0 * t - 1.0)) / 2.0
                }
            }
        }
    }

    /// dy/dx as the curve arrives at 1 — the velocity the response tail is
    /// launched with, in "curve lengths per unit of progress".
    pub fn end_slope(&self) -> f32 {
        match *self {
            EaseCurve::Bezier { x2, y2, .. } => {
                let dx = 3.0 * (1.0 - x2);
                let dy = 3.0 * (1.0 - y2);
                if dx.abs() < 1e-4 {
                    0.0
                } else {
                    dy / dx
                }
            }
            _ => {
                // The analytic curves end with a steep slope; sample just
                // before 1 so the impulse is finite.
                let e = 1e-3;
                (self.eval(1.0) - self.eval(1.0 - e)) / e
            }
        }
    }

    /// The curve seen from the other end — "entra" becomes "sai".
    pub fn reverse(&self) -> EaseCurve {
        match *self {
            EaseCurve::Bezier { x1, y1, x2, y2 } => EaseCurve::Bezier { x1: 1.0 - x2, y1: 1.0 - y2, x2: 1.0 - x1, y2: 1.0 - y1 },
            EaseCurve::ElasticIn => EaseCurve::ElasticOut,
            EaseCurve::ElasticOut => EaseCurve::ElasticIn,
            EaseCurve::ElasticInOut => EaseCurve::ElasticInOut,
            EaseCurve::BounceIn => EaseCurve::BounceOut,
            EaseCurve::BounceOut => EaseCurve::BounceIn,
            EaseCurve::BounceInOut => EaseCurve::BounceInOut,
        }
    }

    /// The preset this curve is, if it is one of them.
    pub fn preset_name(&self) -> Option<&'static str> {
        PRESETS.iter().find(|p| p.curve == *self).map(|p| p.name)
    }

    pub fn label(&self) -> &'static str {
        self.preset_name().unwrap_or("personalizada")
    }
}

fn bezier(p0: f32, p1: f32, p2: f32, p3: f32, u: f32) -> f32 {
    let v = 1.0 - u;
    v * v * v * p0 + 3.0 * v * v * u * p1 + 3.0 * v * u * u * p2 + u * u * u * p3
}

/// Solves x(u) = x for the cubic bezier segment (0,0)-(x1,y1)-(x2,y2)-(1,1).
fn solve_bezier_x(x1: f32, x2: f32, x: f32) -> f32 {
    // Newton first; it converges in a few steps for the presets.
    let mut u = x;
    for _ in 0..8 {
        let v = 1.0 - u;
        let fx = bezier(0.0, x1, x2, 1.0, u) - x;
        if fx.abs() < 1e-5 {
            return u;
        }
        let d = 3.0 * v * v * x1 + 6.0 * v * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2);
        if d.abs() < 1e-6 {
            break;
        }
        u -= fx / d;
        u = u.clamp(0.0, 1.0);
    }
    // Bisection fallback, monotonic because x1,x2 are in 0..1.
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        u = (lo + hi) / 2.0;
        if bezier(0.0, x1, x2, 1.0, u) < x {
            lo = u;
        } else {
            hi = u;
        }
    }
    u
}

fn bounce_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let n = 7.5625;
    let d = 2.75;
    let mut t = t;
    if t < 1.0 / d {
        n * t * t
    } else if t < 2.0 / d {
        t -= 1.5 / d;
        n * t * t + 0.75
    } else if t < 2.5 / d {
        t -= 2.25 / d;
        n * t * t + 0.9375
    } else {
        t -= 2.625 / d;
        n * t * t + 0.984375
    }
}

pub struct Preset {
    pub name: &'static str,
    pub curve: EaseCurve,
}

/// The shelf of curves, in the house's voice: short names, all lowercase.
pub const PRESETS: &[Preset] = &[
    Preset { name: "linear", curve: EaseCurve::LINEAR },
    Preset { name: "suave", curve: EaseCurve::EASE },
    Preset { name: "entra", curve: EaseCurve::EASE_IN },
    Preset { name: "sai", curve: EaseCurve::EASE_OUT },
    Preset { name: "entra e sai", curve: EaseCurve::EASE_IN_OUT },
    Preset { name: "quad", curve: EaseCurve::QUAD_IN_OUT },
    Preset { name: "cúbica", curve: EaseCurve::CUBIC_IN_OUT },
    Preset { name: "expo", curve: EaseCurve::EXPO_IN_OUT },
    Preset { name: "circular", curve: EaseCurve::CIRC_IN_OUT },
    Preset { name: "volta", curve: EaseCurve::BACK_OUT },
    Preset { name: "volta dupla", curve: EaseCurve::BACK_IN_OUT },
    Preset { name: "elástica", curve: EaseCurve::ElasticOut },
    Preset { name: "elástica dentro", curve: EaseCurve::ElasticIn },
    Preset { name: "elástica dupla", curve: EaseCurve::ElasticInOut },
    Preset { name: "quique", curve: EaseCurve::BounceOut },
    Preset { name: "quique dentro", curve: EaseCurve::BounceIn },
    Preset { name: "quique duplo", curve: EaseCurve::BounceInOut },
];

// ── The linked response ────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResponseMode {
    /// A sine that keeps crossing the key: the classic spring.
    Oscillate,
    /// Only the side below the key — a bump that falls back.
    Impact,
    /// The analytic settle, smooth from the start.
    Settle,
    /// A sine that loses energy linearly instead of exponentially.
    Wave,
}

impl Default for ResponseMode {
    fn default() -> Self {
        ResponseMode::Oscillate
    }
}

impl ResponseMode {
    pub fn label(self) -> &'static str {
        match self {
            ResponseMode::Oscillate => "oscila",
            ResponseMode::Impact => "impacto",
            ResponseMode::Settle => "assenta",
            ResponseMode::Wave => "onda",
        }
    }
    pub const ALL: [ResponseMode; 4] = [ResponseMode::Oscillate, ResponseMode::Impact, ResponseMode::Settle, ResponseMode::Wave];
}

/// The tail that carries the arrival velocity past a key. It is additive on
/// top of the underlying interpolation, as in EDITKIT's expression.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    /// Percent of the arrival velocity kept.
    pub amount: f32,
    /// Cycles per second.
    pub frequency: f32,
    pub decay: f32,
    /// Seconds the tail lasts; 10 or more means unbounded.
    pub duration: f32,
    pub mode: ResponseMode,
}

impl Default for Response {
    fn default() -> Self {
        Response { amount: 18.0, frequency: 2.0, decay: 6.0, duration: 1.0, mode: ResponseMode::Oscillate }
    }
}

impl Response {
    pub fn unbounded(&self) -> bool {
        self.duration >= 10.0
    }

    /// The tail value at `t` seconds after the key, for a unit velocity.
    pub fn wave(&self, t: f32) -> f32 {
        if t <= 0.0 || (!self.unbounded() && t >= self.duration) || self.duration <= 0.0 {
            return 0.0;
        }
        let freq = self.frequency.max(0.01);
        let decay = self.decay.max(0.01);
        let mut wave = (std::f32::consts::TAU * freq * t).sin();
        match self.mode {
            ResponseMode::Oscillate => {}
            ResponseMode::Impact => wave = -wave.abs(),
            ResponseMode::Settle => wave = std::f32::consts::E * freq * t * (-freq * t).exp(),
            ResponseMode::Wave => {}
        }
        let fade = if self.unbounded() { 1.0 } else { ((self.duration - t) / (self.duration * 0.2)).min(1.0) };
        let damp = if self.mode == ResponseMode::Wave { 1.0 + decay * t } else { (decay * t).exp() };
        wave * fade / damp
    }

    /// The added value: velocity (units/second) scaled by the wave.
    pub fn tail(&self, t: f32, velocity: f32) -> f32 {
        velocity * (self.amount / 100.0) * self.wave(t)
    }
}

// ── Editable value curves (keyframes with in/out handles) ─────────────────

/// One bezier handle of a key in the value graph, as an offset from the key.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Handle {
    /// Seconds away from the key (>= 0; the side decides the direction).
    pub dt: f64,
    /// Value units away from the key; the sign carries the slope.
    pub dv: f32,
}

impl Handle {
    pub fn new(dt: f64, dv: f32) -> Handle {
        Handle { dt: dt.max(0.0), dv }
    }
}

/// Which handle of a key: the one facing the previous key (`In`) or the next (`Out`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleSide {
    In,
    Out,
}

impl HandleSide {
    pub fn label(self) -> &'static str {
        match self {
            HandleSide::In => "entrada",
            HandleSide::Out => "saída",
        }
    }
}

/// One key of a value curve: its time and value plus optional bezier
/// handles. `None` means the linear default control point at one third of
/// the segment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurveKey {
    pub time: f64,
    pub value: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_handle: Option<Handle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_handle: Option<Handle>,
}

/// A scalar property drawn as a curve over time: keys at (time, value), each
/// with an incoming and an outgoing bezier handle. Between two keys the
/// curve is a cubic bezier in (time, value) space:
///
/// - P0 = (t0, v0)
/// - P1 = (t0 + out0.dt, v0 + out0.dv)
/// - P2 = (t1 - in1.dt,  v1 + in1.dv)
/// - P3 = (t1, v1)
///
/// A missing handle falls back to the straight line's control point (one
/// third of the segment). This is the value-graph model of a compositor, and
/// it converts to and from the `Animated<f32>` the frame renderer samples.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ValueCurve {
    #[serde(default)]
    pub keys: Vec<CurveKey>,
}

impl ValueCurve {
    pub fn new() -> ValueCurve {
        ValueCurve::default()
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Index of the key at `time` (within a microsecond).
    pub fn key_at_time(&self, time: f64) -> Option<usize> {
        self.keys.iter().position(|k| (k.time - time).abs() < 1e-6)
    }

    /// Builds the editable curve from the compositor's animated scalar. The
    /// handles come from the key's `ease` (a normalized cubic bezier): the
    /// outgoing handle from the key's own curve, the incoming one from the
    /// previous key's curve. Linear keys get no explicit handles; elastic,
    /// bounce and hold keys cannot be expressed as a cubic bezier and show
    /// as straight segments until edited.
    pub fn from_animated(anim: &crate::compositor::Animated<f32>) -> ValueCurve {
        if anim.keys.is_empty() {
            return ValueCurve {
                keys: vec![CurveKey {
                    time: 0.0,
                    value: anim.value,
                    in_handle: None,
                    out_handle: None,
                }],
            };
        }
        use crate::compositor::ease_of;
        let ks = &anim.keys;
        let mut keys = Vec::with_capacity(ks.len());
        for (i, k) in ks.iter().enumerate() {
            let mut out_handle = None;
            if let Some(next) = ks.get(i + 1) {
                let span = next.time - k.time;
                let dv = next.value - k.value;
                if span > 1e-9 && dv.abs() > 1e-9 && k.interp != crate::compositor::Interp::Hold {
                    if let EaseCurve::Bezier { x1, y1, x2, y2 } = ease_of(k) {
                        // Only a curve that is the straight line everywhere can
                        // drop both handles; an ease-out whose control point
                        // sits on the key (x1 = y1 = 0) still needs it.
                        if !is_linear_bezier(x1, y1, x2, y2) {
                            let dt = x1 as f64 * span;
                            let dvv = y1 * dv;
                            // A control point sitting on the linear third
                            // needs no handle: the missing handle is that third.
                            let default = (dt - span / 3.0).abs() < 1e-6
                                && (dvv - dv / 3.0).abs() < 1e-4;
                            if !default {
                                out_handle = Some(Handle::new(dt, dvv));
                            }
                        }
                    }
                }
            }
            let mut in_handle = None;
            if i > 0 {
                let prev_k = &ks[i - 1];
                let span = k.time - prev_k.time;
                let dv = k.value - prev_k.value;
                if span > 1e-9
                    && dv.abs() > 1e-9
                    && prev_k.interp != crate::compositor::Interp::Hold
                {
                    if let EaseCurve::Bezier { x1, y1, x2, y2 } = ease_of(prev_k) {
                        if !is_linear_bezier(x1, y1, x2, y2) {
                            let dt = (1.0 - x2 as f64) * span;
                            let dvv = (y2 - 1.0) * dv;
                            let default = (dt - span / 3.0).abs() < 1e-6
                                && (dvv + dv / 3.0).abs() < 1e-4;
                            if !default {
                                in_handle = Some(Handle::new(dt, dvv));
                            }
                        }
                    }
                }
            }
            keys.push(CurveKey {
                time: k.time,
                value: k.value,
                in_handle,
                out_handle,
            });
        }
        let mut c = ValueCurve { keys };
        c.normalize_handles();
        c
    }

    /// Writes the curve into the compositor's animated scalar: every key gets
    /// the normalized cubic bezier of its segment, so `Animated::at` and
    /// `ValueCurve::eval` agree. Existing response tails are kept by key time.
    pub fn apply_to(&self, anim: &mut crate::compositor::Animated<f32>) {
        use crate::compositor::{Interp, Key};
        let previous = anim.keys.clone();
        let mut keys = Vec::with_capacity(self.keys.len());
        for (i, k) in self.keys.iter().enumerate() {
            let response = previous
                .iter()
                .find(|p| (p.time - k.time).abs() < 1e-6)
                .and_then(|p| p.response);
            let ease = if i + 1 < self.keys.len() {
                Some(self.ease_for_segment(i))
            } else {
                None
            };
            keys.push(Key {
                time: k.time,
                value: k.value,
                interp: Interp::EaseInOut,
                ease,
                response,
            });
        }
        anim.keys = keys;
        if let Some(last) = self.keys.last() {
            anim.value = last.value;
        }
    }

    /// The four control points of the segment leaving key `i`.
    pub fn segment_points(&self, i: usize) -> Option<[(f64, f32); 4]> {
        let a = self.keys.get(i)?;
        let b = self.keys.get(i + 1)?;
        let span = b.time - a.time;
        let dv = b.value - a.value;
        let p0 = (a.time, a.value);
        let p3 = (b.time, b.value);
        let p1 = match a.out_handle {
            Some(h) => (a.time + h.dt, a.value + h.dv),
            None => (a.time + span / 3.0, a.value + dv / 3.0),
        };
        let p2 = match b.in_handle {
            Some(h) => (b.time - h.dt, b.value + h.dv),
            None => (b.time - span / 3.0, b.value - dv / 3.0),
        };
        Some([p0, p1, p2, p3])
    }

    /// The normalized bezier the compositor needs for the segment leaving
    /// key `i`. With no handles (or a flat segment) it is the linear curve.
    pub fn ease_for_segment(&self, i: usize) -> EaseCurve {
        let Some(pts) = self.segment_points(i) else {
            return EaseCurve::LINEAR;
        };
        let (a, b) = (&self.keys[i], &self.keys[i + 1]);
        if a.out_handle.is_none() && b.in_handle.is_none() {
            return EaseCurve::LINEAR;
        }
        let span = pts[3].0 - pts[0].0;
        let dv = pts[3].1 - pts[0].1;
        if span <= 1e-9 || dv.abs() < 1e-9 {
            return EaseCurve::LINEAR;
        }
        let x1 = ((pts[1].0 - pts[0].0) / span).clamp(0.0, 1.0) as f32;
        let x2 = ((pts[2].0 - pts[0].0) / span).clamp(0.0, 1.0) as f32;
        let y1 = (pts[1].1 - pts[0].1) / dv;
        let y2 = (pts[2].1 - pts[0].1) / dv;
        EaseCurve::Bezier { x1, y1, x2, y2 }
    }

    /// The curve's value at `time`. Outside the key range it holds the first
    /// or last value; between keys it solves x(u) = time on the cubic bezier
    /// and returns y(u).
    pub fn eval(&self, time: f64) -> f32 {
        let n = self.keys.len();
        if n == 0 {
            return 0.0;
        }
        if n == 1 || time <= self.keys[0].time {
            return self.keys[0].value;
        }
        if time >= self.keys[n - 1].time {
            return self.keys[n - 1].value;
        }
        let i = self.keys.partition_point(|k| k.time <= time).saturating_sub(1);
        let Some(pts) = self.segment_points(i) else {
            return self.keys[n - 1].value;
        };
        let t0 = pts[0].0;
        let t1 = pts[3].0;
        let span = t1 - t0;
        if span <= 1e-9 {
            return pts[0].1;
        }
        let x1 = (((pts[1].0 - t0) / span) as f32).clamp(0.0, 1.0);
        let x2 = (((pts[2].0 - t0) / span) as f32).clamp(0.0, 1.0);
        let x = (((time - t0) / span) as f32).clamp(0.0, 1.0);
        let u = solve_bezier_x(x1, x2, x);
        bezier(pts[0].1, pts[1].1, pts[2].1, pts[3].1, u)
    }

    /// Keeps every handle inside its segment: `dt >= 0`, never past the
    /// neighbour, and the two control points of a segment never cross
    /// (`out.dt + in.dt <= span`), which keeps x(u) monotone.
    pub fn normalize_handles(&mut self) {
        let n = self.keys.len();
        for i in 0..n {
            let next_gap = if i + 1 < n {
                (self.keys[i + 1].time - self.keys[i].time).max(0.0)
            } else {
                0.0
            };
            let prev_gap = if i > 0 {
                (self.keys[i].time - self.keys[i - 1].time).max(0.0)
            } else {
                0.0
            };
            if let Some(h) = self.keys[i].out_handle.as_mut() {
                h.dt = h.dt.clamp(0.0, next_gap);
            }
            if let Some(h) = self.keys[i].in_handle.as_mut() {
                h.dt = h.dt.clamp(0.0, prev_gap);
            }
        }
        for i in 0..n.saturating_sub(1) {
            let span = (self.keys[i + 1].time - self.keys[i].time).max(0.0);
            let third = span / 3.0;
            // A missing handle occupies its linear third, so the sum rule has
            // to count it too: P1.x <= P2.x keeps x(u) monotone.
            let out_eff = self.keys[i].out_handle.map(|h| h.dt).unwrap_or(third);
            let in_eff = self.keys[i + 1].in_handle.map(|h| h.dt).unwrap_or(third);
            if out_eff + in_eff <= span + 1e-12 {
                continue;
            }
            let over = out_eff + in_eff - span;
            if let Some(h) = self.keys[i + 1].in_handle.as_mut() {
                h.dt = (h.dt - over).max(0.0);
            }
            let out_eff = self.keys[i].out_handle.map(|h| h.dt).unwrap_or(third);
            let in_eff = self.keys[i + 1].in_handle.map(|h| h.dt).unwrap_or(third);
            let over = out_eff + in_eff - span;
            if over > 1e-12 {
                if let Some(h) = self.keys[i].out_handle.as_mut() {
                    h.dt = (h.dt - over).max(0.0);
                }
            }
        }
    }

    /// Adds a key (or updates the value when one already sits at `time`) and
    /// returns its index after sorting.
    pub fn add_key(&mut self, time: f64, value: f32) -> usize {
        let time = time.max(0.0);
        if let Some(i) = self.key_at_time(time) {
            self.keys[i].value = value;
            self.normalize_handles();
            return i;
        }
        self.keys.push(CurveKey {
            time,
            value,
            in_handle: None,
            out_handle: None,
        });
        self.keys
            .sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
        self.normalize_handles();
        self.key_at_time(time).unwrap_or(0)
    }

    /// Removes the key at `index`. Its neighbours become one segment, with
    /// handles clamped to the new gap.
    pub fn remove_key(&mut self, index: usize) -> bool {
        if index >= self.keys.len() {
            return false;
        }
        self.keys.remove(index);
        self.normalize_handles();
        true
    }

    /// Moves a key's time and value, clamped between its neighbours so the
    /// order never changes. Returns the (unchanged) index, or `None` when the
    /// index is out of range.
    pub fn move_key(&mut self, index: usize, time: f64, value: f32) -> Option<usize> {
        let n = self.keys.len();
        if index >= n {
            return None;
        }
        let lo = if index > 0 {
            self.keys[index - 1].time + 1e-4
        } else {
            0.0
        };
        let hi = if index + 1 < n {
            self.keys[index + 1].time - 1e-4
        } else {
            f64::INFINITY
        };
        let t = if hi.is_finite() {
            time.clamp(lo.min(hi), hi)
        } else {
            time.max(lo)
        };
        self.keys[index].time = t;
        self.keys[index].value = value;
        self.normalize_handles();
        Some(index)
    }

    /// Sets a handle in offset form. `dt` is clamped into the segment; the
    /// sum rule keeps the curve monotone in time.
    pub fn set_handle(&mut self, index: usize, side: HandleSide, dt: f64, dv: f32) -> bool {
        let Some(k) = self.keys.get_mut(index) else {
            return false;
        };
        let h = Some(Handle::new(dt, dv));
        match side {
            HandleSide::In => k.in_handle = h,
            HandleSide::Out => k.out_handle = h,
        }
        self.normalize_handles();
        true
    }

    /// Drags a handle to a point in graph coordinates (time in seconds, value
    /// in property units): the key stays put and the handle follows the
    /// pointer, clamped to the segment.
    pub fn drag_handle(
        &mut self,
        index: usize,
        side: HandleSide,
        pointer_time: f64,
        pointer_value: f32,
    ) -> bool {
        let Some(k) = self.keys.get(index).copied() else {
            return false;
        };
        let dt = match side {
            HandleSide::Out => (pointer_time - k.time).max(0.0),
            HandleSide::In => (k.time - pointer_time).max(0.0),
        };
        self.set_handle(index, side, dt, pointer_value - k.value)
    }

    /// Removes an explicit handle: the segment falls back to its linear third.
    pub fn clear_handle(&mut self, index: usize, side: HandleSide) -> bool {
        let Some(k) = self.keys.get_mut(index) else {
            return false;
        };
        match side {
            HandleSide::In => k.in_handle = None,
            HandleSide::Out => k.out_handle = None,
        }
        true
    }

    /// Where an explicit handle sits in graph coordinates, if it is set.
    pub fn handle_position(&self, index: usize, side: HandleSide) -> Option<(f64, f32)> {
        let k = self.keys.get(index)?;
        let h = match side {
            HandleSide::In => k.in_handle?,
            HandleSide::Out => k.out_handle?,
        };
        Some(match side {
            HandleSide::In => (k.time - h.dt, k.value + h.dv),
            HandleSide::Out => (k.time + h.dt, k.value + h.dv),
        })
    }

    /// Where the handle would sit if left at its linear default (the ghost
    /// handle the editor draws so it can be grabbed).
    pub fn default_handle_position(&self, index: usize, side: HandleSide) -> Option<(f64, f32)> {
        let k = self.keys.get(index)?;
        match side {
            HandleSide::Out => {
                let next = self.keys.get(index + 1)?;
                let span = next.time - k.time;
                let dv = next.value - k.value;
                Some((k.time + span / 3.0, k.value + dv / 3.0))
            }
            HandleSide::In => {
                let prev = self.keys.get(index.checked_sub(1)?)?;
                let span = k.time - prev.time;
                let dv = k.value - prev.value;
                Some((k.time - span / 3.0, k.value - dv / 3.0))
            }
        }
    }

    /// Time and value bounds of everything the graph draws: the keys, the
    /// explicit handles and the default control points. Used to frame the
    /// editor; returns `(t_min, t_max, v_min, v_max)`.
    pub fn bounds(&self) -> (f64, f64, f32, f32) {
        let mut tmin = f64::INFINITY;
        let mut tmax = f64::NEG_INFINITY;
        let mut vmin = f32::INFINITY;
        let mut vmax = f32::NEG_INFINITY;
        let mut see = |t: f64, v: f32| {
            tmin = tmin.min(t);
            tmax = tmax.max(t);
            vmin = vmin.min(v);
            vmax = vmax.max(v);
        };
        for (i, k) in self.keys.iter().enumerate() {
            see(k.time, k.value);
            for side in [HandleSide::In, HandleSide::Out] {
                if let Some((t, v)) = self.handle_position(i, side) {
                    see(t, v);
                }
                if let Some((t, v)) = self.default_handle_position(i, side) {
                    see(t, v);
                }
            }
        }
        if self.keys.is_empty() {
            (0.0, 1.0, 0.0, 1.0)
        } else {
            (tmin, tmax, vmin, vmax)
        }
    }
}

/// True for the two cubic beziers that draw the straight line: the
/// `LINEAR` preset (0,0,1,1) and the thirds (1/3,1/3,2/3,2/3).
fn is_linear_bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> bool {
    let zero = x1.abs() < 1e-6
        && y1.abs() < 1e-6
        && (x2 - 1.0).abs() < 1e-6
        && (y2 - 1.0).abs() < 1e-6;
    let thirds = (x1 - 1.0 / 3.0).abs() < 1e-4
        && (y1 - 1.0 / 3.0).abs() < 1e-4
        && (x2 - 2.0 / 3.0).abs() < 1e-4
        && (y2 - 2.0 / 3.0).abs() < 1e-4;
    zero || thirds
}

// ── Alignment ──────────────────────────────────────────────────────────────

/// A layer's visual box: centre and size, in composition pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
}

impl Bounds {
    pub fn new(cx: f32, cy: f32, w: f32, h: f32) -> Self {
        Bounds { cx, cy, w: w.max(0.0), h: h.max(0.0) }
    }
    pub fn left(&self) -> f32 {
        self.cx - self.w / 2.0
    }
    pub fn right(&self) -> f32 {
        self.cx + self.w / 2.0
    }
    pub fn top(&self) -> f32 {
        self.cy - self.h / 2.0
    }
    pub fn bottom(&self) -> f32 {
        self.cy + self.h / 2.0
    }
}

/// The eleven edges of AlignIt's grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignEdge {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
    CenterH,
    CenterV,
}

impl AlignEdge {
    pub fn label(self) -> &'static str {
        match self {
            AlignEdge::TopLeft => "canto superior esquerdo",
            AlignEdge::Top => "topo",
            AlignEdge::TopRight => "canto superior direito",
            AlignEdge::Left => "esquerda",
            AlignEdge::Center => "centro",
            AlignEdge::Right => "direita",
            AlignEdge::BottomLeft => "canto inferior esquerdo",
            AlignEdge::Bottom => "base",
            AlignEdge::BottomRight => "canto inferior direito",
            AlignEdge::CenterH => "centro horizontal",
            AlignEdge::CenterV => "centro vertical",
        }
    }

    pub const GRID: [[Option<AlignEdge>; 3]; 3] = [
        [Some(AlignEdge::TopLeft), Some(AlignEdge::Top), Some(AlignEdge::TopRight)],
        [Some(AlignEdge::Left), Some(AlignEdge::Center), Some(AlignEdge::Right)],
        [Some(AlignEdge::BottomLeft), Some(AlignEdge::Bottom), Some(AlignEdge::BottomRight)],
    ];
}

/// Where a layer of `size` goes when aligned to `edge` inside `target`.
pub fn aligned_center(edge: AlignEdge, target: Bounds, size: [f32; 2]) -> [f32; 2] {
    let (w, h) = (size[0].max(0.0), size[1].max(0.0));
    let left = target.left() + w / 2.0;
    let right = target.right() - w / 2.0;
    let top = target.top() + h / 2.0;
    let bottom = target.bottom() - h / 2.0;
    match edge {
        AlignEdge::TopLeft => [left, top],
        AlignEdge::Top => [target.cx, top],
        AlignEdge::TopRight => [right, top],
        AlignEdge::Left => [left, target.cy],
        AlignEdge::Center => [target.cx, target.cy],
        AlignEdge::Right => [right, target.cy],
        AlignEdge::BottomLeft => [left, bottom],
        AlignEdge::Bottom => [target.cx, bottom],
        AlignEdge::BottomRight => [right, bottom],
        AlignEdge::CenterH => [target.cx, target.cy],
        AlignEdge::CenterV => [target.cx, target.cy],
    }
}

/// Equal gaps between the outermost boxes, along one axis. Writes the new
/// centres back into `centers` in place, preserving the caller's order.
pub fn distribute(centers: &mut [f32], sizes: &[f32]) {
    let n = centers.len().min(sizes.len());
    if n < 3 {
        return;
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| centers[*a].partial_cmp(&centers[*b]).unwrap_or(std::cmp::Ordering::Equal));
    let first = order[0];
    let last = order[n - 1];
    let start = centers[first] - sizes[first] / 2.0;
    let end = centers[last] + sizes[last] / 2.0;
    let total: f32 = order.iter().map(|i| sizes[*i]).sum();
    let gap = (end - start - total) / (n - 1) as f32;
    let mut cursor = start;
    for i in order {
        centers[i] = cursor + sizes[i] / 2.0;
        cursor += sizes[i] + gap;
    }
}

/// Equal gaps between the boxes' facing edges, with a chosen spacing.
pub fn spread(centers: &mut [f32], sizes: &[f32], gap: f32) {
    let n = centers.len().min(sizes.len());
    if n < 2 {
        return;
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| centers[*a].partial_cmp(&centers[*b]).unwrap_or(std::cmp::Ordering::Equal));
    let start = centers[order[0]] - sizes[order[0]] / 2.0;
    let mut cursor = start;
    for i in order {
        centers[i] = cursor + sizes[i] / 2.0;
        cursor += sizes[i] + gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_curvas_comecam_e_terminam_na_chave() {
        for p in PRESETS {
            assert!(p.curve.eval(0.0).abs() < 1e-4, "{} em 0", p.name);
            assert!((p.curve.eval(1.0) - 1.0).abs() < 1e-4, "{} em 1", p.name);
        }
    }

    #[test]
    fn a_curva_de_volta_passa_da_chave() {
        let mut peak: f32 = 0.0;
        for i in 0..=100 {
            peak = peak.max(EaseCurve::BACK_OUT.eval(i as f32 / 100.0));
        }
        assert!(peak > 1.02, "volta deveria passar de 1, veio {peak}");
        assert!(EaseCurve::LINEAR.eval(0.5) - 0.5 < 1e-4);
        assert!((EaseCurve::EASE_IN_OUT.eval(0.5) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn o_quique_sobe_e_desce() {
        let a = EaseCurve::BounceOut;
        let mut ups = 0;
        let mut downs = 0;
        let mut prev = 0.0;
        for i in 0..=100 {
            let v = a.eval(i as f32 / 100.0);
            if v > prev { ups += 1 } else if v < prev { downs += 1 }
            prev = v;
        }
        assert!(ups > 0 && downs > 0, "o quique precisa de ida e volta");
    }

    #[test]
    fn a_resposta_decai_e_volta_ao_lugar() {
        let r = Response::default();
        assert_eq!(r.tail(0.0, 100.0), 0.0);
        assert!(r.wave(0.125).abs() > 0.1);
        assert!(r.wave(0.9).abs() < 0.05);
        assert_eq!(r.tail(1.0, 100.0), 0.0);
    }

    #[test]
    fn a_curva_de_valor_sem_alcas_e_a_reta_entre_as_chaves() {
        let mut c = ValueCurve::new();
        assert_eq!(c.add_key(0.0, 0.0), 0);
        assert_eq!(c.add_key(2.0, 100.0), 1);
        assert_eq!(c.eval(-1.0), 0.0);
        assert!((c.eval(1.0) - 50.0).abs() < 1e-3);
        assert!((c.eval(0.5) - 25.0).abs() < 1e-3);
        assert_eq!(c.eval(3.0), 100.0);
        assert_eq!(c.ease_for_segment(0), EaseCurve::LINEAR);
        // adding on top of an existing key updates its value
        assert_eq!(c.add_key(2.0, 80.0), 1);
        assert_eq!(c.len(), 2);
        assert!((c.eval(1.0) - 40.0).abs() < 1e-3);

        // one key: a constant line
        let flat = ValueCurve {
            keys: vec![CurveKey {
                time: 0.3,
                value: 7.0,
                in_handle: None,
                out_handle: None,
            }],
        };
        assert_eq!(flat.eval(0.0), 7.0);
        assert_eq!(flat.eval(9.0), 7.0);
        assert_eq!(ValueCurve::new().eval(1.0), 0.0);
    }

    #[test]
    fn as_alcas_de_entrada_e_saida_desenham_o_bezier_cubico() {
        let mut c = ValueCurve::new();
        c.add_key(0.0, 0.0);
        c.add_key(1.0, 100.0);
        // symmetric S-curve: out handle and in handle both at half the span
        assert!(c.set_handle(0, HandleSide::Out, 0.5, 0.0));
        assert!(c.set_handle(1, HandleSide::In, 0.5, 0.0));
        let pts = c.segment_points(0).unwrap();
        assert!((pts[1].0 - 0.5).abs() < 1e-9 && pts[1].1.abs() < 1e-4);
        assert!((pts[2].0 - 0.5).abs() < 1e-9 && (pts[2].1 - 100.0).abs() < 1e-4);
        assert!(pts[1].0 <= pts[2].0, "os controles não se cruzam");
        // half way in time is half way in value, but the start is slow and
        // the arrival is slow (not the straight line)
        assert!((c.eval(0.5) - 50.0).abs() < 0.2, "{}", c.eval(0.5));
        assert!(c.eval(0.25) < 15.0, "entrada lenta: {}", c.eval(0.25));
        assert!(c.eval(0.75) > 85.0, "chegada lenta: {}", c.eval(0.75));
        let e = c.ease_for_segment(0);
        let [x1, y1, x2, y2] = e.bezier().expect("bezier");
        assert!((x1 - 0.5).abs() < 1e-4 && y1.abs() < 1e-4, "{e:?}");
        assert!((x2 - 0.5).abs() < 1e-4 && (y2 - 1.0).abs() < 1e-4, "{e:?}");

        // dragging both handles past half: the sum rule trims the incoming
        // one so the controls never cross (P1.x <= P2.x)
        assert!(c.set_handle(0, HandleSide::Out, 0.8, 0.0));
        assert!(c.set_handle(1, HandleSide::In, 0.8, 0.0));
        let pts = c.segment_points(0).unwrap();
        assert!(pts[1].0 <= pts[2].0 + 1e-9, "{:?}", pts);
        assert!((pts[1].0 - 0.8).abs() < 1e-9 && (pts[2].0 - 0.8).abs() < 1e-9, "{:?}", pts);

        // an outgoing handle that pulls above the target overshoots
        let mut o = ValueCurve::new();
        o.add_key(0.0, 0.0);
        o.add_key(1.0, 100.0);
        o.set_handle(0, HandleSide::Out, 0.3, 300.0);
        let peak = (0..=100)
            .map(|i| o.eval(i as f64 / 100.0))
            .fold(f32::MIN, f32::max);
        assert!(peak > 105.0, "deveria passar de 100: {peak}");
        assert!((o.eval(1.0) - 100.0).abs() < 1e-4);
        assert!(o.eval(0.49) > 120.0, "{}", o.eval(0.49));
    }

    #[test]
    fn arrastar_a_alca_mexe_na_curva_e_respeita_o_segmento() {
        let mut c = ValueCurve::new();
        c.add_key(0.0, 0.0);
        c.add_key(2.0, 100.0);
        c.add_key(4.0, 0.0);

        // drag the out handle of key 0 to (1.0, -40) in graph space
        assert!(c.drag_handle(0, HandleSide::Out, 1.0, -40.0));
        assert_eq!(
            c.handle_position(0, HandleSide::Out),
            Some((1.0, -40.0))
        );
        let before = c.eval(0.2);
        assert!(before < -2.0, "a alça para baixo puxa a curva: {before}");
        assert!((c.eval(2.0) - 100.0).abs() < 1e-4, "a chave não se mexe");

        // dragging past the neighbour clamps dt: the next key has no explicit
        // in-handle, so its linear third (2/3 of the 2 s) is reserved
        assert!(c.drag_handle(0, HandleSide::Out, 9.0, 0.0));
        let (t, _) = c.handle_position(0, HandleSide::Out).unwrap();
        assert!((t - 4.0 / 3.0).abs() < 1e-6, "alça limitada ao segmento: {t}");

        // pointer on the wrong side of the key gives dt = 0, not negative
        assert!(c.drag_handle(1, HandleSide::In, 3.5, 40.0));
        let (t, v) = c.handle_position(1, HandleSide::In).unwrap();
        assert!(t <= 2.0 && (v - 40.0).abs() < 1e-4, "({t}, {v})");
        assert!(c.drag_handle(1, HandleSide::In, 1.4, 40.0));
        let (t, v) = c.handle_position(1, HandleSide::In).unwrap();
        assert!((t - 1.4).abs() < 1e-9 && (v - 40.0).abs() < 1e-4, "({t}, {v})");

        // the two handles of one segment never cross
        c.set_handle(0, HandleSide::Out, 1.8, 0.0);
        c.set_handle(1, HandleSide::In, 1.5, 0.0);
        let (to, _) = c.handle_position(0, HandleSide::Out).unwrap();
        let (ti, _) = c.handle_position(1, HandleSide::In).unwrap();
        assert!(to <= ti + 1e-9, "{to} <= {ti}");

        // clearing a handle goes back to the linear third
        assert!(c.clear_handle(0, HandleSide::Out));
        assert!(c.handle_position(0, HandleSide::Out).is_none());
        let (dt, dv) = c.default_handle_position(0, HandleSide::Out).unwrap();
        assert!((dt - 2.0 / 3.0).abs() < 1e-9 && (dv - 100.0 / 3.0).abs() < 1e-3);

        assert!(!c.drag_handle(99, HandleSide::Out, 0.0, 0.0));
        assert!(!c.set_handle(99, HandleSide::In, 0.0, 0.0));
    }

    #[test]
    fn adicionar_mover_e_remover_chave_religam_os_segmentos() {
        let mut c = ValueCurve::new();
        c.add_key(0.0, 0.0);
        c.add_key(2.0, 100.0);
        let i = c.add_key(1.0, 80.0);
        assert_eq!(i, 1);
        assert_eq!(c.len(), 3);
        assert_eq!(c.eval(1.0), 80.0);
        // 0 -> 1: linear at 0.5 is 40; 1 -> 2: at 1.5 is 90
        assert!((c.eval(0.5) - 40.0).abs() < 1e-3);
        assert!((c.eval(1.5) - 90.0).abs() < 1e-3);

        // dragging a key keeps it between its neighbours
        assert_eq!(c.move_key(1, -5.0, 80.0), Some(1));
        assert!(c.keys[1].time >= 0.0 && c.keys[1].time < 1e-3);
        assert_eq!(c.move_key(1, 0.5, 60.0), Some(1));
        assert!((c.keys[1].time - 0.5).abs() < 1e-9);
        assert_eq!(c.eval(0.5), 60.0);
        assert!(c.move_key(9, 0.0, 0.0).is_none());

        // removing the middle key goes back to the straight line 0 -> 100
        assert!(c.remove_key(1));
        assert_eq!(c.len(), 2);
        assert!((c.eval(1.0) - 50.0).abs() < 1e-3);
        assert!(!c.remove_key(5));
        assert!(c.remove_key(0));
        assert_eq!(c.len(), 1);
        assert_eq!(c.eval(0.5), 100.0);
    }

    #[test]
    fn a_curva_vira_animacao_com_a_mesma_avaliacao() {
        let mut c = ValueCurve::new();
        c.add_key(0.2, 10.0);
        c.add_key(1.2, 90.0);
        c.add_key(2.2, 40.0);
        c.set_handle(0, HandleSide::Out, 0.4, 50.0);
        c.set_handle(1, HandleSide::In, 0.3, -20.0);
        c.set_handle(1, HandleSide::Out, 0.5, 10.0);
        c.set_handle(2, HandleSide::In, 0.2, 30.0);

        let mut anim = crate::compositor::Animated::new(10.0f32);
        c.apply_to(&mut anim);
        assert_eq!(anim.keys.len(), 3);
        assert!(anim.keys[0].ease.is_some());
        assert!(anim.keys[2].ease.is_none());
        for i in 0..=60 {
            let t = i as f64 / 20.0;
            let a = c.eval(t);
            let b = anim.at(t);
            assert!(
                (a - b).abs() < 1e-2,
                "t={t}: curva {a} != animação {b}"
            );
        }
        // the animation really carries the pulled handles: at t=0.5 it is
        // well ahead of the straight line (10 -> 90 linearly would be 34)
        assert!(anim.at(0.5) > 40.0, "{}", anim.at(0.5));

        // and the animation converts back into the same handles
        let back = ValueCurve::from_animated(&anim);
        assert_eq!(back.len(), 3);
        for i in 0..=40 {
            let t = i as f64 / 20.0;
            assert!(
                (back.eval(t) - c.eval(t)).abs() < 1e-2,
                "t={t}: volta {} != ida {}",
                back.eval(t),
                c.eval(t)
            );
        }
        let out = back.keys[0].out_handle.expect("a alça de saída volta");
        assert!((out.dt - 0.4).abs() < 1e-3 && (out.dv - 50.0).abs() < 5e-2, "{out:?}");
        let inh = back.keys[1].in_handle.expect("a alça de entrada volta");
        assert!((inh.dt - 0.3).abs() < 1e-3 && (inh.dv + 20.0).abs() < 5e-2, "{inh:?}");
    }

    #[test]
    fn a_curva_do_compositor_vira_alcas_editaveis() {
        use crate::compositor::{Animated, Interp};
        let mut anim = Animated::new(0.0f32);
        anim.set(0.0, 0.0, Interp::EaseInOut);
        anim.set(1.0, 100.0, Interp::EaseInOut);
        anim.keys[0].ease = Some(EaseCurve::EASE_IN_OUT);
        // one key without handles at all: straight segment
        anim.keys[1].ease = None;
        let c = ValueCurve::from_animated(&anim);
        assert_eq!(c.len(), 2);
        let out = c.keys[0].out_handle.expect("x1 da curva vira alça");
        assert!((out.dt - 0.42).abs() < 1e-3 && out.dv.abs() < 1e-3, "{out:?}");
        let inh = c.keys[1].in_handle.expect("x2 da curva vira alça de entrada");
        assert!((inh.dt - 0.42).abs() < 1e-3 && inh.dv.abs() < 1e-3, "{inh:?}");
        for i in 0..=20 {
            let t = i as f64 / 20.0;
            assert!(
                (c.eval(t) - anim.at(t)).abs() < 0.2,
                "t={t}: {} != {}",
                c.eval(t),
                anim.at(t)
            );
        }
        // a static property becomes a single key holding its value
        let still = Animated::new(42.0f32);
        let sc = ValueCurve::from_animated(&still);
        assert_eq!(sc.len(), 1);
        assert_eq!(sc.eval(3.0), 42.0);
        // serialisation roundtrip of the curve itself
        let json = serde_json::to_string(&c).unwrap();
        let again: ValueCurve = serde_json::from_str(&json).unwrap();
        assert_eq!(again, c);
    }

    #[test]
    fn alinhar_encosta_na_borda() {
        let target = Bounds::new(540.0, 960.0, 1080.0, 1920.0);
        let p = aligned_center(AlignEdge::Left, target, [200.0, 100.0]);
        assert!((p[0] - 100.0).abs() < 1e-3, "{p:?}");
        let p = aligned_center(AlignEdge::Top, target, [200.0, 100.0]);
        assert!((p[1] - 50.0).abs() < 1e-3, "{p:?}");
        let p = aligned_center(AlignEdge::Center, target, [200.0, 100.0]);
        assert_eq!(p, [540.0, 960.0]);
    }

    #[test]
    fn distribuir_deixa_vaos_iguais() {
        let mut centers = [100.0, 300.0, 700.0];
        let sizes = [100.0, 100.0, 100.0];
        distribute(&mut centers, &sizes);
        let gaps = [centers[1] - centers[0] - 100.0, centers[2] - centers[1] - 100.0];
        assert!((gaps[0] - gaps[1]).abs() < 1e-3, "{centers:?}");
        assert!((centers[0] - 100.0).abs() < 1e-3 && (centers[2] - 700.0).abs() < 1e-3, "{centers:?}");
    }
}
