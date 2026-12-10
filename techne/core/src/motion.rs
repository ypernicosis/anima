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
