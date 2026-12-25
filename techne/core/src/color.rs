//! Colour and finishing for the cinema timeline: basic adjustments
//! (exposure, contrast, saturation, temperature/tint), per-channel tone curves
//! and 3D `.cube` LUTs. Pure CPU; applied on straight RGBA frames.

use serde::{Deserialize, Serialize};
use std::path::Path;

fn one() -> f32 {
    1.0
}

fn is_zero(v: &f32) -> bool {
    v.abs() < 1e-6
}

/// A tone curve: sorted `[x, y]` points in 0..1 (empty = identity).
pub type CurvePoints = Vec<[f32; 2]>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToneCurves {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub master: CurvePoints,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub red: CurvePoints,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub green: CurvePoints,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blue: CurvePoints,
}

/// Evaluates a curve at `x` (0..1). Empty = identity; single point = constant;
/// otherwise piecewise linear through the sorted points, clamped at the ends.
pub fn eval_curve(points: &[[f32; 2]], x: f32) -> f32 {
    if points.is_empty() {
        return x;
    }
    let x = x.clamp(0.0, 1.0);
    if points.len() == 1 {
        return points[0][1].clamp(0.0, 1.0);
    }
    let mut pts: Vec<[f32; 2]> = points.to_vec();
    pts.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
    if x <= pts[0][0] {
        return pts[0][1].clamp(0.0, 1.0);
    }
    if x >= pts[pts.len() - 1][0] {
        return pts[pts.len() - 1][1].clamp(0.0, 1.0);
    }
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x >= a[0] && x <= b[0] {
            let span = (b[0] - a[0]).max(1e-6);
            let t = (x - a[0]) / span;
            return (a[1] + (b[1] - a[1]) * t).clamp(0.0, 1.0);
        }
    }
    x
}

impl ToneCurves {
    pub fn is_identity(&self) -> bool {
        self.master.is_empty() && self.red.is_empty() && self.green.is_empty() && self.blue.is_empty()
    }

    pub fn eval(&self, rgb: [f32; 3]) -> [f32; 3] {
        let mut out = rgb;
        for c in 0..3 {
            let v = eval_curve(&self.master, out[c]);
            out[c] = match c {
                0 => eval_curve(&self.red, v),
                1 => eval_curve(&self.green, v),
                _ => eval_curve(&self.blue, v),
            };
        }
        out
    }
}

/// Basic grade + curves + optional LUT path (vault-relative or absolute).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorGrade {
    /// Exposure in stops (0 = unchanged).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub exposure: f32,
    /// Contrast around mid-grey (1 = unchanged).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub contrast: f32,
    /// Saturation (1 = unchanged, 0 = greyscale).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub saturation: f32,
    /// -1 cool/blue .. +1 warm/orange.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub temperature: f32,
    /// -1 green .. +1 magenta.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tint: f32,
    #[serde(default, skip_serializing_if = "ToneCurves::is_identity")]
    pub curves: ToneCurves,
    /// 3D `.cube` LUT file (vault-relative or absolute).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lut: Option<String>,
}

impl Default for ColorGrade {
    fn default() -> Self {
        ColorGrade {
            exposure: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            temperature: 0.0,
            tint: 0.0,
            curves: ToneCurves::default(),
            lut: None,
        }
    }
}

fn is_one(v: &f32) -> bool {
    (*v - 1.0).abs() < 1e-6
}

impl ColorGrade {
    pub fn is_identity(&self) -> bool {
        self.exposure.abs() < 1e-6
            && (self.contrast - 1.0).abs() < 1e-6
            && (self.saturation - 1.0).abs() < 1e-6
            && self.temperature.abs() < 1e-6
            && self.tint.abs() < 1e-6
            && self.curves.is_identity()
            && self.lut.is_none()
    }

    /// Applies the grade in place to straight RGBA. `lut` must be the parsed
    /// LUT for `self.lut` (or `None`).
    pub fn apply(&self, rgba: &mut [u8], lut: Option<&Lut3D>) {
        if self.is_identity() {
            return;
        }
        let exp = 2.0f32.powf(self.exposure.clamp(-8.0, 8.0));
        let contrast = self.contrast.clamp(0.0, 4.0);
        let sat = self.saturation.clamp(0.0, 4.0);
        let temp = self.temperature.clamp(-1.0, 1.0);
        let tint = self.tint.clamp(-1.0, 1.0);
        let tr = 1.0 + temp * 0.25 + tint * 0.12;
        let tg = 1.0 - tint * 0.18;
        let tb = 1.0 - temp * 0.25 + tint * 0.12;
        for p in rgba.chunks_exact_mut(4) {
            let mut c = [
                p[0] as f32 / 255.0,
                p[1] as f32 / 255.0,
                p[2] as f32 / 255.0,
            ];
            // exposure + temperature/tint
            c[0] *= exp * tr;
            c[1] *= exp * tg.max(0.0);
            c[2] *= exp * tb.max(0.0);
            // contrast around 0.5
            for v in c.iter_mut() {
                *v = (*v - 0.5) * contrast + 0.5;
            }
            // curves
            if !self.curves.is_identity() {
                c = self.curves.eval([c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)]);
            }
            // saturation with Rec.709 luma
            let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            for v in c.iter_mut() {
                *v = luma + (*v - luma) * sat;
            }
            // 3D LUT last (clamped input)
            if let Some(lut) = lut {
                c = lut.sample(c);
            }
            for i in 0..3 {
                p[i] = (c[i].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
}

/// A 3D LUT parsed from an Adobe `.cube` file.
#[derive(Clone, Debug, PartialEq)]
pub struct Lut3D {
    pub size: usize,
    pub title: String,
    /// `[r, g, b]` entries, red varying fastest.
    pub data: Vec<[f32; 3]>,
}

impl Lut3D {
    pub fn from_cube(text: &str) -> Result<Lut3D, String> {
        let mut size: Option<usize> = None;
        let mut title = String::new();
        let mut data = Vec::new();
        for (ln, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let mut it = line.split_whitespace();
            let first = it.next().unwrap_or("");
            match first {
                "TITLE" => {
                    title = line[5..].trim().trim_matches('"').to_string();
                }
                "LUT_3D_SIZE" => {
                    let n = it
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .ok_or_else(|| format!("linha {}: LUT_3D_SIZE inválido", ln + 1))?;
                    if !(2..=129).contains(&n) {
                        return Err(format!("tamanho de LUT fora do intervalo suportado (2..129): {n}"));
                    }
                    size = Some(n);
                }
                "LUT_1D_SIZE" => {
                    return Err("LUT 1D não é suportada; use uma LUT 3D .cube".into());
                }
                "DOMAIN_MIN" | "DOMAIN_MAX" | "LUT_3D_INPUT_RANGE" => {}
                _ => {
                    let nums: Vec<f32> = line
                        .split_whitespace()
                        .filter_map(|s| s.parse::<f32>().ok())
                        .collect();
                    if nums.len() == 3 {
                        data.push([nums[0], nums[1], nums[2]]);
                    }
                }
            }
        }
        let n = size.ok_or("o .cube não declara LUT_3D_SIZE")?;
        if data.len() != n * n * n {
            return Err(format!("o .cube declara {n}³ = {} entradas, tem {}", n * n * n, data.len()));
        }
        Ok(Lut3D { size: n, title, data })
    }

    pub fn load(path: &Path) -> Result<Lut3D, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Lut3D::from_cube(&text)
    }

    fn at(&self, r: usize, g: usize, b: usize) -> [f32; 3] {
        let n = self.size;
        let i = r.min(n - 1) + g.min(n - 1) * n + b.min(n - 1) * n * n;
        self.data[i]
    }

    /// Trilinear sample of an RGB triple in 0..1.
    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        if n < 2 {
            return rgb;
        }
        let f = [
            rgb[0].clamp(0.0, 1.0) * (n - 1) as f32,
            rgb[1].clamp(0.0, 1.0) * (n - 1) as f32,
            rgb[2].clamp(0.0, 1.0) * (n - 1) as f32,
        ];
        let i0 = [f[0].floor() as usize, f[1].floor() as usize, f[2].floor() as usize];
        let t = [f[0] - i0[0] as f32, f[1] - i0[1] as f32, f[2] - i0[2] as f32];
        let idx = |off: [usize; 3]| [(i0[0] + off[0]).min(n - 1), (i0[1] + off[1]).min(n - 1), (i0[2] + off[2]).min(n - 1)];
        let lerp3 = |a: [f32; 3], b: [f32; 3], u: f32| [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u];
        let c = |dx: usize, dy: usize, dz: usize| {
            let p = idx([dx, dy, dz]);
            self.at(p[0], p[1], p[2])
        };
        let c00 = lerp3(c(0, 0, 0), c(1, 0, 0), t[0]);
        let c10 = lerp3(c(0, 1, 0), c(1, 1, 0), t[0]);
        let c01 = lerp3(c(0, 0, 1), c(1, 0, 1), t[0]);
        let c11 = lerp3(c(0, 1, 1), c(1, 1, 1), t[0]);
        let c0 = lerp3(c00, c10, t[1]);
        let c1 = lerp3(c01, c11, t[1]);
        lerp3(c0, c1, t[2])
    }
}

/// Loads the LUT a grade points at (relative paths resolve against `root`).
pub fn load_grade_lut(root: &Path, grade: &ColorGrade) -> Result<Option<Lut3D>, String> {
    let Some(rel) = &grade.lut else { return Ok(None) };
    if rel.trim().is_empty() {
        return Ok(None);
    }
    let p = Path::new(rel);
    let abs = if p.is_absolute() { p.to_path_buf() } else { root.join(p) };
    Ok(Some(Lut3D::load(&abs)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(c: [u8; 4]) -> Vec<u8> {
        c.to_vec()
    }

    #[test]
    fn ajustes_basicos_mudam_cor_preservando_alfa() {
        let mut p = px([100, 120, 140, 200]);
        ColorGrade::default().apply(&mut p, None);
        assert_eq!(p, vec![100, 120, 140, 200], "identidade não toca");

        let mut p = px([100, 100, 100, 255]);
        let g = ColorGrade { exposure: 1.0, ..Default::default() };
        g.apply(&mut p, None);
        assert!(p[0] > 180, "um stop dobra: {:?}", p);
        assert_eq!(p[3], 255);

        let mut p = px([200, 30, 30, 128]);
        ColorGrade { saturation: 0.0, ..Default::default() }.apply(&mut p, None);
        assert!(p[0] == p[1] && p[1] == p[2], "dessatura fica cinza: {:?}", p);
        assert_eq!(p[3], 128);

        let mut p = px([128, 128, 128, 255]);
        let g = ColorGrade { temperature: 1.0, ..Default::default() };
        g.apply(&mut p, None);
        assert!(p[0] > p[2], "quente puxa vermelho: {:?}", p);

        let mut p = px([50, 100, 150, 255]);
        let g = ColorGrade { contrast: 0.5, ..Default::default() };
        g.apply(&mut p, None);
        assert!(p[0] > 50 && p[2] < 150, "contraste menor aproxima do meio: {:?}", p);
    }

    #[test]
    fn curvas_e_lut_sao_aplicadas() {
        let mut p = px([100, 100, 100, 255]);
        let g = ColorGrade {
            curves: ToneCurves { master: vec![[0.0, 0.0], [0.5, 0.8], [1.0, 1.0]], ..Default::default() },
            ..Default::default()
        };
        g.apply(&mut p, None);
        assert!(p[0] > 150, "curva levanta o meio: {:?}", p);
        assert_eq!(eval_curve(&[[0.0, 0.0], [1.0, 0.5]], 1.0), 0.5);

        // a 2x2x2 identity LUT leaves colours untouched
        let mut cube = String::from("TITLE \"id\"\nLUT_3D_SIZE 2\n");
        for b in 0..=1 { for g in 0..=1 { for r in 0..=1 { cube.push_str(&format!("{r} {g} {b}\n")); } } }
        let lut = Lut3D::from_cube(&cube).unwrap();
        assert_eq!(lut.title, "id");
        assert_eq!(lut.sample([0.25, 0.5, 0.75]).iter().map(|v| (v * 100.0).round()).collect::<Vec<_>>(), vec![25.0, 50.0, 75.0]);
        let mut p = px([25, 128, 191, 255]);
        let g = ColorGrade { lut: Some("x.cube".into()), ..Default::default() };
        g.apply(&mut p, Some(&lut));
        assert!((p[0] as i32 - 25).abs() <= 1 && (p[1] as i32 - 128).abs() <= 1 && (p[2] as i32 - 191).abs() <= 1, "{p:?}");

        // a tint LUT: swap red and blue
        let mut cube2 = String::from("LUT_3D_SIZE 2\n");
        for b in 0..=1 { for g in 0..=1 { for r in 0..=1 { cube2.push_str(&format!("{b} {g} {r}\n")); } } }
        let lut2 = Lut3D::from_cube(&cube2).unwrap();
        let mut p = px([255, 0, 0, 255]);
        ColorGrade { lut: Some("s.cube".into()), ..Default::default() }.apply(&mut p, Some(&lut2));
        assert_eq!(p[0], 0);
        assert_eq!(p[2], 255);

        assert!(Lut3D::from_cube("LUT_3D_SIZE 2\n0 0 0\n").is_err());
        assert!(Lut3D::from_cube("LUT_1D_SIZE 4\n").is_err());
    }

    #[test]
    fn grade_serializa_e_carrega_lut_do_arquivo() {
        let d = tempfile::tempdir().unwrap();
        let mut cube = String::from("LUT_3D_SIZE 2\n");
        for b in 0..=1 { for g in 0..=1 { for r in 0..=1 { cube.push_str(&format!("{r} {g} {b}\n")); } } }
        std::fs::write(d.path().join("id.cube"), cube).unwrap();
        let g = ColorGrade { exposure: 0.5, lut: Some("id.cube".into()), ..Default::default() };
        let back: ColorGrade = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(back, g);
        assert!(load_grade_lut(d.path(), &g).unwrap().is_some());
        assert!(load_grade_lut(d.path(), &ColorGrade::default()).unwrap().is_none());
    }
}
