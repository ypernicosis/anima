//! PMS-style A/B: judge a grown material against a reference scan, by numbers and by eye.
//!
//! Numbers: colour statistics, a band-pass energy spectrum (one band per octave) of the
//! albedo brightness and of the surface slope, and grain direction/strength. Eye: both lit by
//! the same low sun with their own normal and roughness maps, side by side.
use crate::field::{par_rows, Field};
use crate::material::{from_srgb, to_srgb, Material};
use std::path::Path;

/// The layers of a scan or a grown material, as loaded for judging.
#[derive(Debug, Clone)]
pub struct Layers {
    /// Side in texels.
    pub n: usize,
    /// Linear albedo.
    pub albedo: Vec<[f32; 3]>,
    /// Unit normals (GL).
    pub normal: Vec<[f32; 3]>,
    /// Roughness.
    pub rough: Field,
}

fn load_rgb(p: &Path) -> image::RgbImage {
    image::open(p).unwrap_or_else(|e| panic!("open {}: {e}", p.display())).to_rgb8()
}

impl Layers {
    /// Load `<stem>_diff_1k.*`, `_nor_gl_1k.*`, `_rough_1k.*` (jpg or png).
    pub fn load(dir: &Path, stem: &str) -> Layers {
        let find = |m: &str| {
            for ext in ["png", "jpg"] {
                let p = dir.join(format!("{stem}_{m}_1k.{ext}"));
                if p.exists() {
                    return p;
                }
            }
            panic!("missing {stem}_{m}_1k in {}", dir.display())
        };
        let d = load_rgb(&find("diff"));
        let nm = load_rgb(&find("nor_gl"));
        let r = load_rgb(&find("rough"));
        // Non-square scans (1 x 2 m bark): judge the top square.
        let n = d.width().min(d.height()) as usize;
        let sq = |im: image::RgbImage| if im.width() == im.height() { im } else { image::imageops::crop_imm(&im, 0, 0, n as u32, n as u32).to_image() };
        let (d, nm, r) = (sq(d), sq(nm), sq(r));
        let albedo = d.pixels().map(|p| [0, 1, 2].map(|i| from_srgb(p[i] as f32 / 255.0))).collect();
        let normal = nm
            .pixels()
            .map(|p| {
                let v = [0, 1, 2].map(|i| p[i] as f32 / 255.0 * 2.0 - 1.0);
                let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
                [v[0] / l, v[1] / l, v[2] / l]
            })
            .collect();
        let rough = Field { n, d: r.pixels().map(|p| p[0] as f32 / 255.0).collect() };
        Layers { n, albedo, normal, rough }
    }

    /// Box-filter down by an integer factor.
    pub fn shrink(&self, f: usize) -> Layers {
        let n = self.n / f;
        let mut albedo = vec![[0.0f32; 3]; n * n];
        let mut normal = vec![[0.0f32; 3]; n * n];
        let mut rough = vec![0.0f32; n * n];
        let w = 1.0 / (f * f) as f32;
        for y in 0..n {
            for x in 0..n {
                let o = y * n + x;
                for dy in 0..f {
                    for dx in 0..f {
                        let i = (y * f + dy) * self.n + x * f + dx;
                        for k in 0..3 {
                            albedo[o][k] += self.albedo[i][k] * w;
                            normal[o][k] += self.normal[i][k];
                        }
                        rough[o] += self.rough.d[i] * w;
                    }
                }
                let v = normal[o];
                let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
                normal[o] = v.map(|c| c / l);
            }
        }
        Layers { n, albedo, normal, rough: Field { n, d: rough } }
    }

    /// Layers of a grown material.
    pub fn from_material(m: &Material) -> Layers {
        Layers { n: m.n, albedo: m.albedo.clone(), normal: m.normals(), rough: m.rough.clone() }
    }

    /// Brightness field (linear luminance).
    pub fn lum(&self) -> Field {
        Field { n: self.n, d: self.albedo.iter().map(|c| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).collect() }
    }

    /// Rotate by `angle` radians about the centre (wrap sampling; scans tile).
    pub fn rotated(&self, angle: f32) -> Layers {
        let n = self.n;
        let (s, c) = angle.sin_cos();
        let h = n as f32 * 0.5;
        let src = |x: usize, y: usize| {
            let (dx, dy) = (x as f32 - h, y as f32 - h);
            let sx = c * dx - s * dy + h;
            let sy = s * dx + c * dy + h;
            ((sx.round() as i32).rem_euclid(n as i32) as usize, (sy.round() as i32).rem_euclid(n as i32) as usize)
        };
        let mut albedo = vec![[0.0; 3]; n * n];
        let mut normal = vec![[0.0; 3]; n * n];
        let mut rough = Field::new(n, 0.0);
        for y in 0..n {
            for x in 0..n {
                let (sx, sy) = src(x, y);
                let i = y * n + x;
                let j = sy * n + sx;
                albedo[i] = self.albedo[j];
                let v = self.normal[j];
                // Rotate the tangent-plane part of the normal with the image (GL: +y up = -row).
                normal[i] = [c * v[0] - s * v[1], s * v[0] + c * v[1], v[2]];
                rough.d[i] = self.rough.d[j];
            }
        }
        Layers { n, albedo, normal, rough }
    }

    /// Lit by a low sun (elevation 35 deg, from the upper left), looking straight down.
    pub fn lit(&self) -> Vec<[f32; 3]> {
        let n = self.n;
        let l = {
            let (el, az) = (35f32.to_radians(), 135f32.to_radians());
            [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()]
        };
        let v = [0.0, 0.0, 1.0f32];
        let hv = {
            let h = [l[0] + v[0], l[1] + v[1], l[2] + v[2]];
            let m = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt();
            [h[0] / m, h[1] / m, h[2] / m]
        };
        let mut out = vec![[0.0f32; 3]; n * n];
        par_rows(&mut out, n, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let i = y * n + x;
                let nn = self.normal[i];
                let ndl = (nn[0] * l[0] + nn[1] * l[1] + nn[2] * l[2]).max(0.0);
                let ndh = (nn[0] * hv[0] + nn[1] * hv[1] + nn[2] * hv[2]).max(0.0);
                let a = self.rough.d[i].clamp(0.05, 1.0).powi(2);
                let a2 = a * a;
                let dd = ndh * ndh * (a2 - 1.0) + 1.0;
                let ggx = a2 / (std::f32::consts::PI * dd * dd);
                let spec = 0.04 * ggx * ndl * 0.25;
                let sky = 0.25 * (0.5 + 0.5 * nn[2]);
                let c = self.albedo[i];
                *o = [0, 1, 2].map(|k| c[k] * (2.6 * ndl + sky) * 1.3 + spec * 2.6);
            }
        });
        out
    }
}

/// Energy per octave band (finest first) of a field, from a band-pass pyramid.
pub fn band_energy(f: &Field, bands: usize) -> Vec<f32> {
    let mut g = f.clone();
    let mut out = Vec::new();
    for _ in 0..bands {
        let b = g.blur(1, 2);
        let d = g.zip(&b, |a, b| a - b);
        let m = d.mean();
        out.push(d.d.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / d.d.len() as f32);
        if g.n <= 8 {
            break;
        }
        g = b.half();
    }
    out
}

/// Grain: dominant direction of features (radians, 0 = along y) and how strong it is (0..1).
pub fn grain(f: &Field) -> (f32, f32) {
    let g = f.blur(2, 2);
    let (mut xx, mut yy, mut xy) = (0.0f64, 0.0f64, 0.0f64);
    for y in 0..g.n as i32 {
        for x in 0..g.n as i32 {
            let gx = (g.at(x + 1, y) - g.at(x - 1, y)) as f64;
            let gy = (g.at(x, y + 1) - g.at(x, y - 1)) as f64;
            xx += gx * gx;
            yy += gy * gy;
            xy += gx * gy;
        }
    }
    // Gradient direction; features run perpendicular to it.
    let theta = 0.5 * (2.0 * xy).atan2(xx - yy);
    let coh = (((xx - yy).powi(2) + 4.0 * xy * xy).sqrt() / (xx + yy).max(1e-12)) as f32;
    (theta as f32, coh)
}

/// Statistics used to judge a material.
#[derive(Debug, Clone)]
pub struct Stats {
    /// Mean sRGB colour 0..255.
    pub mean_srgb: [f32; 3],
    /// Standard deviation of sRGB brightness 0..255.
    pub std_srgb: f32,
    /// Brightness band energies (dB), finest first.
    pub lum_bands: Vec<f32>,
    /// Slope band energies (dB), finest first.
    pub slope_bands: Vec<f32>,
    /// Mean surface tilt in degrees.
    pub mean_tilt: f32,
    /// Mean roughness.
    pub rough: f32,
    /// Grain strength 0..1.
    pub grain: f32,
}

/// Measure a material's layers.
pub fn stats(l: &Layers) -> Stats {
    let n = l.n as f32 * l.n as f32;
    let mut mean = [0.0f32; 3];
    for c in &l.albedo {
        for k in 0..3 {
            mean[k] += to_srgb(c[k]) * 255.0;
        }
    }
    let mean_srgb = mean.map(|v| v / n);
    let ls = Field { n: l.n, d: l.albedo.iter().map(|c| to_srgb(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) * 255.0).collect() };
    let m = ls.mean();
    let std_srgb = (ls.d.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / n).sqrt();
    let db = |v: Vec<f32>| v.into_iter().map(|e| 10.0 * e.max(1e-12).log10()).collect::<Vec<_>>();
    let lum_bands = db(band_energy(&ls, 8));
    let slope = Field { n: l.n, d: l.normal.iter().map(|v| (v[0] * v[0] + v[1] * v[1]).sqrt()).collect() };
    let slope_bands = db(band_energy(&slope, 8));
    let mean_tilt = l.normal.iter().map(|v| v[2].clamp(-1.0, 1.0).acos().to_degrees()).sum::<f32>() / n;
    let (_, g) = grain(&ls);
    Stats { mean_srgb, std_srgb, lum_bands, slope_bands, mean_tilt, rough: l.rough.mean(), grain: g }
}

/// RMS difference of two band curves in dB.
pub fn band_dist(a: &[f32], b: &[f32]) -> f32 {
    let k = a.len().min(b.len());
    (a.iter().zip(b).take(k).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / k as f32).sqrt()
}

/// Markdown rows comparing scan and synth.
pub fn report(name: &str, s: &Stats, r: &Stats) -> String {
    let f3 = |c: [f32; 3]| format!("{:.0} {:.0} {:.0}", c[0], c[1], c[2]);
    let bands = |b: &[f32]| b.iter().map(|v| format!("{v:.1}")).collect::<Vec<_>>().join(" ");
    let mut t = format!("### {name}\n\n| | scan | synth |\n|---|---|---|\n");
    t += &format!("| mean colour (sRGB) | {} | {} |\n", f3(r.mean_srgb), f3(s.mean_srgb));
    t += &format!("| brightness spread | {:.1} | {:.1} |\n", r.std_srgb, s.std_srgb);
    t += &format!("| mean tilt (deg) | {:.1} | {:.1} |\n", r.mean_tilt, s.mean_tilt);
    t += &format!("| roughness | {:.2} | {:.2} |\n", r.rough, s.rough);
    t += &format!("| grain strength | {:.2} | {:.2} |\n", r.grain, s.grain);
    t += &format!("| brightness bands dB (fine to coarse) | {} | {} |\n", bands(&r.lum_bands), bands(&s.lum_bands));
    t += &format!("| slope bands dB | {} | {} |\n", bands(&r.slope_bands), bands(&s.slope_bands));
    t += &format!(
        "\n**distance**: brightness spectrum {:.2} dB, slope spectrum {:.2} dB, colour {:.1}, tilt {:.1} deg\n",
        band_dist(&s.lum_bands, &r.lum_bands),
        band_dist(&s.slope_bands, &r.slope_bands),
        (0..3).map(|k| (s.mean_srgb[k] - r.mean_srgb[k]).powi(2)).sum::<f32>().sqrt(),
        (s.mean_tilt - r.mean_tilt).abs()
    );
    t
}

fn to_img(c: &[[f32; 3]], n: usize, lin: bool) -> image::RgbImage {
    image::RgbImage::from_fn(n as u32, n as u32, |x, y| {
        let v = c[y as usize * n + x as usize];
        image::Rgb([0, 1, 2].map(|k| ((if lin { to_srgb(v[k]) } else { v[k] }).clamp(0.0, 1.0) * 255.0 + 0.5) as u8))
    })
}

/// Side-by-side sheet: rows = lit, albedo, normal; left = scan, right = synth.
pub fn sheet(scan: &Layers, synth: &Layers, path: &Path, label: &str) {
    let n = scan.n.min(synth.n);
    let half = n / 2;
    let gap = 8u32;
    let w = 2 * half as u32 + gap;
    let h = 3 * half as u32 + 2 * gap;
    let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([18, 16, 20]));
    let shrink = |im: image::RgbImage| image::imageops::resize(&im, half as u32, half as u32, image::imageops::FilterType::Triangle);
    for (col, l) in [scan, synth].into_iter().enumerate() {
        let nv: Vec<[f32; 3]> = l.normal.iter().map(|v| v.map(|c| c * 0.5 + 0.5)).collect();
        let tiles = [to_img(&l.lit(), l.n, true), to_img(&l.albedo, l.n, true), to_img(&nv, l.n, false)];
        for (row, t) in tiles.into_iter().enumerate() {
            image::imageops::overlay(&mut img, &shrink(t), (col as u32 * (half as u32 + gap)) as i64, (row as u32 * (half as u32 + gap)) as i64);
        }
    }
    let _ = label;
    img.save(path).expect("save sheet");
}
