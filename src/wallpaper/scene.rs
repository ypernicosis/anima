//! The built-in animated backdrops: low-resolution pixel scenes drawn by hand,
//! scaled up with nearest-neighbour filtering. They follow the clock (or a
//! short cycle), drift with the pointer and keep repainting at a calm 12 fps,
//! like the animated themes of the Claude app.
//!
//! Everything here is original: no image files, no network, deterministic
//! shapes. A scene is a `ColorImage` regenerated only when it is due.

use eframe::egui::{Color32, ColorImage};
use std::time::Instant;

pub const SCENES: [(&str, &str, &str); 3] = [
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
}

impl Renderer {
    pub fn new(id: &str) -> Self {
        let id = if known(id) { id } else { SCENES[0].0 };
        Self { id: id.to_string(), image: ColorImage::new([2, 2], Color32::BLACK), size: [0, 0], last: None }
    }

    pub fn due(&self) -> bool {
        self.last.is_none_or(|t| t.elapsed() >= FRAME)
    }

    /// `hour` is 0..24; `time` is seconds since the wallpaper started (for the
    /// drift); `parallax` is the eased pointer offset in -1..1 points.
    pub fn render(&mut self, aspect: f32, time: f32, hour: f32, parallax: [f32; 2]) -> &ColorImage {
        let w = 384usize;
        let h = ((w as f32 / aspect.max(0.35)).round() as usize).clamp(200, 460);
        if self.size != [w, h] {
            self.image = ColorImage::new([w, h], Color32::BLACK);
            self.size = [w, h];
        }
        let mut c = Canvas::new(w, h);
        match self.id.as_str() {
            "aurora" => aurora(&mut c, time, parallax),
            "vale" => vale(&mut c, time, parallax),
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
}

fn paint_into(c: &Canvas, out: &mut ColorImage) {
    if out.size != [c.w, c.h] {
        *out = ColorImage::new([c.w, c.h], Color32::BLACK);
    }
    out.pixels.copy_from_slice(&c.px);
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

