//! Zeron's parallax scenes, with Zeron's own art. Each scene is a stack of
//! WebP layers, back to front: the sky stays still and each nearer cut-out
//! follows the pointer a little more, so the card has depth. The art and the
//! scene list come from `zeronsh/zeron` (`plugins-builtin/parallax-scenes`,
//! MIT), vendored under `assets/zeron/parallax` and `third_party/zeron`.

use eframe::egui::{Color32, ColorImage};

/// (id, title, layers back to front). The ids are prefixed so they do not
/// collide with the scenes drawn by the app itself.
pub const SCENES: [(&str, &str, &[&str]); 14] = [
    ("z-violet-dusk", "Crepúsculo violeta", &["sky", "far", "near"]),
    ("z-aurora", "Aurora do Zeron", &["sky", "far", "near"]),
    ("z-blossom", "Florescimento", &["sky", "far", "near", "detail"]),
    ("z-lighthouse", "Farol", &["sky", "far", "near"]),
    ("z-canyon", "Cânion", &["back", "mid", "near", "detail"]),
    ("z-lotus", "Lótus", &["back", "far", "near"]),
    ("z-icebergs", "Icebergs", &["back", "far", "near"]),
    ("z-wheat", "Trigo", &["back", "far", "near"]),
    ("z-volcano", "Vulcão", &["back", "far", "near"]),
    ("z-terraces", "Terraços", &["back", "far", "near"]),
    ("z-surf", "Surf", &["back", "far", "near"]),
    ("z-saturnine", "Saturnino", &["back", "far", "near", "detail"]),
    ("z-rooftops", "Telhados", &["back", "far", "near"]),
    ("z-station", "Estação", &["back", "far", "near"]),
];

fn art(id: &str, layer: &str) -> Option<&'static [u8]> {
    macro_rules! a {
        ($scene:literal, $layer:literal) => {
            include_bytes!(concat!("../../assets/zeron/parallax/", $scene, "/", $layer, ".webp")).as_slice()
        };
    }
    Some(match (id, layer) {
        ("violet-dusk", "sky") => a!("violet-dusk", "sky"),
        ("violet-dusk", "far") => a!("violet-dusk", "far"),
        ("violet-dusk", "near") => a!("violet-dusk", "near"),
        ("aurora", "sky") => a!("aurora", "sky"),
        ("aurora", "far") => a!("aurora", "far"),
        ("aurora", "near") => a!("aurora", "near"),
        ("blossom", "sky") => a!("blossom", "sky"),
        ("blossom", "far") => a!("blossom", "far"),
        ("blossom", "near") => a!("blossom", "near"),
        ("blossom", "detail") => a!("blossom", "detail"),
        ("lighthouse", "sky") => a!("lighthouse", "sky"),
        ("lighthouse", "far") => a!("lighthouse", "far"),
        ("lighthouse", "near") => a!("lighthouse", "near"),
        ("canyon", "back") => a!("canyon", "back"),
        ("canyon", "mid") => a!("canyon", "mid"),
        ("canyon", "near") => a!("canyon", "near"),
        ("canyon", "detail") => a!("canyon", "detail"),
        ("lotus", "back") => a!("lotus", "back"),
        ("lotus", "far") => a!("lotus", "far"),
        ("lotus", "near") => a!("lotus", "near"),
        ("icebergs", "back") => a!("icebergs", "back"),
        ("icebergs", "far") => a!("icebergs", "far"),
        ("icebergs", "near") => a!("icebergs", "near"),
        ("wheat", "back") => a!("wheat", "back"),
        ("wheat", "far") => a!("wheat", "far"),
        ("wheat", "near") => a!("wheat", "near"),
        ("volcano", "back") => a!("volcano", "back"),
        ("volcano", "far") => a!("volcano", "far"),
        ("volcano", "near") => a!("volcano", "near"),
        ("terraces", "back") => a!("terraces", "back"),
        ("terraces", "far") => a!("terraces", "far"),
        ("terraces", "near") => a!("terraces", "near"),
        ("surf", "back") => a!("surf", "back"),
        ("surf", "far") => a!("surf", "far"),
        ("surf", "near") => a!("surf", "near"),
        ("saturnine", "back") => a!("saturnine", "back"),
        ("saturnine", "far") => a!("saturnine", "far"),
        ("saturnine", "near") => a!("saturnine", "near"),
        ("saturnine", "detail") => a!("saturnine", "detail"),
        ("rooftops", "back") => a!("rooftops", "back"),
        ("rooftops", "far") => a!("rooftops", "far"),
        ("rooftops", "near") => a!("rooftops", "near"),
        ("station", "back") => a!("station", "back"),
        ("station", "far") => a!("station", "far"),
        ("station", "near") => a!("station", "near"),
        _ => return None,
    })
}

struct Layer {
    w: usize,
    h: usize,
    px: Vec<Color32>,
}

impl Layer {
    fn decode(bytes: &[u8]) -> Option<Self> {
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = (img.width() as usize, img.height() as usize);
        let px = img.pixels().map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3])).collect();
        Some(Self { w, h, px })
    }

    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        // Bilinear, clamped at the edges.
        let x = x.clamp(0.0, self.w as f32 - 1.0);
        let y = y.clamp(0.0, self.h as f32 - 1.0);
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let p = |xx: usize, yy: usize| {
            let c = self.px[yy * self.w + xx];
            [c.r() as f32, c.g() as f32, c.b() as f32, c.a() as f32]
        };
        let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
        let mut out = [0.0; 4];
        for i in 0..4 {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            out[i] = top + (bottom - top) * fy;
        }
        out
    }
}

pub struct Scene {
    layers: Vec<Layer>,
}

impl Scene {
    /// Decodes one scene's layers. The caller asks only for the scene in use.
    pub fn new(id: &str) -> Option<Self> {
        let name = id.strip_prefix("z-")?;
        let (_, _, layers) = SCENES.iter().find(|s| s.0 == id)?;
        let mut decoded = Vec::with_capacity(layers.len());
        for layer in *layers {
            decoded.push(Layer::decode(art(name, layer)?)?);
        }
        (!decoded.is_empty()).then_some(Self { layers: decoded })
    }

    /// Composes the layers for a `w` by `h` picture. `time` is unused for now
    /// (the art is still); `par` is the eased pointer in -1..1.
    pub fn render(&self, w: usize, h: usize, _time: f32, par: [f32; 2]) -> ColorImage {
        let w = w.max(2);
        let h = h.max(2);
        let mut out = vec![Color32::BLACK; w * h];
        for (depth, layer) in self.layers.iter().enumerate() {
            let d = depth as f32;
            // The nearest layer moves most; every layer is a little wider
            // than the frame so its edge never shows as it moves.
            let over = 1.10 + 0.025 * d;
            let scale = (w as f32 / layer.w.max(1) as f32).max(h as f32 / layer.h.max(1) as f32) * over;
            let dw = layer.w as f32 * scale;
            let dh = layer.h as f32 * scale;
            let ox = (w as f32 - dw) * 0.5 + par[0].clamp(-1.0, 1.0) * d * 14.0;
            let oy = (h as f32 - dh) * 0.5 + par[1].clamp(-1.0, 1.0) * d * 9.0;
            let mut i = 0;
            for y in 0..h {
                let sy = (y as f32 + 0.5 - oy) / scale;
                for x in 0..w {
                    let sx = (x as f32 + 0.5 - ox) / scale;
                    let s = layer.sample(sx, sy);
                    let a = (s[3] / 255.0).clamp(0.0, 1.0);
                    if a <= 0.0 {
                        i += 1;
                        continue;
                    }
                    let under = out[i];
                    let mix = |u: u8, s: f32| (u as f32 + (s - u as f32) * a).round().clamp(0.0, 255.0) as u8;
                    out[i] = Color32::from_rgb(mix(under.r(), s[0]), mix(under.g(), s[1]), mix(under.b(), s[2]));
                    i += 1;
                }
            }
        }
        ColorImage::new([w, h], out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeron_scenes_decode_and_compose() {
        assert_eq!(SCENES.len(), 14);
        for (id, _, layers) in SCENES {
            let scene = Scene::new(id).unwrap_or_else(|| panic!("{id} did not decode"));
            assert_eq!(scene.layers.len(), layers.len());
        }
        let scene = Scene::new("z-violet-dusk").unwrap();
        let a = scene.render(48, 32, 0.0, [0.0, 0.0]);
        let b = scene.render(48, 32, 0.0, [1.0, 0.0]);
        assert_eq!(a.resolution(), [48, 32]);
        assert!(a.pixels().iter().any(|p| *p != Color32::BLACK));
        assert!(a.pixels() != b.pixels(), "the pointer parallax moves the layers");
    }
}
