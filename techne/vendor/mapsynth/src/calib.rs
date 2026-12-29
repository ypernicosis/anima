//! Calibration: the part of a material that is fitted to its reference scan instead of grown.
//!
//! PMS grows the vibration of a string, then fits the body's tone to a recording. MapSynth
//! grows the shape and colours of a surface, then fits a brightness curve, a white balance
//! and a roughness curve to the scan. That is 37 numbers, so a fitted material still weighs
//! under a kilobyte.
use crate::field::Field;

/// A monotone curve through 17 quantiles: maps the synth's q-th quantile to the scan's.
#[derive(Debug, Clone)]
pub struct Curve {
    /// Source quantiles.
    pub from: [f32; 17],
    /// Target quantiles.
    pub to: [f32; 17],
}

fn quantiles(v: &[f32]) -> [f32; 17] {
    let mut s: Vec<f32> = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let mut q = [0.0; 17];
    for (k, o) in q.iter_mut().enumerate() {
        let t = (k as f32 / 16.0 * (s.len() - 1) as f32) as usize;
        *o = s[t];
    }
    for k in 1..17 {
        if q[k] <= q[k - 1] {
            q[k] = q[k - 1] + 1e-6;
        }
    }
    q
}

impl Curve {
    /// Fit a curve mapping the distribution of `src` onto that of `dst`.
    pub fn fit(src: &[f32], dst: &[f32]) -> Curve {
        Curve { from: quantiles(src), to: quantiles(dst) }
    }
    /// Apply.
    pub fn map(&self, v: f32) -> f32 {
        let f = &self.from;
        if v <= f[0] {
            return self.to[0];
        }
        for k in 1..17 {
            if v <= f[k] {
                let t = (v - f[k - 1]) / (f[k] - f[k - 1]);
                return self.to[k - 1] + t * (self.to[k] - self.to[k - 1]);
            }
        }
        self.to[16]
    }
    /// One-line text form.
    pub fn to_line(&self) -> String {
        self.from.iter().chain(&self.to).map(|v| format!("{v:.6}")).collect::<Vec<_>>().join(" ")
    }
    /// Parse the one-line form.
    pub fn from_line(s: &str) -> Option<Curve> {
        let v: Vec<f32> = s.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        if v.len() != 34 {
            return None;
        }
        let mut c = Curve { from: [0.0; 17], to: [0.0; 17] };
        c.from.copy_from_slice(&v[..17]);
        c.to.copy_from_slice(&v[17..]);
        Some(c)
    }
}

/// Tone calibration of one material: a brightness curve, a colour balance and a roughness
/// curve. Hue relations inside the material (green grass vs brown litter) come from the sim;
/// only the overall exposure, contrast and white balance are fitted.
#[derive(Debug, Clone)]
pub struct Calib {
    /// Brightness curve (linear luminance).
    pub lum: Curve,
    /// Saturation scale after the brightness curve.
    pub sat: f32,
    /// Per-channel gain after saturation.
    pub gain: [f32; 3],
    /// Roughness curve.
    pub rough: Curve,
}

#[inline]
fn luma(c: &[f32; 3]) -> f32 {
    (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(1e-6)
}

impl Calib {
    /// Fit to a reference.
    pub fn fit(albedo: &[[f32; 3]], rough: &Field, ref_albedo: &[[f32; 3]], ref_rough: &Field) -> Calib {
        let ls: Vec<f32> = albedo.iter().map(luma).collect();
        let lr: Vec<f32> = ref_albedo.iter().map(luma).collect();
        let lum = Curve::fit(&ls, &lr);
        let chroma = |c: &[f32; 3], k: f32| {
            let l = luma(c) * k;
            ((c[0] * k - l).abs() + (c[1] * k - l).abs() + (c[2] * k - l).abs()) as f64
        };
        let cs: f64 = albedo.iter().map(|c| chroma(c, lum.map(luma(c)) / luma(c))).sum::<f64>() / albedo.len() as f64;
        let cr: f64 = ref_albedo.iter().map(|c| chroma(c, 1.0)).sum::<f64>() / ref_albedo.len() as f64;
        let sat = (cr / cs.max(1e-9)) as f32;
        let mut sum = [0.0f64; 3];
        for c in albedo {
            let l = luma(c);
            let k = lum.map(l) / l;
            let lk = l * k;
            for j in 0..3 {
                sum[j] += (lk + sat * (c[j] * k - lk)) as f64;
            }
        }
        let mut rsum = [0.0f64; 3];
        for c in ref_albedo {
            for j in 0..3 {
                rsum[j] += c[j] as f64;
            }
        }
        let gain = [0, 1, 2].map(|j| (rsum[j] / ref_albedo.len() as f64 / (sum[j] / albedo.len() as f64).max(1e-9)) as f32);
        // Saturation and white balance are measured but only nudged (a quarter of the way):
        // the sim's own component colours carry the hue relations.
        let sat = 1.0 + 0.25 * (sat - 1.0);
        let gain = gain.map(|g| 1.0 + 0.25 * (g - 1.0));
        Calib { lum, sat, gain, rough: Curve::fit(&rough.d, &ref_rough.d) }
    }
    /// Apply to a material in place.
    pub fn apply(&self, m: &mut crate::material::Material) {
        for c in m.albedo.iter_mut() {
            let l = luma(c);
            let k = self.lum.map(l) / l;
            let lk = l * k;
            for j in 0..3 {
                c[j] = ((lk + self.sat * (c[j] * k - lk)) * self.gain[j]).clamp(0.0, 1.0);
            }
        }
        for r in m.rough.d.iter_mut() {
            // Repeated quantiles at 1 can push the fitted knots slightly above 1.
            *r = self.rough.map(*r).clamp(0.0, 1.0);
        }
    }
    /// Text form (3 lines).
    pub fn to_text(&self) -> String {
        format!("{}\n{} {} {} {}\n{}\n", self.lum.to_line(), self.sat, self.gain[0], self.gain[1], self.gain[2], self.rough.to_line())
    }
    /// Parse the text form.
    pub fn from_text(s: &str) -> Option<Calib> {
        let mut l = s.lines();
        let lum = Curve::from_line(l.next()?)?;
        let g: Vec<f32> = l.next()?.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        let rough = Curve::from_line(l.next()?)?;
        Some(Calib { lum, sat: *g.first()?, gain: [*g.get(1)?, *g.get(2)?, *g.get(3)?], rough })
    }
}
