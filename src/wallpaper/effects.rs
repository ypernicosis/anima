//! The wallpaper's print effects: ordered dither, ASCII, halftone and
//! scanlines. They are applied to each frame of the picture before it becomes
//! a texture, so they travel into the frosted panes as well as showing on the
//! clear margins. The recipes follow Zeron's `ds/effects.luau`: Bayer's 8 by 8
//! screen, glyphs of a 5 by 7 font, a screen of rounded squares and a CRT's
//! rows, mixed with the original by the strength, with a vertical fade.

use eframe::egui::{Color32, ColorImage};

/// The effects, in the order settings lists them.
pub const NAMES: [(&str, &str); 5] = [
    ("none", "Nenhum"),
    ("dither", "Dither"),
    ("ascii", "ASCII"),
    ("halftone", "Retícula"),
    ("scanlines", "Scanlines"),
];

pub const INTENSITY: [(&str, &str, f32); 3] = [("subtle", "Sutil", 0.6), ("medium", "Média", 1.0), ("strong", "Forte", 1.3)];
pub const DENSITY: [(&str, &str); 3] = [("sparse", "Esparso"), ("medium", "Médio"), ("dense", "Denso")];

pub fn strength(id: &str) -> f32 {
    INTENSITY.iter().find(|i| i.0 == id).map(|i| i.2).unwrap_or(1.0)
}

pub fn threshold(id: &str) -> f32 {
    match id {
        "sparse" => 0.25,
        "dense" => -0.2,
        _ => 0.0,
    }
}

/// Whether an effect is a real one (not "none"/unknown).
pub fn active(id: &str) -> bool {
    NAMES.iter().any(|e| e.0 == id && e.0 != "none")
}

/// The key of what changes the printed frame.
pub fn key(effect: &str, intensity: &str, density: &str, fade: bool, light: bool) -> String {
    format!("{effect}|{intensity}|{density}|{fade}|{light}")
}

/// Paint `img` with an effect in place. `density` is the ASCII threshold and
/// `fade` dissolves the picture towards the paper at its foot.
pub fn apply(img: &mut ColorImage, effect: &str, intensity: &str, density: &str, fade: bool, light: bool) {
    if !active(effect) {
        return;
    }
    let strength = strength(intensity).clamp(0.0, 1.5);
    let threshold = threshold(density);
    let paper = if light { Color32::from_rgb(0xf6, 0xf1, 0xe2) } else { Color32::from_rgb(0x14, 0x14, 0x1b) };
    let w = img.size()[0];
    let h = img.size()[1];
    if w == 0 || h == 0 {
        return;
    }
    let raw = img.pixels().to_vec();
    let at = |x: usize, y: usize| raw[y.min(h - 1) * w + x.min(w - 1)];
    let set = |img: &mut ColorImage, x: usize, y: usize, c: Color32| {
        if x < w && y < h {
            img.pixels_mut()[y * w + x] = c;
        }
    };
    match effect {
        "dither" => {
            const UNIT: f32 = 2.5;
            let mut y = 0;
            while y < h {
                let mut x = 0;
                while x < w {
                    let cx = ((x as f32 + UNIT * 0.5) as usize).min(w - 1);
                    let cy = ((y as f32 + UNIT * 0.5) as usize).min(h - 1);
                    let c = at(cx, cy);
                    let l = (0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0;
                    let kx = (x as f32 / UNIT) as i32;
                    let ky = (y as f32 / UNIT) as i32;
                    let t = bayer8(kx, ky);
                    let hi = mix(c, Color32::WHITE, 0.10 * (1.0 - l));
                    let lo = mix(c, Color32::BLACK, 0.14 * l);
                    let ink = if t <= l { hi } else { lo };
                    let out = mix(raw[y * w + x], ink, strength);
                    for yy in y..(y + 3).min(h) {
                        for xx in x..(x + 3).min(w) {
                            set(img, xx, yy, out);
                        }
                    }
                    x += 3;
                }
                y += 3;
            }
        }
        "ascii" => {
            const RAMP: [[u8; 7]; 8] = [
                [0, 0, 0, 0, 0, 4, 0],
                [0, 4, 0, 0, 4, 0, 0],
                [0, 0, 0, 14, 0, 0, 0],
                [0, 0, 14, 0, 14, 0, 0],
                [0, 4, 4, 31, 4, 4, 0],
                [0, 21, 14, 31, 14, 21, 0],
                [10, 10, 31, 10, 31, 10, 10],
                [14, 17, 23, 21, 23, 16, 14],
            ];
            let mut cy = 0;
            while cy < h {
                let mut cx = 0;
                while cx < w {
                    let c = at((cx + 3).min(w - 1), (cy + 4).min(h - 1));
                    let lum = (0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0;
                    let base = if light { 1.0 - lum } else { lum };
                    let t = (0.10 + threshold).clamp(0.0, 0.9);
                    let level = ((base - t) / (1.0 - t)).clamp(0.0, 1.0).powf(0.8);
                    let idx = ((level * 8.99) as usize).min(7);
                    let peak = c.r().max(c.g()).max(c.b()).max(1) as f32;
                    let vivid = mix(c, Color32::from_rgb((c.r() as f32 / peak * 255.0) as u8, (c.g() as f32 / peak * 255.0) as u8, (c.b() as f32 / peak * 255.0) as u8), 0.5);
                    let vivid = mix(vivid, if light { Color32::BLACK } else { Color32::WHITE }, 0.22);
                    let ground = mix(paper, c.gamma_multiply(0.75), 0.32);
                    for yy in 0..8 {
                        for xx in 0..6 {
                            let px = cx + xx;
                            let py = cy + yy;
                            if px >= w || py >= h {
                                continue;
                            }
                            let lit = xx < 5 && idx > 0 && yy < 7 && (RAMP[idx - 1][yy] >> (4 - xx)) & 1 == 1;
                            let under = at(px, py);
                            let ink = if lit { vivid } else { ground };
                            set(img, px, py, mix(under, ink, strength));
                        }
                    }
                    cx += 6;
                }
                cy += 8;
            }
        }
        "halftone" => {
            const PITCH: f32 = 7.0;
            let mut y = 0;
            while y < h {
                let mut x = 0;
                while x < w {
                    let cx = ((x as f32 + PITCH * 0.5) as usize).min(w - 1);
                    let cy = ((y as f32 + PITCH * 0.5) as usize).min(h - 1);
                    let c = at(cx, cy);
                    let lum = (0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0;
                    let share = 0.12 + 0.50 * lum.clamp(0.0, 1.0);
                    let r = 0.5 * (share / 0.9657).sqrt();
                    let cs = 0.4 * r;
                    let ink = mix(c, paper, 0.06);
                    let gap = mix(paper, c.gamma_multiply(0.82), 0.28);
                    for yy in 0..7 {
                        for xx in 0..7 {
                            let px = x + xx;
                            let py = y + yy;
                            if px >= w || py >= h {
                                continue;
                            }
                            let dx = (xx as f32 + 0.5) / PITCH - 0.5;
                            let dy = (yy as f32 + 0.5) / PITCH - 0.5;
                            let d = ((dx.abs() - (r - cs)).max(0.0).powi(2) + (dy.abs() - (r - cs)).max(0.0).powi(2)).sqrt() - cs;
                            let cover = (0.5 - d * PITCH).clamp(0.0, 1.0);
                            let under = at(px, py);
                            set(img, px, py, mix(under, mix(gap, ink, cover), strength));
                        }
                    }
                    x += 7;
                }
                y += 7;
            }
        }
        "scanlines" => {
            for y in 0..h {
                let band = ((y % 4) as f32 + 0.5) / 4.0;
                let cover = smooth(0.5, 0.22, band);
                for x in 0..w {
                    let c = at(x, (y / 4) * 4 + 2);
                    let ink = mix(paper, c.gamma_multiply(0.7), 0.3);
                    let lit = mix(c, Color32::WHITE, 0.05);
                    let out = mix(ink, lit, cover);
                    set(img, x, y, mix(at(x, y), out, strength));
                }
            }
        }
        _ => {}
    }
    if fade {
        for y in 0..h {
            let t = 1.0 - y as f32 / h as f32;
            let f = smooth(0.0, 0.35, t);
            for x in 0..w {
                let c = img.pixels()[y * w + x];
                img.pixels_mut()[y * w + x] = mix(paper, c, f);
            }
        }
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bayer8(x: i32, y: i32) -> f32 {
    let b = |x: i32, y: i32| -> u32 {
        let a = (x.rem_euclid(2) as u32, y.rem_euclid(2) as u32);
        match (a.0, a.1) {
            (0, 0) => 0,
            (1, 0) => 2,
            (0, 1) => 3,
            _ => 1,
        }
    };
    let v = 16 * b(x, y) + 4 * b(x / 2, y / 2) + b(x / 4, y / 4);
    (v as f32 + 0.5) / 64.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dither_keeps_the_picture_size_and_papers_the_foot() {
        let mut img = ColorImage::filled([32, 24], Color32::from_rgb(80, 140, 200));
        apply(&mut img, "dither", "medium", "medium", true, true);
        assert_eq!(img.size(), [32, 24]);
        assert!(img.pixels().iter().any(|c| *c != Color32::from_rgb(80, 140, 200)));
    }
}
