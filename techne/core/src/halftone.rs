//! The print filters: Photoshop's Halftone Pattern and Torn Edges.
//!
//! Halftone Pattern turns the picture's tones into a screen — concentric
//! rings, a lattice of dots or horizontal lines — painted with an ink and a
//! paper colour. Torn Edges cuts the tones into ink and paper along an
//! irregular, torn boundary, with a little grain, for the analog look.
//!
//! Both work over straight (not premultiplied) RGBA8 buffers and keep the
//! buffer's alpha: the filter paints inside the picture, never outside it.
//! `scale` multiplies every length in pixels, so the same settings read the
//! same on a thumbnail, on a preview and on the full picture.

use serde::{Deserialize, Serialize};

/// The kind of screen a halftone draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    /// Concentric rings that grow thinner as the tone grows lighter.
    Circle,
    /// A lattice of round dots, one per cell, as large as the cell is dark.
    #[default]
    Dot,
    /// Horizontal lines whose thickness follows the tone.
    Line,
}

impl Pattern {
    pub const ALL: [Pattern; 3] = [Pattern::Circle, Pattern::Dot, Pattern::Line];

    pub fn label(self) -> &'static str {
        match self {
            Pattern::Circle => "círculo",
            Pattern::Dot => "ponto",
            Pattern::Line => "linha",
        }
    }
}

/// The ink, the technical blue-black of the app's palette.
fn ink_default() -> [f32; 4] {
    [0.094, 0.094, 0.110, 1.0]
}

/// The paper, warm like the app's page.
fn paper_default() -> [f32; 4] {
    [0.965, 0.945, 0.894, 1.0]
}

fn size_default() -> f32 {
    10.0
}

fn contrast_default() -> f32 {
    35.0
}

/// Photoshop's Halftone Pattern: a screen of ink over paper.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Halftone {
    pub pattern: Pattern,
    /// The cell (or ring) pitch, in pixels of the picture at scale 1.
    pub size: f32,
    /// 0 keeps the tones as they are; 100 turns the picture almost binary.
    pub contrast: f32,
    /// The colour the screen prints (the "foreground colour").
    pub ink: [f32; 4],
    /// The colour of the paper under it (the "background colour").
    pub paper: [f32; 4],
}

impl Default for Halftone {
    fn default() -> Self {
        Halftone { pattern: Pattern::Dot, size: size_default(), contrast: contrast_default(), ink: ink_default(), paper: paper_default() }
    }
}

/// Photoshop's Torn Edges: ink and paper with a torn boundary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TornEdges {
    /// How much of the picture becomes ink (0–100): the tone threshold.
    pub balance: f32,
    /// 0 tears the edge finely; 50 makes big, smooth rips.
    pub smoothness: f32,
    /// 0 gives soft, painterly edges; 50 cuts them hard.
    pub contrast: f32,
    /// The ink colour of the dark side.
    pub ink: [f32; 4],
    /// The paper colour of the light side.
    pub paper: [f32; 4],
}

impl Default for TornEdges {
    fn default() -> Self {
        TornEdges { balance: 30.0, smoothness: 10.0, contrast: 20.0, ink: ink_default(), paper: paper_default() }
    }
}

/// One filter of a gallery. The order of the gallery is the order of the
/// passes: a halftone under a torn edge gets its silhouette ripped, and a
/// torn edge under a halftone gets screened.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "filter", rename_all = "snake_case")]
pub enum Print {
    Halftone { #[serde(default)] settings: Halftone },
    TornEdges { #[serde(default)] settings: TornEdges },
}

impl Print {
    pub fn label(&self) -> &'static str {
        match self {
            Print::Halftone { .. } => "retícula",
            Print::TornEdges { .. } => "bordas rasgadas",
        }
    }

    /// The ink and paper colours of the filter (for a gallery that glues one
    /// filter to the next).
    pub fn colors(&self) -> ([f32; 4], [f32; 4]) {
        match self {
            Print::Halftone { settings } => (settings.ink, settings.paper),
            Print::TornEdges { settings } => (settings.ink, settings.paper),
        }
    }

    pub fn set_colors(&mut self, ink: [f32; 4], paper: [f32; 4]) {
        match self {
            Print::Halftone { settings } => {
                settings.ink = ink;
                settings.paper = paper;
            }
            Print::TornEdges { settings } => {
                settings.ink = ink;
                settings.paper = paper;
            }
        }
    }

    /// Paints the filter over `rgba` (`w` × `h`, straight alpha). `scale`
    /// multiplies sizes so the same settings look the same at any preview
    /// resolution.
    pub fn apply(&self, rgba: &mut [u8], w: usize, h: usize, scale: f32) {
        match self {
            Print::Halftone { settings } => halftone(rgba, w, h, settings, scale),
            Print::TornEdges { settings } => torn_edges(rgba, w, h, settings, scale),
        }
    }
}

/// Applies every filter of a gallery in order.
pub fn apply_stack(rgba: &mut [u8], w: usize, h: usize, stack: &[Print], scale: f32) {
    for print in stack {
        print.apply(rgba, w, h, scale);
    }
}

// ── the halftone screen ────────────────────────────────────────────────────

pub fn halftone(rgba: &mut [u8], w: usize, h: usize, s: &Halftone, scale: f32) {
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return;
    }
    let pitch = (s.size * scale.max(0.01)).clamp(1.0, 512.0);
    let half = pitch * 0.5;
    // Contrast pushes the tones towards black and white before the screen
    // reads them; at 100 the screen is almost binary.
    let push = s.contrast.clamp(0.0, 100.0) / 100.0 * 6.0;
    let ink = rgb(s.ink);
    let paper = rgb(s.paper);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let aa = (pitch * 0.06).clamp(0.65, 1.4);
    for y in 0..h {
        let fy = y as f32 + 0.5;
        for x in 0..w {
            let i = (y * w + x) * 4;
            if rgba[i + 3] == 0 {
                continue;
            }
            let l = luma(rgba[i], rgba[i + 1], rgba[i + 2]);
            let l = ((l - 0.5) * (1.0 + push) + 0.5).clamp(0.0, 1.0);
            let dark = 1.0 - l;
            let cover = match s.pattern {
                Pattern::Dot => {
                    if dark >= 0.985 {
                        1.0
                    } else {
                        let gx = (x as f32 + 0.5) / pitch;
                        let gy = fy / pitch;
                        let dx = (gx - gx.floor() - 0.5) * pitch;
                        let dy = (gy - gy.floor() - 0.5) * pitch;
                        let radius = half * (dark * 4.0 / std::f32::consts::PI).sqrt();
                        let d = (dx * dx + dy * dy).sqrt() - radius;
                        (0.5 - d / aa).clamp(0.0, 1.0)
                    }
                }
                Pattern::Circle => {
                    let dx = (x as f32 + 0.5) - cx;
                    let dy = fy - cy;
                    let t = ((dx * dx + dy * dy).sqrt() / pitch).fract();
                    let edge = half * dark;
                    let dist = (t - 0.5).abs() * pitch;
                    (0.5 - (dist - edge) / aa).clamp(0.0, 1.0)
                }
                Pattern::Line => {
                    let t = (fy / pitch).fract();
                    let edge = half * dark;
                    let dist = (t - 0.5).abs() * pitch;
                    (0.5 - (dist - edge) / aa).clamp(0.0, 1.0)
                }
            };
            rgba[i] = mix(paper[0], ink[0], cover);
            rgba[i + 1] = mix(paper[1], ink[1], cover);
            rgba[i + 2] = mix(paper[2], ink[2], cover);
        }
    }
}

// ── the torn edge ──────────────────────────────────────────────────────────

pub fn torn_edges(rgba: &mut [u8], w: usize, h: usize, s: &TornEdges, scale: f32) {
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return;
    }
    let ink = rgb(s.ink);
    let paper = rgb(s.paper);
    let balance = s.balance.clamp(0.0, 100.0) / 100.0;
    let contrast = s.contrast.clamp(0.0, 50.0) / 50.0;
    // The rip is a smooth value noise; a larger cell makes longer, calmer
    // tears. `scale` keeps the rip the same size relative to the picture.
    let cell = (4.0 + s.smoothness.clamp(0.0, 50.0) * 0.55) * scale.max(0.02);
    let cell = cell.clamp(1.5, 1e6);
    let gw = (w as f32 / cell).ceil() as usize + 3;
    let gh = (h as f32 / cell).ceil() as usize + 3;
    let mut grid = vec![0f32; gw * gh];
    for (i, v) in grid.iter_mut().enumerate() {
        *v = hash01(i as u32 ^ 0x9e37_79b9);
    }
    // Bilinear sample with a smoothstep between the lattice points: rounded
    // blobs, not diamonds.
    let noise = |x: f32, y: f32| -> f32 {
        let gx = x / cell + 1.0;
        let gy = y / cell + 1.0;
        let x0 = (gx.floor() as isize).clamp(0, gw as isize - 2) as usize;
        let y0 = (gy.floor() as isize).clamp(0, gh as isize - 2) as usize;
        let tx = smooth(gx - gx.floor());
        let ty = smooth(gy - gy.floor());
        let a = grid[y0 * gw + x0];
        let b = grid[y0 * gw + x0 + 1];
        let c = grid[(y0 + 1) * gw + x0];
        let d = grid[(y0 + 1) * gw + x0 + 1];
        let top = a + (b - a) * tx;
        let bottom = c + (d - c) * tx;
        top + (bottom - top) * ty
    };
    // A soft edge at low contrast, a cut edge at high contrast.
    let edge = (0.015 + 0.32 * (1.0 - contrast) * (1.0 - contrast)).clamp(0.015, 0.4);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            if rgba[i + 3] == 0 {
                continue;
            }
            let l = luma(rgba[i], rgba[i + 1], rgba[i + 2]);
            let n = noise(x as f32, y as f32);
            // A pixel-scale grain breaks the boundary and gives the ink the
            // look of a cheap print.
            let grain = hash01((x as u32).wrapping_mul(73_856_093) ^ (y as u32).wrapping_mul(19_349_663)) - 0.5;
            let threshold = balance + (n - 0.5) * 0.55 + grain * 0.12;
            let m = l - threshold;
            let t = ((-m + edge) / (2.0 * edge)).clamp(0.0, 1.0);
            let cover = t * t * (3.0 - 2.0 * t);
            rgba[i] = mix(paper[0], ink[0], cover);
            rgba[i + 1] = mix(paper[1], ink[1], cover);
            rgba[i + 2] = mix(paper[2], ink[2], cover);
        }
    }
}

// ── small helpers ──────────────────────────────────────────────────────────

fn rgb(c: [f32; 4]) -> [u8; 3] {
    [(c[0].clamp(0.0, 1.0) * 255.0).round() as u8, (c[1].clamp(0.0, 1.0) * 255.0).round() as u8, (c[2].clamp(0.0, 1.0) * 255.0).round() as u8]
}

fn luma(r: u8, g: u8, b: u8) -> f32 {
    (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0
}

fn mix(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

/// A stable hash in 0..1: the same picture always prints the same.
fn hash01(v: u32) -> f32 {
    let mut h = v.wrapping_mul(0x9e37_79b1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16_777_215.0
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: usize, h: usize) -> Vec<u8> {
        let mut v = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let t = (x + y) as f32 / (w + h) as f32;
                let c = (t * 255.0) as u8;
                v[i] = c;
                v[i + 1] = c;
                v[i + 2] = c;
                v[i + 3] = 255;
            }
        }
        v
    }

    #[test]
    fn the_three_patterns_paint_ink_and_paper() {
        for pattern in Pattern::ALL {
            let mut px = gradient(96, 72);
            let s = Halftone { pattern, ink: [0.0, 0.2, 0.0, 1.0], paper: [1.0, 0.95, 0.85, 1.0], ..Default::default() };
            halftone(&mut px, 96, 72, &s, 1.0);
            let ink = rgb(s.ink);
            let paper = rgb(s.paper);
            let mut inks = 0;
            let mut papers = 0;
            for p in px.chunks_exact(4) {
                let c = [p[0], p[1], p[2]];
                if c == ink {
                    inks += 1;
                }
                if c == paper {
                    papers += 1;
                }
            }
            // both colours show, and the pattern has real detail
            assert!(inks > 50, "{pattern:?}: no ink");
            assert!(papers > 50, "{pattern:?}: no paper");
        }
    }

    #[test]
    fn a_halftone_never_paints_outside_the_picture() {
        let mut px = gradient(32, 32);
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            if i % 3 != 0 {
                p[3] = 0;
            }
        }
        let before: Vec<u8> = px.chunks_exact(4).map(|p| p[3]).collect();
        halftone(&mut px, 32, 32, &Halftone::default(), 1.0);
        let after: Vec<u8> = px.chunks_exact(4).map(|p| p[3]).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn torn_edges_paints_the_dark_side_with_ink() {
        let (w, h) = (64, 64);
        let mut px = gradient(w, h);
        let s = TornEdges { balance: 50.0, contrast: 50.0, smoothness: 0.0, ink: [0.0, 0.0, 0.0, 1.0], paper: [1.0, 1.0, 1.0, 1.0] };
        torn_edges(&mut px, w, h, &s, 1.0);
        let dark = px[((4) * w + 4) * 4];
        let light = px[((h - 5) * w + (w - 5)) * 4];
        assert!(dark < 40, "the dark corner should be inked, got {dark}");
        assert!(light > 215, "the light corner should be paper, got {light}");
        // the grain and the rip leave more than the two flat colours
        let tones = px.chunks_exact(4).filter(|p| p[0] > 20 && p[0] < 235).count();
        assert!(tones > 0);
    }

    #[test]
    fn a_torn_edge_keeps_the_alpha() {
        let mut px = gradient(40, 40);
        for p in px.chunks_exact_mut(4).skip(1).step_by(2) {
            p[3] = 0;
        }
        let before: Vec<u8> = px.chunks_exact(4).map(|p| p[3]).collect();
        torn_edges(&mut px, 40, 40, &TornEdges::default(), 1.0);
        let after: Vec<u8> = px.chunks_exact(4).map(|p| p[3]).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn the_scale_keeps_the_screen_consistent() {
        let mut a = gradient(120, 120);
        let mut b = gradient(60, 60);
        let s = Halftone { size: 8.0, contrast: 20.0, ..Default::default() };
        halftone(&mut a, 120, 120, &s, 1.0);
        halftone(&mut b, 60, 60, &s, 0.5);
        // A pixel in the middle of both should land on the same side of the
        // screen when the scale follows the picture size.
        let ia = a[(60 * 120 + 30) * 4] as i32;
        let ib = b[(30 * 60 + 15) * 4] as i32;
        assert!((ia - ib).abs() < 60, "{ia} vs {ib}");
    }

    #[test]
    fn a_gallery_round_trips_through_json() {
        let stack = vec![
            Print::Halftone { settings: Halftone { pattern: Pattern::Line, size: 4.0, ..Default::default() } },
            Print::TornEdges { settings: TornEdges::default() },
        ];
        let text = serde_json::to_string(&stack).unwrap();
        let back: Vec<Print> = serde_json::from_str(&text).unwrap();
        assert_eq!(back, stack);
    }
}
