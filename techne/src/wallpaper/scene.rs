//! The built-in animated backdrops: low-resolution pixel scenes drawn by hand,
//! scaled up with nearest-neighbour filtering. They follow the clock (or a
//! short cycle), drift with the pointer and keep repainting at a calm 12 fps,
//! like the animated themes of the Claude app.
//!
//! Everything here is original: no image files, no network, deterministic
//! shapes. A scene is a `ColorImage` regenerated only when it is due.

use super::parallax;
use eframe::egui::{Color32, ColorImage};
use std::time::Instant;

pub const SCENES: [(&str, &str, &str); 22] = [
    ("theme-halftone-dawn", "Alvorada em retícula", "A cena oficial Halftone Dawn do theme-examples do Claude."),
    ("theme-halftone-dusk", "Crepúsculo em retícula", "A versão noturna oficial do Halftone Dawn."),
    ("shire", "Condado", "A toca na colina, a árvore do balanço e o céu em retícula do Condado."),
    ("z-violet-dusk", "Crepúsculo violeta", "Camadas do Zeron sob um céu violeta."),
    ("z-aurora", "Aurora do Zeron", "A aurora em camadas do Zeron."),
    ("z-blossom", "Florescimento", "Um jardim em camadas do Zeron."),
    ("z-lighthouse", "Farol", "O farol e o mar em camadas do Zeron."),
    ("z-canyon", "Cânion", "O cânion em quatro camadas do Zeron."),
    ("z-lotus", "Lótus", "Lótus e água parada, do Zeron."),
    ("z-icebergs", "Icebergs", "Icebergs ao crepúsculo, do Zeron."),
    ("z-wheat", "Trigo", "Um campo de trigo ao vento, do Zeron."),
    ("z-volcano", "Vulcão", "Um vulcão em camadas, do Zeron."),
    ("z-terraces", "Terraços", "Terraços de arroz, do Zeron."),
    ("z-surf", "Surf", "A onda e a praia, do Zeron."),
    ("z-saturnine", "Saturnino", "Um planeta e suas camadas, do Zeron."),
    ("z-rooftops", "Telhados", "Telhados ao entardecer, do Zeron."),
    ("z-station", "Estação", "A estação e a via, do Zeron."),
    ("koi", "Lago de carpas", "Um lago visto de cima: carpas, vitórias-régias e ondulações."),
    ("dunes", "Dunas", "Dunas em dither sob um sol terracota, impressas em papel de areia."),
    ("colina", "Colina", "Um vale pastoril que amanhece, anoitece e acende as janelas."),
    ("aurora", "Aurora", "Montanhas nevadas sob uma aurora que respira."),
    ("vale", "Vale", "Um lago quieto, névoa e vagalumes sob a lua."),
];

pub fn label(id: &str) -> &'static str {
    SCENES.iter().find(|s| s.0 == id).map(|s| s.1).unwrap_or(SCENES[0].1)
}

pub fn known(id: &str) -> bool {
    SCENES.iter().any(|s| s.0 == id)
}

/// 12 fps: a backdrop may move, but it must not cost a core.
pub const FRAME: std::time::Duration = std::time::Duration::from_millis(83);

pub struct Renderer {
    pub id: String,
    image: ColorImage,
    size: [usize; 2],
    last: Option<Instant>,
    parallax: Option<parallax::Scene>,
    official: Option<&'static [u8]>,
}

impl Renderer {
    pub fn new(id: &str) -> Self {
        let id = if known(id) { id } else { SCENES[0].0 };
        let parallax = parallax::Scene::new(id);
        let official = match id {
            "theme-halftone-dawn" => Some(include_bytes!("../../assets/theme-examples/halftone-dawn.svg").as_slice()),
            "theme-halftone-dusk" => Some(include_bytes!("../../assets/theme-examples/halftone-dusk.svg").as_slice()),
            _ => None,
        };
        Self { id: id.to_string(), image: ColorImage::filled([2, 2], Color32::BLACK), size: [0, 0], last: None, parallax, official }
    }

    pub fn due(&self) -> bool {
        self.last.is_none_or(|t| t.elapsed() >= FRAME)
    }

    /// `hour` is 0..24; `time` is seconds since the wallpaper started (for the
    /// drift); `parallax` is the eased pointer offset in -1..1 points.
    pub fn render(&mut self, aspect: f32, time: f32, hour: f32, parallax: [f32; 2]) -> &ColorImage {
        let official = self.official.is_some();
        let w = if official { 720usize } else if self.id == "shire" { 512usize } else { 384usize };
        let h = ((w as f32 / aspect.max(0.35)).round() as usize).clamp(200, if w > 500 { 620 } else if w > 400 { 560 } else { 460 });
        if let Some(svg) = self.official {
            if self.size != [w, h] || self.image.resolution() != [w, h] {
                if let Some(img) = rasterize(svg, w, h) {
                    self.image = img;
                }
            }
            self.size = [w, h];
            self.last = Some(Instant::now());
            return &self.image;
        }
        if let Some(p) = &self.parallax {
            self.image = p.render(w, h, time, parallax);
            self.size = [w, h];
            self.last = Some(Instant::now());
            return &self.image;
        }
        if self.size != [w, h] {
            self.image = ColorImage::filled([w, h], Color32::BLACK);
            self.size = [w, h];
        }
        let mut c = Canvas::new(w, h);
        match self.id.as_str() {
            "aurora" => aurora(&mut c, time, parallax),
            "vale" => vale(&mut c, time, parallax),
            "shire" => shire(&mut c, time, hour, parallax),
            "koi" => koi(&mut c, time, hour, parallax),
            "dunes" => dunes(&mut c, time, parallax),
            _ => colina(&mut c, time, hour, parallax),
        }
        paint_into(&c, &mut self.image);
        self.last = Some(Instant::now());
        &self.image
    }
}

// ── canvases and primitives ────────────────────────────────────────────────

const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

#[derive(Clone, Copy)]
struct Rgb(f32, f32, f32);

impl Rgb {
    fn of(c: Color32) -> Self {
        Self(c.r() as f32, c.g() as f32, c.b() as f32)
    }
    fn color(self) -> Color32 {
        Color32::from_rgb(self.0.clamp(0.0, 255.0) as u8, self.1.clamp(0.0, 255.0) as u8, self.2.clamp(0.0, 255.0) as u8)
    }
    fn mix(self, o: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        Rgb(self.0 + (o.0 - self.0) * t, self.1 + (o.1 - self.1) * t, self.2 + (o.2 - self.2) * t)
    }
    fn mul(self, f: f32) -> Rgb {
        Rgb(self.0 * f, self.1 * f, self.2 * f)
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    Rgb::of(a).mix(Rgb::of(b), t).color()
}

fn shade(c: Color32, f: f32) -> Color32 {
    Rgb::of(c).mul(f).color()
}

fn hash(mut n: u32) -> u32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb_352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846c_a68b);
    n ^= n >> 16;
    n
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<Color32>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![Color32::BLACK; w * h] }
    }

    fn set(&mut self, x: i32, y: i32, c: Color32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize] = c;
        }
    }

    fn blend(&mut self, x: i32, y: i32, c: Color32, a: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return;
        }
        let i = y as usize * self.w + x as usize;
        self.px[i] = mix(self.px[i], c, a.clamp(0.0, 1.0));
    }

    fn get(&self, x: usize, y: usize) -> Color32 {
        self.px[y * self.w + x]
    }

    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Color32) {
        let (x0, y0, x1, y1) = (x0.floor() as i32, y0.floor() as i32, x1.ceil() as i32, y1.ceil() as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                self.set(x, y, c);
            }
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, c: Color32) {
        let r2 = r * r;
        for y in (cy - r).floor() as i32..=(cy + r).ceil() as i32 {
            let dy = y as f32 + 0.5 - cy;
            let dx = (r2 - dy * dy).max(0.0).sqrt();
            for x in (cx - dx).floor() as i32..=(cx + dx).ceil() as i32 {
                self.set(x, y, c);
            }
        }
    }

    fn disc_blend(&mut self, cx: f32, cy: f32, r: f32, c: Color32, a: f32) {
        let r2 = r * r;
        for y in (cy - r).floor() as i32..=(cy + r).ceil() as i32 {
            let dy = y as f32 + 0.5 - cy;
            let dx = (r2 - dy * dy).max(0.0).sqrt();
            for x in (cx - dx).floor() as i32..=(cx + dx).ceil() as i32 {
                self.blend(x, y, c, a);
            }
        }
    }

    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Color32) {
        for y in (cy - ry).floor() as i32..=(cy + ry).ceil() as i32 {
            let dy = (y as f32 + 0.5 - cy) / ry.max(0.5);
            if dy.abs() > 1.0 {
                continue;
            }
            let dx = rx * (1.0 - dy * dy).max(0.0).sqrt();
            for x in (cx - dx).floor() as i32..=(cx + dx).ceil() as i32 {
                self.set(x, y, c);
            }
        }
    }

    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Color32) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            self.set((x0 + dx * t).round() as i32, (y0 + dy * t).round() as i32, c);
        }
    }

    /// A dithered vertical gradient: banding is part of the pixel-art look.
    fn sky(&mut self, top: Color32, bottom: Color32, y0: usize, y1: usize) {
        let y1 = y1.min(self.h);
        for y in y0..y1 {
            let t = (y - y0) as f32 / (y1 - y0).max(1) as f32;
            let c = mix(top, bottom, t);
            let b = (BAYER[y % 4][0] as f32 + 0.5) / 16.0;
            let q = |v: u8| {
                let s = v as f32 / 7.0;
                let f = s.fract();
                let base = (s.floor() * 7.0) as u8;
                if f > b { (base as f32 + 7.0).min(255.0) as u8 } else { base }
            };
            let row = Color32::from_rgb(q(c.r()), q(c.g()), q(c.b()));
            for x in 0..self.w {
                self.px[y * self.w + x] = row;
            }
        }
    }

    fn hill(&mut self, base: f32, amp: f32, freq: f32, phase: f32, c: Color32, rim: Color32) {
        for x in 0..self.w {
            let fx = x as f32 / self.w as f32;
            let y = base + (fx * freq + phase).sin() * amp + (fx * freq * 2.3 + phase * 1.7).sin() * amp * 0.32;
            let y0 = y.round() as i32;
            if y0 >= 0 && (y0 as usize) < self.h {
                self.set(x as i32, y0, rim);
            }
            for yy in (y0 + 1).max(0)..self.h as i32 {
                self.set(x as i32, yy, c);
            }
        }
    }

    fn stars(&mut self, count: usize, alpha: f32, time: f32) {
        if alpha <= 0.01 {
            return;
        }
        for i in 0..count {
            let h = hash((i as u32).wrapping_mul(2654435761).wrapping_add(17));
            let x = (h % 10_000) as f32 / 10_000.0 * self.w as f32;
            let y = ((h / 10_000) % 6_000) as f32 / 6_000.0 * self.h as f32 * 0.62;
            let tw = 0.65 + 0.35 * ((time * 0.7 + i as f32 * 1.9).sin() * 0.5 + 0.5);
            let a = alpha * tw;
            let c = if i % 17 == 0 { Color32::from_rgb(0xff, 0xe6, 0xb0) } else { Color32::WHITE };
            self.set(x as i32, y as i32, mix(self.get(x as usize, y as usize), c, a));
            if i % 23 == 0 {
                self.blend(x as i32 + 1, y as i32, c, a * 0.35);
                self.blend(x as i32 - 1, y as i32, c, a * 0.35);
                self.blend(x as i32, y as i32 + 1, c, a * 0.35);
                self.blend(x as i32, y as i32 - 1, c, a * 0.35);
            }
        }
    }

    fn sun(&mut self, x: f32, y: f32, r: f32, c: Color32, glow: f32) {
        for k in (1..=5).rev() {
            self.disc_blend(x, y, r + k as f32 * 2.4, c, glow * 0.035 * (6 - k) as f32);
        }
        self.disc(x, y, r, c);
        self.disc_blend(x - r * 0.22, y - r * 0.22, r * 0.72, mix(c, Color32::WHITE, 0.5), 0.55);
    }

    fn cloud(&mut self, x: f32, y: f32, s: f32, c: Color32, shadow: Color32) {
        let puffs = [(0.0, 0.0, 1.0), (0.85, 0.08, 0.78), (-0.9, 0.12, 0.72), (0.35, -0.24, 0.68), (-0.4, -0.12, 0.58)];
        for (dx, dy, r) in puffs {
            self.ellipse(x + dx * s, y + dy * s, s * r, s * 0.45 * r, shadow);
        }
        for (dx, dy, r) in puffs {
            self.ellipse(x + dx * s, y + dy * s - s * 0.10, s * r * 0.94, s * 0.40 * r, c);
        }
    }

    fn vignette(&mut self, strength: f32) {
        let (w, h) = (self.w as f32, self.h as f32);
        for y in 0..self.h {
            for x in 0..self.w {
                let dx = (x as f32 / w - 0.5) * 2.0;
                let dy = (y as f32 / h - 0.5) * 2.0;
                let d = (dx * dx + dy * dy).sqrt();
                let a = ((d - 0.75) * strength).clamp(0.0, 0.45);
                if a > 0.0 {
                    let i = y * self.w + x;
                    self.px[i] = mix(self.px[i], Color32::BLACK, a);
                }
            }
        }
    }

    /// A thin ring: distance from a centre within half a pixel of `r`.
    fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, c: Color32, a: f32) {
        let r0 = (r - width).max(0.0);
        let r1 = r + width;
        for y in (cy - r1).floor() as i32..=(cy + r1).ceil() as i32 {
            for x in (cx - r1).floor() as i32..=(cx + r1).ceil() as i32 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                if d >= r0 && d <= r1 {
                    self.blend(x, y, c, a);
                }
            }
        }
    }

    /// A faint square lattice, the printed grid of the reference scenes.
    fn lattice(&mut self, step: usize, a: f32) {
        for y in 0..self.h {
            for x in 0..self.w {
                if x % step == 0 || y % step == 0 {
                    let i = y * self.w + x;
                    self.px[i] = mix(self.px[i], Color32::WHITE, a * 0.5);
                } else if (x + y) % (step * 2) == 0 {
                    let i = y * self.w + x;
                    self.px[i] = mix(self.px[i], Color32::BLACK, a * 0.35);
                }
            }
        }
    }
}

fn paint_into(c: &Canvas, out: &mut ColorImage) {
    if out.resolution() != [c.w, c.h] {
        *out = ColorImage::filled([c.w, c.h], Color32::BLACK);
    }
    out.pixels_mut().copy_from_slice(&c.px);
}

// ── the clock and the light ────────────────────────────────────────────────

struct Light {
    sky_top: Color32,
    sky_bottom: Color32,
    stars: f32,
    sun: f32,
    ambient: f32,
    warm: f32,
}

fn light_at(hour: f32) -> Light {
    // keyframes: hour, top, bottom, stars, sun, ambient, warm
    const KEY: [(f32, u32, u32, f32, f32, f32, f32); 8] = [
        (0.0, 0x0b1026, 0x1c2542, 1.0, 0.0, 0.05, 0.0),
        (5.0, 0x182043, 0x9c5560, 0.55, 0.08, 0.12, 1.0),
        (7.0, 0x86aecf, 0xf4d4ae, 0.0, 0.85, 0.62, 1.0),
        (12.0, 0x7cb4d7, 0xd7e9ea, 0.0, 1.0, 1.0, 0.25),
        (16.5, 0x88a8c8, 0xefd29b, 0.0, 0.85, 0.85, 1.0),
        (19.0, 0x3c4268, 0xd07a61, 0.3, 0.5, 0.32, 1.0),
        (21.0, 0x0e1531, 0x2b3554, 0.85, 0.0, 0.06, 0.0),
        (24.0, 0x0b1026, 0x1c2542, 1.0, 0.0, 0.05, 0.0),
    ];
    let h = hour.rem_euclid(24.0);
    let mut a = KEY[0];
    let mut b = KEY[KEY.len() - 1];
    for i in 0..KEY.len() - 1 {
        if h >= KEY[i].0 && h <= KEY[i + 1].0 {
            a = KEY[i];
            b = KEY[i + 1];
            break;
        }
    }
    let t = ((h - a.0) / (b.0 - a.0).max(0.001)).clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    let top = Color32::from_rgb((a.1 >> 16) as u8, (a.1 >> 8) as u8, a.1 as u8);
    let bot = Color32::from_rgb((a.2 >> 16) as u8, (a.2 >> 8) as u8, a.2 as u8);
    let top2 = Color32::from_rgb((b.1 >> 16) as u8, (b.1 >> 8) as u8, b.1 as u8);
    let bot2 = Color32::from_rgb((b.2 >> 16) as u8, (b.2 >> 8) as u8, b.2 as u8);
    Light {
        sky_top: mix(top, top2, s),
        sky_bottom: mix(bot, bot2, s),
        stars: a.3 + (b.3 - a.3) * s,
        sun: a.4 + (b.4 - a.4) * s,
        ambient: a.5 + (b.5 - a.5) * s,
        warm: a.6 + (b.6 - a.6) * s,
    }
}

fn sun_pos(hour: f32, w: f32, _h: f32) -> Option<(f32, f32, f32)> {
    let h = hour.rem_euclid(24.0);
    // the sun rises at 6 and sets at 18; the moon takes the other half
    let (start, end, is_sun) = if (6.0..18.0).contains(&h) { (6.0, 18.0, true) } else if h >= 18.0 { (18.0, 30.0, false) } else { (-6.0, 6.0, false) };
    let t = (h - start) / (end - start);
    let x = w * (0.10 + 0.80 * t);
    let y = h * (0.55 - 0.34 * (t * std::f32::consts::PI).sin());
    Some((x, y, if is_sun { 1.0 } else { -1.0 }))
}

fn pointer(a: [f32; 2], depth: f32) -> (f32, f32) {
    (a[0].clamp(-1.0, 1.0) * depth, a[1].clamp(-1.0, 1.0) * depth)
}

// ── Colina ─────────────────────────────────────────────────────────────────

fn colina(c: &mut Canvas, time: f32, hour: f32, par: [f32; 2]) {
    let (w, h) = (c.w as f32, c.h as f32);
    let l = light_at(hour);
    let (px, py) = pointer(par, 0.006);
    c.sky(l.sky_top, l.sky_bottom, 0, h as usize);
    c.stars(70, l.stars, time);
    // the sun by day, the moon by night
    if let Some((sx, sy, kind)) = sun_pos(hour, w, h) {
        let x = sx + px * w;
        if kind > 0.0 {
            c.sun(x, sy, w * 0.030, mix(Color32::from_rgb(0xff, 0xf2, 0xcf), Color32::from_rgb(0xff, 0xd2, 0x7a), l.warm), l.sun);
        } else {
            moon(c, x, sy, w * 0.024, Color32::from_rgb(0xea, 0xee, 0xe2), 0.8 * (1.0 - l.ambient * 0.5));
        }
    }
    // clouds: two depths, both drifting slowly
    let cloud_c = mix(Color32::from_rgb(0xf6, 0xf0, 0xe2), l.sky_top, 0.30 + 0.35 * (1.0 - l.ambient));
    let cloud_s = mix(Color32::from_rgb(0xcf, 0xc8, 0xbb), l.sky_bottom, 0.35);
    for i in 0..5 {
        let speed = 0.0035 + i as f32 * 0.0012;
        let span = w + 160.0;
        let x = ((i as f32 * 137.0 + time * speed * 60.0 + px * w * 1.6) % span) - 80.0;
        let y = h * (0.12 + (i as f32 * 0.097) % 0.22);
        let s = w * (0.035 + (i as f32 * 0.011) % 0.028);
        c.cloud(x, y + py * h * 1.2, s, cloud_c, cloud_s);
    }
    // far hills, with a pale rim where the light lands
    let far = mix(Color32::from_rgb(0x9d, 0xb7, 0x93), mix(l.sky_top, Color32::from_rgb(0x26, 0x36, 0x3b), 0.65), 1.0 - l.ambient * 0.8);
    let mid = mix(Color32::from_rgb(0x7f, 0xa2, 0x70), Color32::from_rgb(0x1d, 0x2c, 0x31), 1.0 - l.ambient * 0.75);
    let near = mix(Color32::from_rgb(0x5f, 0x85, 0x55), Color32::from_rgb(0x14, 0x22, 0x26), 1.0 - l.ambient * 0.7);
    let ridge = mix(Color32::from_rgb(0x8d, 0xa6, 0x91), mix(l.sky_top, Color32::from_rgb(0x2a, 0x36, 0x3c), 0.55), 1.0 - l.ambient * 0.7);
    c.hill(h * 0.48 + py * h * 0.2, h * 0.022, 4.2, 2.6, ridge, mix(ridge, Color32::WHITE, 0.12 * l.ambient));
    c.hill(h * 0.56 + py * h * 0.3, h * 0.035, 2.6, 0.7, far, mix(far, Color32::WHITE, 0.16 * l.ambient));
    c.hill(h * 0.64 + py * h * 0.5, h * 0.055, 1.8, 2.2, mid, mix(mid, Color32::WHITE, 0.10 * l.ambient));
    // a path and a small cottage on the left
    let ground = h * 0.63;
    let door = mix(Color32::from_rgb(0x3a, 0x5a, 0x3b), Color32::from_rgb(0x12, 0x1a, 0x1c), 1.0 - l.ambient * 0.7);
    let wall = mix(Color32::from_rgb(0xd8, 0xc9, 0xab), Color32::from_rgb(0x2d, 0x2f, 0x33), 1.0 - l.ambient * 0.75);
    let roof = mix(Color32::from_rgb(0x7a, 0x54, 0x3b), Color32::from_rgb(0x20, 0x20, 0x26), 1.0 - l.ambient * 0.7);
    let stone = mix(Color32::from_rgb(0xb9, 0xb0, 0x9d), Color32::from_rgb(0x2a, 0x2c, 0x2f), 1.0 - l.ambient * 0.7);
    let hx = w * 0.17 + px * w * 2.2;
    let hy = ground - h * 0.075;
    let hw = w * 0.050;
    c.rect(hx - hw, hy, hx + hw, ground, wall);
    // stone base and a chimney
    c.rect(hx - hw, ground - h * 0.012, hx + hw, ground, stone);
    c.rect(hx + hw * 0.38, hy - h * 0.085, hx + hw * 0.62, hy - h * 0.050, stone);
    // the roof: a filled triangle with a dark eave
    let rh = h * 0.060;
    for yy in (hy - rh) as i32..hy as i32 {
        let t = (hy - yy as f32) / rh.max(1.0);
        let half = hw * (1.15 - 0.85 * t);
        for xx in (hx - half) as i32..=(hx + half) as i32 {
            c.set(xx, yy, roof);
        }
    }
    c.rect(hx - hw * 1.15, hy - h * 0.007, hx + hw * 1.15, hy, shade(roof, 0.72));
    c.rect(hx - hw * 0.86, hy - h * 0.004, hx + hw * 0.86, hy, shade(wall, 1.08));
    // round door and two windows
    c.rect(hx - w * 0.013, ground - h * 0.045, hx + w * 0.013, ground - h * 0.003, door);
    c.disc(hx, ground - h * 0.038, w * 0.0135, door);
    c.disc(hx, ground - h * 0.038, w * 0.0135, door);
    let lit = (1.0 - l.ambient).clamp(0.0, 1.0);
    let window_c = mix(Color32::from_rgb(0x3b, 0x3a, 0x33), Color32::from_rgb(0xff, 0xca, 0x77), lit);
    c.rect(hx - hw * 0.74, ground - h * 0.061, hx - hw * 0.48, ground - h * 0.047, window_c);
    c.rect(hx + hw * 0.48, ground - h * 0.061, hx + hw * 0.74, ground - h * 0.047, window_c);
    if lit > 0.1 {
        c.disc_blend(hx - hw * 0.61, ground - h * 0.054, w * 0.012, Color32::from_rgb(0xff, 0xd9, 0x94), 0.12 * lit);
        c.disc_blend(hx + hw * 0.61, ground - h * 0.054, w * 0.012, Color32::from_rgb(0xff, 0xd9, 0x94), 0.12 * lit);
    }
    // smoke: a few puffs that rise from the chimney and vanish
    let smoke = mix(Color32::from_rgb(0xd8, 0xd6, 0xcf), Color32::from_rgb(0x3a, 0x40, 0x4a), 1.0 - l.ambient * 0.6);
    for i in 0..8 {
        let t = fract(time * 0.050 + i as f32 / 8.0);
        let x = hx + hw * 0.50 + t * w * 0.045 + (t * 9.0 + i as f32).sin() * w * 0.007;
        let y = hy - h * 0.088 - t * h * 0.16;
        c.disc_blend(x, y, w * (0.005 + t * 0.010), smoke, (1.0 - t) * 0.42 * (0.35 + l.ambient * 0.65));
    }
    // the near hill, a big tree on the right and a smaller one far left
    c.hill(ground + h * 0.075 + py * h * 0.8, h * 0.070, 1.25, 5.1, near, mix(near, Color32::WHITE, 0.06 * l.ambient));
    let trunk = mix(Color32::from_rgb(0x5a, 0x40, 0x30), Color32::from_rgb(0x18, 0x18, 0x1c), 1.0 - l.ambient * 0.7);
    let leaf = mix(Color32::from_rgb(0x4f, 0x79, 0x42), Color32::from_rgb(0x12, 0x20, 0x22), 1.0 - l.ambient * 0.7);
    let leaf2 = mix(leaf, Color32::WHITE, 0.10 * l.ambient);
    let leaf0 = shade(leaf, 0.78);
    let sway = (time * 0.6).sin() * w * 0.004;
    let tx = w * 0.80 + px * w * 3.2;
    let ty = ground + h * 0.035 + py * h * 0.9;
    c.rect(tx - w * 0.009, ty - h * 0.035, tx + w * 0.009, ty + h * 0.135, trunk);
    c.rect(tx - w * 0.021, ty + h * 0.050, tx + w * 0.021, ty + h * 0.078, trunk);
    for (dx, dy, r) in [(-0.058, -0.118, 0.060), (0.0, -0.150, 0.074), (0.058, -0.116, 0.058), (-0.030, -0.180, 0.050), (0.036, -0.176, 0.046)] {
        c.disc(tx + dx * w + sway, ty + dy * h, r * w + 1.5, leaf0);
    }
    for (dx, dy, r) in [(-0.058, -0.118, 0.060), (0.0, -0.150, 0.074), (0.058, -0.116, 0.058), (-0.030, -0.180, 0.050), (0.036, -0.176, 0.046)] {
        c.disc(tx + dx * w + sway, ty + dy * h, r * w, leaf);
    }
    for (dx, dy, r) in [(-0.038, -0.152, 0.040), (0.018, -0.172, 0.036), (0.048, -0.128, 0.028)] {
        c.disc(tx + dx * w + sway, ty + dy * h, r * w, leaf2);
    }
    // a smaller tree in the distance, on the left
    let sx = w * 0.065 + px * w * 1.2;
    let sy = ground - h * 0.005 + py * h * 0.4;
    let sh = h * 0.095;
    c.rect(sx - 1.5, sy - sh * 0.55, sx + 1.5, sy, shade(trunk, 1.15));
    c.disc(sx, sy - sh * 0.82, w * 0.028, leaf0);
    c.disc(sx, sy - sh * 0.82, w * 0.026, mix(leaf, near, 0.18));
    // fence posts along the path
    let wood = mix(Color32::from_rgb(0x8a, 0x6a, 0x4b), Color32::from_rgb(0x2a, 0x2a, 0x2b), 1.0 - l.ambient * 0.6);
    let fy = ground + h * 0.035;
    for i in 0..7 {
        let fx = hx + hw * 1.1 + i as f32 * w * 0.018;
        c.rect(fx - 1.0, fy - h * 0.030, fx + 1.0, fy + h * 0.010, wood);
    }
    c.line(hx + hw * 1.1, fy - h * 0.020, hx + hw * 1.1 + 6.0 * w * 0.018, fy - h * 0.020, wood);
    c.line(hx + hw * 1.1, fy - h * 0.005, hx + hw * 1.1 + 6.0 * w * 0.018, fy - h * 0.005, wood);
    // sheep on the meadow
    for (i, (fx, fy2)) in [(0.33, 0.72), (0.40, 0.78), (0.36, 0.86)].iter().enumerate() {
        let x = w * fx + (time * 0.012 + i as f32).sin() * w * 0.004;
        let y = h * fy2;
        c.ellipse(x, y, w * 0.017, h * 0.010, Color32::from_rgb(0xf1, 0xec, 0xe0));
        c.disc(x + w * 0.014, y - h * 0.004, w * 0.006, mix(Color32::from_rgb(0x3b, 0x33, 0x2c), near, 0.3));
        c.rect(x - w * 0.010, y + h * 0.005, x - w * 0.008, y + h * 0.012, Color32::from_rgb(0x3b, 0x33, 0x2c));
        c.rect(x + w * 0.008, y + h * 0.005, x + w * 0.010, y + h * 0.012, Color32::from_rgb(0x3b, 0x33, 0x2c));
    }
    // a few flowers in the foreground
    for i in 0..18 {
        let hh = hash((i as u32).wrapping_mul(7919).wrapping_add(5));
        let x = (hh % 1000) as f32 / 1000.0 * w;
        let y = h * 0.88 + ((hh / 1000) % 1000) as f32 / 1000.0 * h * 0.10;
        let c1 = [Color32::from_rgb(0xe8, 0xd9, 0x9a), Color32::from_rgb(0xd9, 0x8f, 0x9a), Color32::from_rgb(0xf0, 0xf0, 0xe6)][i % 3];
        c.set(x as i32, y as i32, c1);
        c.blend(x as i32 + 1, y as i32, mix(near, c1, 0.5), 0.6);
    }
    // birds by day
    if l.ambient > 0.45 {
        for i in 0..3 {
            let x = (time * (11.0 + i as f32 * 2.0) + i as f32 * 83.0) % (w + 60.0) - 30.0;
            let y = h * (0.18 + i as f32 * 0.045) + (time * 0.9 + i as f32).sin() * h * 0.006;
            let s = w * 0.008;
            c.line(x - s, y, x, y - s * 0.45, shade(l.sky_top, 0.55));
            c.line(x, y - s * 0.45, x + s, y, shade(l.sky_top, 0.55));
        }
    }
    // fireflies at night
    if l.ambient < 0.4 {
        let a = (1.0 - l.ambient / 0.4).clamp(0.0, 1.0);
        for i in 0..16 {
            let t = time * (0.10 + (i % 5) as f32 * 0.02) + i as f32 * 1.7;
            let x = (fract(t * 0.37 + i as f32 * 0.13) * 0.85 + 0.08) * w;
            let y = h * (0.62 + fract(t * 0.23 + i as f32 * 0.07) * 0.30);
            let pulse = 0.35 + 0.65 * ((time * 1.4 + i as f32).sin() * 0.5 + 0.5);
            c.disc_blend(x, y, w * 0.006, Color32::from_rgb(0xff, 0xe2, 0x8a), 0.10 * a * pulse);
            c.set(x as i32, y as i32, mix(c.get(x as usize, y as usize), Color32::from_rgb(0xff, 0xf1, 0xb0), a * pulse));
        }
    }
    // a soft path from the cottage into the foreground
    for i in 0..24 {
        let t = i as f32 / 23.0;
        let x = hx + w * (0.02 + t * 0.11) + (t * 4.0).sin() * w * 0.01;
        let y = ground + h * 0.01 + t * h * 0.18;
        c.ellipse(x, y, w * (0.012 + t * 0.010), h * 0.006, mix(near, Color32::from_rgb(0xd7, 0xcb, 0xae), 0.45));
    }
    c.vignette(0.30);
}

// ── Aurora ─────────────────────────────────────────────────────────────────

fn aurora(c: &mut Canvas, time: f32, par: [f32; 2]) {
    let (w, h) = (c.w as f32, c.h as f32);
    let (px, py) = pointer(par, 0.008);
    c.sky(Color32::from_rgb(0x05, 0x0a, 0x1c), Color32::from_rgb(0x14, 0x2c, 0x3f), 0, h as usize);
    c.stars(120, 1.0, time);
    // aurora ribbons: three translucent sine bands, each with its own phase
    for band in 0..3 {
        let hue = [Color32::from_rgb(0x58, 0xf5, 0xb4), Color32::from_rgb(0x6c, 0xc8, 0xff), Color32::from_rgb(0xb0, 0x8c, 0xff)][band];
        let amp = h * (0.030 + band as f32 * 0.012);
        let base = h * (0.20 + band as f32 * 0.052);
        let speed = 0.010 + band as f32 * 0.006;
        for x in 0..c.w {
            let fx = x as f32 / w;
            let y = base + ((fx * 3.2 + time * speed + band as f32 * 1.7).sin() * amp) + ((fx * 7.0 - time * speed * 1.6).sin() * amp * 0.35);
            let height = h * (0.085 - band as f32 * 0.012);
            for i in 0..height as i32 {
                let a = (1.0 - i as f32 / height.max(1.0)) * 0.20 * (0.5 + 0.5 * (time * 0.25 + band as f32 + fx * 5.0).sin());
                let yy = y as i32 + i;
                if yy >= 0 && (yy as usize) < c.h {
                    c.blend(x as i32, yy, hue, a.max(0.0));
                }
            }
            // a brighter core where the ribbon folds
            let core = (0.5 + 0.5 * (fx * 5.0 + time * 0.12 + band as f32).sin()).powi(3);
            c.blend(x as i32, y as i32, mix(hue, Color32::WHITE, 0.35), 0.16 * core);
        }
    }
    // moon high on the right
    let mx = w * 0.80 + px * w;
    let my = h * 0.18 + py * h;
    moon(c, mx, my, w * 0.030, Color32::from_rgb(0xf1, 0xf0, 0xdb), 0.85);
    // mountains: three silhouettes, snow lit from the moon
    let far = Color32::from_rgb(0x17, 0x27, 0x3b);
    let mid = Color32::from_rgb(0x10, 0x1d, 0x2e);
    let near = Color32::from_rgb(0x09, 0x12, 0x1e);
    mountain(c, w * 0.18 + px * w * 2.0, h * 0.57 + py * h * 0.5, w * 0.58, h * 0.36, far, Color32::from_rgb(0x9a, 0xb7, 0xc9));
    mountain(c, w * 0.46 + px * w * 3.0, h * 0.64 + py * h * 0.8, w * 0.66, h * 0.33, mid, Color32::from_rgb(0x7e, 0x9f, 0xb4));
    mountain(c, w * 0.77 + px * w * 4.0, h * 0.72 + py * h, w * 0.62, h * 0.30, near, Color32::from_rgb(0x55, 0x72, 0x86));
    // snow field
    c.rect(0.0, h * 0.72, w, h, Color32::from_rgb(0x0c, 0x16, 0x23));
    for i in 0..90 {
        let hh = hash((i as u32).wrapping_mul(977).wrapping_add(3));
        let x = (hh % 1000) as f32 / 1000.0 * w;
        let y = h * (0.75 + ((hh / 1000) % 1000) as f32 / 1000.0 * 0.22);
        c.blend(x as i32, y as i32, Color32::from_rgb(0x9c, 0xb6, 0xc9), 0.25);
    }
    c.vignette(0.35);
}

fn mountain(c: &mut Canvas, cx: f32, base: f32, width: f32, height: f32, color: Color32, snow: Color32) {
    let left = cx - width / 2.0;
    for x in 0..c.w {
        let t = (x as f32 - left) / width;
        if !(0.0..=1.0).contains(&t) {
            continue;
        }
        let peak = 1.0 - (2.0 * t - 1.0).abs();
        let rough = (t * 17.0).sin() * 0.02 + (t * 41.0).sin() * 0.012;
        let y = base - height * (peak.powf(1.35) + rough) * (0.75 + 0.25 * (t * 3.0).sin().abs());
        for yy in y.max(0.0) as i32..base as i32 {
            c.set(x as i32, yy, color);
        }
        // snow on the upper third, with a few bare patches
        if t > 0.18 && t < 0.82 && peak > 0.45 {
            let snow_y = y + height * 0.10 * (1.0 - peak) + (t * 29.0).sin() * 2.0;
            for yy in y.max(0.0) as i32..snow_y.max(0.0) as i32 {
                if hash((x as u32).wrapping_mul(131) ^ (yy as u32).wrapping_mul(17)) % 7 != 0 {
                    c.blend(x as i32, yy, snow, 0.42);
                }
            }
        }
    }
}

// ── Vale ──────────────────────────────────────────────────────────────────

fn vale(c: &mut Canvas, time: f32, par: [f32; 2]) {
    let (w, h) = (c.w as f32, c.h as f32);
    let (px, py) = pointer(par, 0.007);
    c.sky(Color32::from_rgb(0x08, 0x0e, 0x22), Color32::from_rgb(0x24, 0x30, 0x4b), 0, h as usize);
    c.stars(95, 0.9, time);
    let mx = w * 0.68 + px * w;
    let my = h * 0.22 + py * h;
    moon(c, mx, my, w * 0.035, Color32::from_rgb(0xf4, 0xeb, 0xcf), 0.9);
    // distant ridges
    c.hill(h * 0.50 + py * h * 0.4, h * 0.055, 2.1, 1.2, Color32::from_rgb(0x1b, 0x2a, 0x39), Color32::from_rgb(0x4b, 0x61, 0x72));
    c.hill(h * 0.56 + py * h * 0.7, h * 0.045, 3.2, 4.0, Color32::from_rgb(0x12, 0x1e, 0x2b), Color32::from_rgb(0x35, 0x4a, 0x5a));
    // the lake, with a moon path and slow ripples
    let water = Color32::from_rgb(0x0b, 0x1d, 0x2e);
    c.rect(0.0, h * 0.60, w, h, water);
    for i in 0..26 {
        let t = i as f32 / 25.0;
        let y = h * (0.61 + t * 0.33);
        let spread = w * (0.02 + t * 0.16);
        let x = mx + (fract(time * 0.02 + i as f32 * 0.17) - 0.5) * spread;
        let len = w * (0.03 + t * 0.05) * (0.5 + 0.5 * (time * 0.7 + i as f32).sin().abs());
        c.blend((x - len / 2.0) as i32, y as i32, Color32::from_rgb(0xd8, 0xcf, 0xab), 0.12 * (1.0 - t * 0.6));
        c.blend((x + len / 2.0) as i32, y as i32, Color32::from_rgb(0xd8, 0xcf, 0xab), 0.08);
    }
    // forest silhouettes on both shores
    for i in 0..22 {
        let side = if i % 2 == 0 { i as f32 / 22.0 * 0.34 } else { 0.66 + (i as f32 / 22.0) * 0.34 };
        let x = side * w + (i as f32 * 13.0).sin() * w * 0.006;
        let base = h * 0.605 + (i as f32 * 7.0).sin() * h * 0.006;
        let th = h * (0.035 + (i % 5) as f32 * 0.008);
        tree(c, x, base, th, Color32::from_rgb(0x0a, 0x15, 0x1d), time + i as f32);
    }
    // mist bands drifting over the water
    for i in 0..4 {
        let y = h * (0.59 + i as f32 * 0.033);
        let x = ((time * (2.0 + i as f32) + i as f32 * 90.0) % (w + 160.0)) - 80.0;
        c.ellipse(x, y, w * (0.22 + i as f32 * 0.03), h * 0.012, Color32::from_rgb(0x9a, 0xaf, 0xbe));
        c.blend((x + w * 0.12) as i32, y as i32, water, 0.18);
    }
    // fireflies
    for i in 0..14 {
        let t = time * (0.08 + (i % 4) as f32 * 0.02) + i as f32 * 1.3;
        let x = (fract(t * 0.31 + i as f32 * 0.11) * 0.9 + 0.05) * w;
        let y = h * (0.56 + fract(t * 0.21 + i as f32 * 0.05) * 0.34);
        let pulse = 0.4 + 0.6 * ((time * 1.2 + i as f32).sin() * 0.5 + 0.5);
        c.disc_blend(x, y, w * 0.007, Color32::from_rgb(0xff, 0xe0, 0x8a), 0.12 * pulse);
        c.set(x as i32, y as i32, Color32::from_rgb(0xff, 0xf2, 0xbb));
    }
    c.vignette(0.34);
}

fn moon(c: &mut Canvas, x: f32, y: f32, r: f32, base: Color32, glow: f32) {
    c.sun(x, y, r, base, glow);
    let crater = mix(base, Color32::from_rgb(0x8f, 0x96, 0x8e), 0.22);
    c.disc(x - r * 0.28, y - r * 0.18, r * 0.17, crater);
    c.disc(x + r * 0.22, y + r * 0.22, r * 0.12, crater);
    c.disc(x + r * 0.08, y - r * 0.38, r * 0.07, crater);
    c.disc(x - r * 0.05, y + r * 0.38, r * 0.05, crater);
}

fn tree(c: &mut Canvas, x: f32, base: f32, height: f32, color: Color32, phase: f32) {
    let trunk = height * 0.16;
    c.rect(x - 1.0, base - height, x + 1.0, base, shade(color, 1.4));
    let mut yy = base - height * 0.35;
    let mut half = height * 0.22;
    let sway = (phase * 0.15).sin() * 0.8;
    for _ in 0..5 {
        c.line(x + sway, yy, x - half, yy + height * 0.16, color);
        c.line(x + sway, yy, x + half, yy + height * 0.16, color);
        yy += height * 0.14;
        half *= 0.72;
    }
    let _ = trunk;
}


// ── Condado (Shire) ────────────────────────────────────────────────────────

/// The Shire of the reference themes: the hill with the round green door and
/// the lit window at the left, the big tree with its swing at the right, and a
/// quiet sky of blocky clouds between them, printed on a faint lattice. The
/// reading column keeps the middle empty, so the paper over it has only
/// the sky behind.
fn shire(c: &mut Canvas, time: f32, hour: f32, par: [f32; 2]) {
    let (w, h) = (c.w as f32, c.h as f32);
    let l = light_at(hour);
    let day = l.ambient.clamp(0.0, 1.0);
    let dark = 1.0 - day;
    let (px, py) = pointer(par, 0.006);

    // Sky, then the printed grid of the scene.
    let top = mix(Color32::from_rgb(0xd3, 0xe4, 0xe8), Color32::from_rgb(0x10, 0x18, 0x30), dark * 0.94);
    let bottom = mix(Color32::from_rgb(0xf3, 0xef, 0xdc), Color32::from_rgb(0x2a, 0x31, 0x4b), dark * 0.92);
    c.sky(top, bottom, 0, h as usize);
    c.lattice(4, 0.05 * day + 0.018);
    c.stars(90, dark * 0.95, time);

    // Sun by day, moon by night.
    if let Some((sx, sy, kind)) = sun_pos(hour, w, h) {
        if kind > 0.0 {
            c.sun(sx + px * w, sy, w * 0.026, mix(Color32::from_rgb(0xff, 0xef, 0xc8), Color32::from_rgb(0xff, 0xd2, 0x8a), l.warm), l.sun * 0.8);
        } else {
            moon(c, w * 0.78 + px * w, h * 0.16 + py * h, w * 0.023, Color32::from_rgb(0xee, 0xee, 0xdd), 0.7);
        }
    }

    // Four blocky clouds drifting in from the left.
    let cloud_c = mix(Color32::from_rgb(0xf7, 0xf3, 0xe7), Color32::from_rgb(0x3b, 0x43, 0x5e), dark * 0.7);
    let cloud_s = mix(Color32::from_rgb(0xd6, 0xd4, 0xc7), Color32::from_rgb(0x24, 0x2b, 0x40), dark * 0.7);
    for i in 0..4 {
        let speed = 0.004 + i as f32 * 0.0016;
        let span = w + 220.0;
        let x = ((i as f32 * 173.0 + time * speed * 60.0) % span) - 110.0 + px * w;
        let y = h * (0.075 + (i as f32 * 0.062));
        let s = w * (0.075 + (i % 2) as f32 * 0.018);
        cloudy(c, x, y + py * h, s, cloud_c, cloud_s);
    }

    // Far and mid hills.
    let far = mix(Color32::from_rgb(0xa9, 0xc0, 0x99), Color32::from_rgb(0x1a, 0x24, 0x33), dark * 0.78);
    let mid = mix(Color32::from_rgb(0x86, 0xa9, 0x74), Color32::from_rgb(0x16, 0x20, 0x2b), dark * 0.76);
    let near = mix(Color32::from_rgb(0x5f, 0x86, 0x52), Color32::from_rgb(0x11, 0x1b, 0x22), dark * 0.7);
    c.hill(h * 0.50 + py * h * 0.3, h * 0.02, 3.4, 1.2, far, mix(far, Color32::WHITE, 0.12 * day));
    c.hill(h * 0.58 + py * h * 0.45, h * 0.035, 2.2, 4.1, mid, mix(mid, Color32::WHITE, 0.10 * day));

    // Grass: tufts of a few blades, lighter on the sun side, across the foreground.
    // (Drawn after the ground line is known.)

    // The hill that holds the smial, at the left.
    let bx = w * 0.10 + px * w * 2.0;
    let ground = h * 0.735 + py * h * 0.7;
    for i in 0..520 {
        let hh = hash((i as u32).wrapping_mul(2654435761).wrapping_add(29));
        let x = (hh % 10_000) as f32 / 10_000.0 * w;
        let y = ground - h * 0.01 + ((hh / 10_000) % 10_000) as f32 / 10_000.0 * (h - ground + h * 0.01);
        let g = mix(near, Color32::from_rgb(0x9f, 0xc4, 0x73), 0.22 + 0.35 * day);
        let g = mix(g, Color32::from_rgb(0x2c, 0x44, 0x33), 0.25 + 0.35 * dark);
        let len = h * (0.004 + (hh % 7) as f32 * 0.0012);
        c.line(x, y, x + len * 0.4, y - len, g);
        c.line(x + 1.0, y, x + 1.0 + len * 0.1, y - len * 0.7, shade(g, 1.08));
    }
    c.hill(ground - h * 0.045, h * 0.075, 1.35, 2.4, near, mix(near, Color32::WHITE, 0.08 * day));
    let mound = mix(near, Color32::from_rgb(0x9d, 0xb8, 0x7c), 0.35 * day);
    c.ellipse(bx, ground - h * 0.005, w * 0.115, h * 0.13, mound);

    // The round door, its frame, and the knob.
    let dy = ground - h * 0.020;
    let door = mix(Color32::from_rgb(0x3d, 0x6b, 0x46), Color32::from_rgb(0x18, 0x2a, 0x24), dark * 0.65);
    let door_dark = shade(door, 0.72);
    c.disc(bx, dy, w * 0.048, door_dark);
    c.disc(bx, dy, w * 0.041, door);
    c.ring(bx, dy, w * 0.041, 1.0, shade(door, 1.25), 0.45);
    c.disc(bx + w * 0.024, dy, w * 0.0035, Color32::from_rgb(0xe8, 0xc2, 0x6a));
    // The door's boards.
    for k in 1..4 {
        let x = bx - w * 0.034 + k as f32 * w * 0.017;
        c.rect(x, dy - h * 0.026, x + 1.0, dy + h * 0.026, shade(door, 0.86));
    }

    // The round window, lit at night.
    let wx = bx - w * 0.062;
    let wy = ground - h * 0.093;
    let lit = (1.0 - day).clamp(0.0, 1.0);
    let pane = mix(Color32::from_rgb(0x46, 0x64, 0x4e), Color32::from_rgb(0xff, 0xd0, 0x7e), lit);
    c.disc(wx, wy, w * 0.030, shade(door, 0.8));
    c.disc(wx, wy, w * 0.026, pane);
    c.line(wx - w * 0.026, wy, wx + w * 0.026, wy, shade(door, 0.65));
    c.line(wx, wy - w * 0.026, wx, wy + w * 0.026, shade(door, 0.65));
    c.ring(wx, wy, w * 0.026, 1.0, shade(door, 1.2), 0.4);
    if lit > 0.2 {
        c.disc_blend(wx, wy, w * 0.06, Color32::from_rgb(0xff, 0xd9, 0x94), 0.10 * lit);
        c.disc_blend(bx, dy, w * 0.05, Color32::from_rgb(0xff, 0xd9, 0x94), 0.06 * lit);
    }

    // The chimney and its smoke.
    let cx = bx + w * 0.030;
    let cy = ground - h * 0.155;
    c.rect(cx - w * 0.011, cy - h * 0.045, cx + w * 0.011, cy, mix(Color32::from_rgb(0x8d, 0x77, 0x5e), Color32::from_rgb(0x2b, 0x25, 0x22), dark * 0.6));
    c.rect(cx - w * 0.014, cy - h * 0.055, cx + w * 0.014, cy - h * 0.042, Color32::from_rgb(0x5b, 0x4a, 0x3c));
    let smoke = mix(Color32::from_rgb(0xe6, 0xe2, 0xd4), Color32::from_rgb(0x4b, 0x52, 0x62), dark * 0.6);
    for i in 0..9 {
        let t = fract(time * 0.045 + i as f32 / 9.0);
        let x = cx + t * w * 0.05 + (t * 11.0 + i as f32).sin() * w * 0.008;
        let y = cy - h * 0.055 - t * h * 0.18;
        c.disc_blend(x, y, w * (0.006 + t * 0.012), smoke, (1.0 - t) * 0.40);
    }

    // The path of pale stones down the hill.
    for i in 0..26 {
        let t = i as f32 / 25.0;
        let x = bx + w * (0.045 + t * 0.14) + (t * 5.0).sin() * w * 0.012;
        let y = ground - h * 0.015 + t * h * 0.19;
        let r = w * (0.013 + t * 0.013);
        c.ellipse(x, y, r, r * 0.48, mix(near, Color32::from_rgb(0xd9, 0xce, 0xae), 0.55));
        c.ellipse(x, y - 1.0, r * 0.82, r * 0.36, mix(near, Color32::from_rgb(0xef, 0xe6, 0xc9), 0.62));
    }

    // The fence in front of the smial.
    let wood = mix(Color32::from_rgb(0x8b, 0x6b, 0x4c), Color32::from_rgb(0x2a, 0x27, 0x25), dark * 0.6);
    let fy = ground + h * 0.030;
    for i in 0..9 {
        let fx = bx - w * 0.10 + i as f32 * w * 0.022;
        c.rect(fx - 1.2, fy - h * 0.045, fx + 1.2, fy + h * 0.018, wood);
        c.rect(fx - 1.8, fy - h * 0.048, fx + 1.8, fy - h * 0.042, shade(wood, 1.15));
    }
    c.line(bx - w * 0.10, fy - h * 0.026, bx + w * 0.075, fy - h * 0.026, wood);
    c.line(bx - w * 0.10, fy - h * 0.009, bx + w * 0.075, fy - h * 0.009, shade(wood, 0.9));

    // Flowers along the fence.
    for i in 0..26 {
        let hh = hash((i as u32).wrapping_mul(7919).wrapping_add(11));
        let x = bx - w * 0.10 + (hh % 1000) as f32 / 1000.0 * w * 0.18;
        let y = fy + h * 0.005 + ((hh / 1000) % 1000) as f32 / 1000.0 * h * 0.05;
        let petal = [
            Color32::from_rgb(0xe8, 0x7b, 0x74),
            Color32::from_rgb(0xf0, 0xd5, 0x86),
            Color32::from_rgb(0xf3, 0xf0, 0xe4),
            Color32::from_rgb(0xd9, 0x9a, 0xc0),
        ][i % 4];
        let petal = mix(petal, Color32::from_rgb(0x6a, 0x73, 0x86), dark * 0.6);
        c.set(x as i32, y as i32, petal);
        c.blend(x as i32 + 1, y as i32, petal, 0.6);
        c.set(x as i32, y as i32 + 1, shade(near, 0.8));
    }

    // The big tree at the right, its swing and its flowers.
    let tx = w * 0.875 + px * w * 3.0;
    let ty = ground + h * 0.035 + py * h * 0.8;
    let trunk = mix(Color32::from_rgb(0x6a, 0x4c, 0x38), Color32::from_rgb(0x1b, 0x1b, 0x1e), dark * 0.7);
    c.rect(tx - w * 0.012, ty - h * 0.30, tx + w * 0.012, ty + h * 0.10, trunk);
    c.rect(tx - w * 0.030, ty + h * 0.045, tx + w * 0.030, ty + h * 0.075, trunk);
    c.rect(tx + w * 0.012, ty - h * 0.26, tx + w * 0.050, ty - h * 0.235, trunk);
    let leaf = mix(Color32::from_rgb(0x4d, 0x7b, 0x40), Color32::from_rgb(0x10, 0x1d, 0x21), dark * 0.7);
    let leaf2 = mix(leaf, Color32::from_rgb(0xd8, 0xe2, 0x9a), 0.22 * day);
    let leaf0 = shade(leaf, 0.78);
    let sway = (time * 0.5).sin() * w * 0.003;
    for (dx, dy, r) in [(-0.085, -0.32, 0.075), (-0.030, -0.40, 0.085), (0.040, -0.38, 0.080), (0.095, -0.30, 0.066), (0.010, -0.30, 0.075)] {
        c.disc(tx + dx * w + sway, ty + dy * h, r * w + 2.0, leaf0);
    }
    for (dx, dy, r) in [(-0.085, -0.32, 0.075), (-0.030, -0.40, 0.085), (0.040, -0.38, 0.080), (0.095, -0.30, 0.066), (0.010, -0.30, 0.075)] {
        c.disc(tx + dx * w + sway, ty + dy * h, r * w, leaf);
    }
    for (dx, dy, r) in [(-0.050, -0.375, 0.045), (0.015, -0.43, 0.048), (0.070, -0.345, 0.036), (-0.010, -0.295, 0.040)] {
        c.disc(tx + dx * w + sway, ty + dy * h, r * w, leaf2);
    }
    // A texture of small leaf clusters over the canopy.
    for i in 0..240 {
        let hh = hash((i as u32).wrapping_mul(911).wrapping_add(7));
        let a = (hh % 10_000) as f32 / 10_000.0 * std::f32::consts::TAU;
        let rr = ((hh / 10_000) % 10_000) as f32 / 10_000.0;
        let dx = a.cos() * rr * w * 0.115;
        let dy = a.sin() * rr * h * 0.115 - h * 0.345;
        let tone = mix(leaf0, leaf2, (hh % 100) as f32 / 100.0);
        let tone = mix(tone, Color32::from_rgb(0x2c, 0x45, 0x2a), 0.25);
        let r = w * (0.0025 + (hh % 9) as f32 * 0.0006);
        c.disc(tx + dx + sway, ty + dy, r, tone);
    }
    // Bark lines.
    for i in 0..7 {
        let y = ty - h * 0.27 + i as f32 * h * 0.05;
        c.line(tx - w * 0.008, y, tx + w * 0.008, y + h * 0.004, shade(trunk, 0.7));
    }
    // White blossoms in the canopy.
    for i in 0..70 {
        let hh = hash((i as u32).wrapping_mul(3571).wrapping_add(23));
        let a = (hh % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
        let rr = ((hh / 1000) % 1000) as f32 / 1000.0;
        let x = tx + sway + a.cos() * rr * w * 0.105;
        let y = ty - h * 0.35 + a.sin() * rr * h * 0.10;
        let bloom = mix(Color32::from_rgb(0xf4, 0xf1, 0xdf), Color32::from_rgb(0x6a, 0x70, 0x80), dark * 0.5);
        c.set(x as i32, y as i32, bloom);
        c.blend(x as i32 + 1, y as i32, bloom, 0.45);
    }
    // Branches inside the canopy.
    for i in 0..5 {
        let a = -2.4 + i as f32 * 0.42;
        let x = tx + a.cos() * w * 0.075;
        let y = ty - h * 0.32 + a.sin() * h * 0.06;
        c.line(tx, ty - h * 0.25, x, y, shade(trunk, 0.8));
    }
    // The swing, swinging a little.
    let swing = (time * 0.55).sin() * w * 0.010;
    let sx = tx - w * 0.035;
    let seat_y = ty - h * 0.075;
    c.line(sx - w * 0.020, ty - h * 0.28, sx - w * 0.024 + swing, seat_y, wood);
    c.line(sx + w * 0.020, ty - h * 0.28, sx + w * 0.024 + swing, seat_y, wood);
    c.rect(sx - w * 0.026 + swing, seat_y, sx + w * 0.026 + swing, seat_y + h * 0.012, mix(wood, Color32::from_rgb(0xc9, 0xa4, 0x72), 0.4));

    // Birds by day.
    if day > 0.45 {
        for i in 0..4 {
            let x = (time * (9.0 + i as f32 * 2.0) + i as f32 * 97.0) % (w + 80.0) - 40.0;
            let y = h * (0.16 + i as f32 * 0.035) + (time * 0.8 + i as f32).sin() * h * 0.006;
            let s = w * 0.006;
            let ink = shade(l.sky_top, 0.5);
            c.line(x - s, y, x, y - s * 0.5, ink);
            c.line(x, y - s * 0.5, x + s, y, ink);
        }
    }
    // Fireflies at night.
    if dark > 0.55 {
        let a = ((dark - 0.55) / 0.45).clamp(0.0, 1.0);
        for i in 0..18 {
            let t = time * (0.10 + (i % 5) as f32 * 0.02) + i as f32 * 1.7;
            let x = (fract(t * 0.37 + i as f32 * 0.13) * 0.9 + 0.05) * w;
            let y = h * (0.55 + fract(t * 0.23 + i as f32 * 0.07) * 0.34);
            let pulse = 0.35 + 0.65 * ((time * 1.3 + i as f32).sin() * 0.5 + 0.5);
            c.disc_blend(x, y, w * 0.0055, Color32::from_rgb(0xff, 0xe4, 0x92), 0.11 * a * pulse);
            c.set(x as i32, y as i32, mix(c.get(x as usize, y as usize), Color32::from_rgb(0xff, 0xf1, 0xb0), a * pulse));
        }
    }
    c.vignette(0.20);
}

/// A blocky cloud with a pale top and a shaded foot.
fn cloudy(c: &mut Canvas, x: f32, y: f32, s: f32, top: Color32, foot: Color32) {
    let blocks = [(0.0, 0.0, 1.0), (0.9, 0.10, 0.8), (-0.95, 0.12, 0.76), (0.35, -0.30, 0.62), (-0.45, -0.14, 0.58)];
    for (dx, dy, r) in blocks {
        c.ellipse(x + dx * s, y + dy * s, s * r, s * 0.40 * r, foot);
    }
    for (dx, dy, r) in blocks {
        c.ellipse(x + dx * s, y + dy * s - s * 0.12, s * r * 0.94, s * 0.34 * r, top);
    }
    c.rect(x - s * 1.55, y + s * 0.16, x + s * 1.55, y + s * 0.24, shade(foot, 0.9));
}

// ── Lago de carpas ─────────────────────────────────────────────────────────

fn koi(c: &mut Canvas, time: f32, hour: f32, par: [f32; 2]) {
    let (w, h) = (c.w as f32, c.h as f32);
    let l = light_at(hour);
    let day = l.ambient.clamp(0.0, 1.0);
    let dark = 1.0 - day;
    let (px, py) = pointer(par, 0.008);
    let top = mix(Color32::from_rgb(0xb5, 0xd8, 0xcd), Color32::from_rgb(0x0b, 0x22, 0x2b), dark * 0.9);
    let bottom = mix(Color32::from_rgb(0x74, 0xa9, 0xa2), Color32::from_rgb(0x0c, 0x30, 0x38), dark * 0.9);
    c.sky(top, bottom, 0, h as usize);
    c.lattice(5, 0.035);
    // Slow caustic bands.
    for i in 0..7 {
        let y = h * (0.12 + i as f32 * 0.11);
        let x = ((time * (3.0 + i as f32) + i as f32 * 70.0) % (w + 220.0)) - 110.0;
        c.ellipse(x + px * w * 0.5, y + py * h * 0.5, w * 0.20, h * 0.018, mix(bottom, Color32::WHITE, 0.05 + 0.04 * day));
    }
    // Stones in two corners.
    let stone = mix(Color32::from_rgb(0x8d, 0x8c, 0x80), Color32::from_rgb(0x16, 0x1d, 0x1e), dark * 0.65);
    for (x, y, rx, ry) in [(0.06, 0.10, 0.10, 0.06), (0.14, 0.17, 0.07, 0.05), (0.92, 0.88, 0.11, 0.07), (0.84, 0.80, 0.06, 0.05), (0.93, 0.12, 0.07, 0.05)] {
        c.ellipse(w * x, h * y, w * rx, h * ry, shade(stone, 0.8));
        c.ellipse(w * x, h * y - 1.0, w * rx * 0.9, h * ry * 0.8, stone);
        c.ellipse(w * x - w * rx * 0.25, h * y - h * ry * 0.3, w * rx * 0.4, h * ry * 0.3, mix(stone, Color32::WHITE, 0.18));
    }
    // Ripples: rings leaving a slow, wandering centre.
    let cx = w * (0.46 + 0.20 * (time * 0.05).sin()) + px * w * 0.4;
    let cy = h * (0.42 + 0.16 * (time * 0.07 + 1.0).cos()) + py * h * 0.4;
    for i in 0..7 {
        let r = ((time * 9.0 + i as f32 * 13.0) % 92.0) * (w / 384.0).max(1.0);
        let a = (1.0 - r / (100.0 * (w / 384.0).max(1.0))).max(0.0) * 0.18 * (0.4 + 0.6 * day);
        c.ring(cx + (i as f32 * 1.7).sin() * w * 0.06, cy + (i as f32 * 2.3).cos() * h * 0.05, r, 1.1, Color32::from_rgb(0xf1, 0xee, 0xdb), a);
    }
    // Lily pads.
    let pad = mix(Color32::from_rgb(0x3f, 0x6b, 0x3e), Color32::from_rgb(0x10, 0x24, 0x23), dark * 0.7);
    let pad2 = mix(pad, Color32::from_rgb(0x9a, 0xbe, 0x6c), 0.25 * day);
    for (x, y, rx, ry, notch) in [(0.10f32, 0.12f32, 0.075f32, 0.030f32, 0.8f32), (0.17, 0.20, 0.055, 0.024, 2.1), (0.88, 0.16, 0.065, 0.028, 4.0), (0.82, 0.86, 0.080, 0.032, 1.2), (0.93, 0.74, 0.050, 0.022, 3.3), (0.06, 0.86, 0.060, 0.026, 5.0)] {
        c.ellipse(w * x, h * y, w * rx, h * ry, shade(pad, 0.75));
        c.ellipse(w * x, h * y - 1.0, w * rx * 0.92, h * ry * 0.82, pad);
        c.line(w * x, h * y, w * x + w * rx * notch.cos(), h * y + h * ry * notch.sin(), shade(pad, 0.6));
        c.ellipse(w * x - w * rx * 0.2, h * y - h * ry * 0.2, w * rx * 0.4, h * ry * 0.25, pad2);
    }
    // A pink lily.
    c.ellipse(w * 0.18, h * 0.17, w * 0.030, h * 0.016, mix(Color32::from_rgb(0xee, 0xb3, 0xc2), bottom, dark * 0.4));
    c.disc(w * 0.18, h * 0.168, w * 0.008, Color32::from_rgb(0xf2, 0xc4, 0x55));

    // Three koi on slow, closed paths. Each is a tapering chain of discs.
    let fish = [(0xff, 0x8a, 0x3c), (0xf3, 0xee, 0xde), (0x2b, 0x2f, 0x3a)];
    for (i, (r, g, b)) in fish.iter().enumerate() {
        let fi = i as f32;
        let x = w * (0.5 + 0.28 * (time * (0.055 + fi * 0.012) + fi * 2.1).sin()) + px * w * 0.6;
        let y = h * (0.5 + 0.24 * (time * (0.043 + fi * 0.009) + fi * 1.3 + 2.0).cos()) + py * h * 0.6;
        let ang = time * (0.055 + fi * 0.012) + fi * 2.1 + std::f32::consts::FRAC_PI_2;
        let dir = (ang.cos(), ang.sin());
        let body = mix(Color32::from_rgb(*r, *g, *b), Color32::from_rgb(0x2a, 0x38, 0x3a), dark * 0.55);
        let len = w * (0.028 + fi * 0.006);
        for k in 0..10 {
            let t = k as f32 / 9.0;
            let px2 = x - dir.0 * t * len + dir.1 * (t * 7.0 + time * 2.0 + fi).sin() * w * 0.006;
            let py2 = y - dir.1 * t * len - dir.0 * (t * 7.0 + time * 2.0 + fi).sin() * w * 0.006;
            let rr = w * 0.0085 * (1.0 - t * 0.7);
            c.disc(px2 - dir.0 * 2.0, py2 - dir.1 * 2.0 + 1.5, rr, shade(body, 0.55));
            c.disc(px2, py2, rr, body);
        }
        // Tail and eye.
        let tx = x - dir.0 * len;
        let ty = y - dir.1 * len;
        c.line(tx, ty, tx - dir.0 * w * 0.018 - dir.1 * w * 0.012, ty - dir.1 * h * 0.02 + dir.0 * w * 0.012, shade(body, 0.9));
        c.line(tx, ty, tx - dir.0 * w * 0.018 + dir.1 * w * 0.012, ty - dir.1 * h * 0.02 - dir.0 * w * 0.012, shade(body, 0.9));
        c.set((x + dir.0 * w * 0.012) as i32, (y + dir.1 * h * 0.012) as i32, Color32::from_rgb(0x10, 0x12, 0x14));
    }
    // A maple bough over the upper right corner.
    let b0 = (w * 0.99, h * 0.03);
    let b1 = (w * 0.70, h * 0.16);
    c.line(b0.0, b0.1 as f32 * 0.0 + b0.1, b1.0, b1.1, mix(Color32::from_rgb(0x3a, 0x2a, 0x20), bottom, dark * 0.5));
    for i in 0..6 {
        let t = i as f32 / 5.0;
        let x = b0.0 + (b1.0 - b0.0) * t;
        let y = b0.1 + (b1.1 - b0.1) * t;
        let leaf = mix(Color32::from_rgb(0xb4, 0x4a, 0x2d), bottom, dark * 0.5);
        c.ellipse(x, y + h * 0.02, w * 0.010, h * 0.020, leaf);
    }
    c.vignette(0.24);
}

fn dunes(c: &mut Canvas, time: f32, _par: [f32; 2]) {
    let (w, h) = (c.w as f32, c.h as f32);
    let paper = Color32::from_rgb(0xec, 0xe2, 0xcd);
    let haze_c = Color32::from_rgb(0xe3, 0xd8, 0xc2);
    let soft = Color32::from_rgb(0xbf, 0xad, 0x8b);
    let strong = Color32::from_rgb(0x6f, 0x5d, 0x49);
    let sun_c = Color32::from_rgb(0xc8, 0x57, 0x3a);
    let sands = [Color32::from_rgb(0xe8, 0xdd, 0xc7), Color32::from_rgb(0xe4, 0xd8, 0xc0), Color32::from_rgb(0xe0, 0xd3, 0xba), Color32::from_rgb(0xdc, 0xcf, 0xb4)];
    // Paper.
    for y in 0..c.h {
        let row = mix(paper, Color32::from_rgb(0xf3, 0xea, 0xd6), 1.0 - y as f32 / h);
        for x in 0..c.w {
            c.px[y * c.w + x] = row;
        }
    }
    // Dithering helper: `tone` 0..1 inks a pixel when it passes the matrix.
    let dither = |x: usize, y: usize, tone: f32, ink: Color32| -> Color32 {
        let t = (BAYER[y % 4][x % 4] as f32 + 0.5) / 16.0;
        if tone > t { ink } else { paper }
    };
    // Sky haze, only at the edges, away from the reading column.
    for y in 0..c.h {
        for x in 0..c.w {
            let u = x as f32 / w;
            let side = (1.0 - smooth(0.06, 0.26, u)).max(smooth(0.74, 0.94, u));
            let tone = 0.18 * smooth(0.0, 0.65, y as f32 / h) * side;
            if tone > 0.005 {
                c.px[y * c.w + x] = dither(x, y, tone, haze_c);
            }
        }
    }
    // Sun with two rings.
    let sx = w * 0.86;
    let sy = h * (0.42 + 0.02 * (time * 0.05).sin());
    let sr = w * 0.022;
    for y in 0..c.h {
        for x in 0..c.w {
            let d = ((x as f32 - sx).powi(2) + (y as f32 - sy).powi(2)).sqrt();
            let tone = if d <= sr { 1.0 } else if d <= sr * 1.45 { 0.5 } else if d <= sr * 1.9 { 0.25 } else { 0.0 };
            if tone > 0.0 {
                c.px[y * c.w + x] = dither(x, y, tone, sun_c);
            }
        }
    }
    // Four crests, back to front, each shade dithered below its line.
    let crests: [(f32, f32, f32, f32); 4] = [(0.52, 0.03, 2.2, 1.0), (0.63, 0.04, 1.6, 3.2), (0.75, 0.05, 1.2, 5.0), (0.88, 0.03, 1.9, 2.0)];
    for (i, (base, amp, freq, phase)) in crests.iter().enumerate() {
        let drift = (time * 0.02 * (if i % 2 == 0 { 1.0 } else { -1.0 })).sin() * w * 0.02;
        for x in 0..c.w {
            let fx = (x as f32 + drift) / w;
            let y = base * h + (fx * freq * std::f32::consts::TAU + phase).sin() * amp * h;
            let y0 = y.round() as i32;
            if y0 < 0 || y0 >= c.h as i32 {
                continue;
            }
            c.px[y0 as usize * c.w + x] = sands[i];
            let reach = h * 0.10;
            for yy in (y0 + 1).max(0)..c.h as i32 {
                let depth = (yy as f32 - y0 as f32) / reach;
                if depth > 1.0 {
                    c.px[yy as usize * c.w + x] = sands[i];
                    continue;
                }
                let u = x as f32 / w;
                let edge = (1.0 - smooth(0.06, 0.24, u)).max(smooth(0.76, 0.93, u));
                let tone = (0.30 * (1.0 - depth).powf(1.3) * edge).min(0.30);
                let ink = if i >= 2 { soft } else { soft };
                c.px[yy as usize * c.w + x] = if tone > 0.0 { dither(x, yy as usize, tone, ink) } else { sands[i] };
            }
            // A glint on the third crest's right end.
            if i == 2 && x as f32 > w * 0.74 {
                for deep in 0..4 {
                    let yy = y0 + deep;
                    if yy >= 0 && (yy as usize) < c.h {
                        let tone = if deep < 2 { 0.9 } else { 0.5 };
                        c.px[yy as usize * c.w + x] = dither(x, yy as usize, tone, sun_c);
                    }
                }
            }
        }
    }
    // A darker foot at the right, where no panel covers it.
    for y in 0..c.h {
        for x in (w * 0.82) as usize..c.w {
            let u = (x as f32 / w - 0.82) / 0.18;
            let tone = 0.20 * u;
            if tone > 0.01 {
                c.px[y * c.w + x] = dither(x, y, tone, strong);
            }
        }
    }
    c.vignette(0.18);
}


/// Rasterizes an official theme-examples SVG (their own artwork) with resvg.
fn rasterize(svg: &[u8], w: usize, h: usize) -> Option<ColorImage> {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let (sw, sh) = (size.width(), size.height());
    let scale = (w as f32 / sw).max(h as f32 / sh);
    let tx = (w as f32 - sw * scale) * 0.5;
    let ty = (h as f32 - sh * scale) * 0.5;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w as u32, h as u32)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty), &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied([w, h], pixmap.data()))
}
