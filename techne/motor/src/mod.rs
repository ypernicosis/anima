//! The studio's own engine: a software 3D renderer with a stable-fluids fog,
//! built for the dev studio's simulation viewport and for the films it exports.
//!
//! - `math`   — the five matrices it needs
//! - `gltf`   — reads a `.glb` (nodes, skin, animation) straight from disk
//! - `fluid`  — Stam's stable fluids on a 2-D grid with vorticity confinement
//! - `render` — rasterizer for the character, shadow map, volumetric raymarch
//! - `scene`  — scenes, camera paths and the frame compositor
//! - `text`   — the ateliet's lettering
//!
//! Núcleo da engine de jogos 3D própria:
//! - `variant`   — `Variant` tipado + parser/formatter determinístico
//! - `uid`       — `Uid` estável (`uid://...`) determinístico
//! - `doc`       — documento genérico em seções (`[tipo ...]` + `chave = Variant`)
//! - `project`   — `.tanima` (projeto), com `get_setting`/`set_setting`
//! - `cena`      — `.tcena` (`anima.cena`): nós, primitivas, luzes, corpos, ext/sub, instâncias
//! - `resource`  — `.trec` (`ResourceDoc`), `ExtResource`/`SubResource`, `ResourceLoader`/`ResourceSaver`
//! - `material`  — `.tmat` legado/alias de Material (grava `.trec` tipado)
//! - `script`    — `.tscript` (ScriptDoc; parser GDScript-like sem runtime)
//! - `import`    — `.timport` (sidecar de importação com hash)
//! - `mesh3d`    — primitivas, `.glb` e `.tmodel` para o preview
//! - `world`     — runtime, física 3D determinística (1/60 s), gatilhos, câmera
//! - `preview3d` — preview software RGBA (z-buffer, luz direcional)
//! - `game`      — bundle `anima.game` v2 (exportar/importar)
//!
//! No GPU and no window: the same code draws the viewport and the film.

pub mod cena;
pub mod doc;
pub mod film;
pub mod fluid;
pub mod game;
pub mod gltf;
pub mod gpu;
pub mod import;
pub mod material;
pub mod math;
pub mod mesh3d;
pub mod preview3d;
pub mod project;
pub mod render;
pub mod resource;
pub mod scene;
pub mod script;
pub mod shaders;
pub mod text;
pub mod uid;
pub mod variant;
pub mod volume;
pub mod world;

pub use cena::{
    BodyDef, CameraDef, Cena, CollisionDef, CollisionShape, LightDef, Node, NodeKind, PrimitiveDef,
    Transform,
};
pub use doc::{Document, Property, Section};
pub use game::{export_game, import_game, GameManifest, ImportedGame};
pub use gltf::{Anim, Glb};
pub use import::ImportSidecar;
pub use material::Material;
pub use math::{v3, M4, V3};
pub use preview3d::render_preview;
pub use project::{PhysicsConfig, Project};
pub use render::Camera;
pub use resource::{ExtResource, ResourceDoc, ResourceLoader, ResourceSaver, SubResource};
pub use scene::{default_scenes, Engine, Scene};
pub use script::{ExportDef, MethodDef, ScriptDoc, SignalDef};
pub use uid::Uid;
pub use variant::{Aabb, ParseError, Rect2, Transform3D, Variant, AABB};
pub use world::{
    AreaState, CharacterController, GameCamera, PlayerInput, RigidBodyState, Shape, StaticCollider,
    TriggerEvent, World,
};

use std::path::Path;

/// Loads a `.glb` with its textures.
pub fn load_glb(path: &Path) -> Option<Glb> {
    let bytes = std::fs::read(path).ok()?;
    Glb::parse(&bytes, |data, mime| {
        let fmt = if mime.contains("jpeg") {
            image::ImageFormat::Jpeg
        } else {
            image::ImageFormat::Png
        };
        let img = image::load_from_memory_with_format(data, fmt)
            .ok()?
            .to_rgba8();
        let (w, h) = img.dimensions();
        let mut px = Vec::with_capacity((w * h) as usize);
        for p in img.pixels() {
            // sRGB -> linear, so lighting is done in linear space
            let f = |v: u8| {
                let s = v as f32 / 255.0;
                if s <= 0.04045 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            };
            px.push([f(p[0]), f(p[1]), f(p[2]), p[3] as f32 / 255.0]);
        }
        Some(gltf::Tex {
            w: w as usize,
            h: h as usize,
            px,
        })
    })
}

/// A rendered frame, 8-bit RGBA.
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

impl Frame {
    pub fn pixels(&self) -> &[u8] {
        &self.rgba
    }
    /// Writes a PNG (a sequence of PPMs ate the disk: 1.3 MB a frame).
    pub fn write_png(&self, path: &Path) -> std::io::Result<()> {
        let img = image::RgbaImage::from_raw(self.w as u32, self.h as u32, self.rgba.clone())
            .ok_or_else(|| std::io::Error::other("buffer"))?;
        img.save(path)
            .map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// Writes a PPM (P6) — ffmpeg reads the sequence without another dependency.
    pub fn write_ppm(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
        write!(f, "P6\n{} {}\n255\n", self.w, self.h)?;
        let mut buf = Vec::with_capacity(self.w * self.h * 3);
        for p in self.rgba.as_chunks::<4>().0 {
            buf.extend_from_slice(&p[0..3]);
        }
        f.write_all(&buf)
    }
}

/// Filmic curve + sRGB gamma in a table: `powf` per channel per pixel was a
/// third of a 720p frame.
const LUT_N: usize = 4096;
const LUT_MAX: f32 = 8.0;

fn lut() -> &'static [u8] {
    use std::sync::OnceLock;
    static LUT: OnceLock<Vec<u8>> = OnceLock::new();
    LUT.get_or_init(|| {
        (0..=LUT_N)
            .map(|i| {
                let x = i as f32 / LUT_N as f32 * LUT_MAX;
                let t = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
                (t.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8
            })
            .collect()
    })
}

#[inline(always)]
fn tone(c: f32, exposure: f32) -> u8 {
    let x = (c * exposure).max(0.0);
    let i = (x * (LUT_N as f32 / LUT_MAX)) as usize;
    lut()[i.min(LUT_N)]
}

pub struct Compose {
    pub split: bool,
    pub labels: bool,
    pub exposure: f32,
}

impl Default for Compose {
    fn default() -> Self {
        Compose {
            split: true,
            labels: true,
            exposure: 1.0,
        }
    }
}

impl Engine {
    /// Renders the current scene into an 8-bit RGBA frame.
    pub fn frame(&mut self, w: usize, h: usize, compose: &Compose) -> Frame {
        let mut out = vec![0u8; w * h * 4];
        let half = if compose.split { w / 2 } else { w };
        let prof = std::env::var("MOTOR_PROFILE").is_ok();
        let tp = std::time::Instant::now();
        // One shadow map, one volume, one floor pass per frame: the two panels
        // see the same world, only the fog differs.
        let shadow = self.build_shadow();
        let sq = shadow.as_ref().map(|(d, vp)| render::ShadowQuery {
            depth: d,
            res: 256,
            vp: *vp,
        });
        self.refresh_volume(sq.as_ref());
        let vol = std::mem::take(&mut self.vol);
        let cam = match &self.cam_override {
            Some(c) => render::Camera {
                eye: c.eye,
                target: c.target,
                fovy: c.fovy,
            },
            None => self.scenes[self.scene].camera(self.time, self.char_pos.y),
        };
        let look_panel = {
            let mut l = self.scenes[self.scene].look.clone();
            l.stir = 0.0;
            l
        };
        let char_xform = match &self.glb {
            Some(g) => render::model_matrix(g, self.char_pos, self.char_yaw, self.char_height),
            None => M4::identity(),
        };
        // the character is rasterised once, at full resolution, for both panels
        if prof {
            eprintln!(
                "  volume+shadow: {:.1} ms",
                tp.elapsed().as_secs_f64() * 1000.0
            );
        }
        let tp = std::time::Instant::now();
        let char_full = match &self.glb {
            Some(g) => render::rasterize(
                g,
                self.anim.as_ref(),
                self.anim_t,
                &char_xform,
                &cam,
                half,
                h,
                &look_panel,
            ),
            None => render::CharBuf {
                w: half,
                h,
                t: vec![f32::MAX; half * h],
                col: vec![[0.0; 3]; half * h],
            },
        };
        let sw = half.div_ceil(2);
        let sh = h.div_ceil(2);
        if prof {
            eprintln!(
                "  personagem: {:.1} ms",
                tp.elapsed().as_secs_f64() * 1000.0
            );
        }
        let tp = std::time::Instant::now();
        let (surf, sdep) = self.build_surfaces(sw, sh, &look_panel, sq.as_ref());
        if prof {
            eprintln!(
                "  chão ({sw}x{sh}): {:.1} ms",
                tp.elapsed().as_secs_f64() * 1000.0
            );
        }
        let tp = std::time::Instant::now();
        let panel = |which: usize| -> Vec<[f32; 3]> {
            self.render_panel(which, half, h, &vol, &surf, &sdep, sw, sh, &char_full)
        };
        let panels = if compose.split {
            (panel(0), panel(1))
        } else {
            let p = panel(0);
            (p.clone(), p)
        };
        if prof {
            eprintln!("  painéis: {:.1} ms", tp.elapsed().as_secs_f64() * 1000.0);
        }
        self.vol = vol;
        let scene = &self.scenes[self.scene];
        let expo = compose.exposure * scene.look.exposure;
        let both = [&panels.0, &panels.1];
        let count = if compose.split { 2 } else { 1 };
        for (pi, panel) in both.iter().take(count).enumerate() {
            let x0 = pi * half;
            for y in 0..h {
                for x in 0..half {
                    let c = panel[y * half + x];
                    // a touch of grain, fixed per pixel so it does not crawl
                    let h = ((x as u32).wrapping_mul(73856093)
                        ^ (y as u32).wrapping_mul(19349663)
                        ^ (pi as u32).wrapping_mul(83492791)) as f32
                        / 4294967295.0;
                    let n = (h - 0.5) * 0.020;
                    let i = ((y * w) + x0 + x) * 4;
                    out[i] = tone(c[0] + n, expo);
                    out[i + 1] = tone(c[1] + n, expo);
                    out[i + 2] = tone(c[2] + n, expo);
                    out[i + 3] = 255;
                }
            }
        }
        if compose.split {
            // hairline between the two panels
            for y in 0..h {
                let i = (y * w + half) * 4;
                out[i] = 96;
                out[i + 1] = 94;
                out[i + 2] = 88;
                out[i + 3] = 255;
            }
        }
        if compose.labels {
            if let Some(face) = face() {
                let paper = [0.957, 0.949, 0.925];
                for pi in 0..if compose.split { 2 } else { 1 } {
                    let x0 = (pi * half) as f32;
                    let title = if pi == 0 {
                        "Stable Fluids"
                    } else {
                        "Stable Fluids + Stir"
                    };
                    face.draw(
                        &mut out,
                        w,
                        h,
                        title,
                        x0 + 26.0,
                        44.0,
                        21.0,
                        0.6,
                        paper,
                        0.94,
                    );
                    let sub = scene.look.label.to_uppercase();
                    face.draw(
                        &mut out,
                        w,
                        h,
                        &sub,
                        x0 + 27.0,
                        64.0,
                        11.0,
                        2.4,
                        paper,
                        0.62,
                    );
                    text::hairline(
                        &mut out,
                        w,
                        h,
                        x0 + 27.0,
                        72.0,
                        x0 + 27.0 + 150.0,
                        paper,
                        0.22,
                    );
                }
                let credit = "LADY OF STEEL  ·  TECHNE  ·  ENGINE PRÓPRIA";
                face.draw(
                    &mut out,
                    w,
                    h,
                    credit,
                    26.0,
                    h as f32 - 22.0,
                    9.5,
                    2.2,
                    paper,
                    0.38,
                );
            }
        }
        Frame { w, h, rgba: out }
    }
}

/// The opening card: paper lettering on ink, with the ateliet's hairline.
pub fn card(w: usize, h: usize, big: &str, small: &str, tag: &str) -> Frame {
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let v = 0.035 + 0.020 * (1.0 - y as f32 / h as f32);
        for x in 0..w {
            let n = (((x * 73 + y * 151) % 37) as f32 / 37.0 - 0.5) * 0.006;
            let i = (y * w + x) * 4;
            let c = ((v + n) * 255.0).clamp(0.0, 255.0) as u8;
            out[i] = c;
            out[i + 1] = c;
            out[i + 2] = (c as f32 * 1.03).clamp(0.0, 255.0) as u8;
            out[i + 3] = 255;
        }
    }
    if let Some(face) = face() {
        let paper = [0.94, 0.93, 0.90];
        let x = w as f32 * 0.10;
        let y = h as f32 * 0.52;
        face.draw(
            &mut out,
            w,
            h,
            big,
            x,
            y,
            (h as f32 * 0.085).max(18.0),
            1.2,
            paper,
            0.95,
        );
        text::hairline(
            &mut out,
            w,
            h,
            x,
            y + 22.0,
            x + w as f32 * 0.20,
            paper,
            0.30,
        );
        face.draw(
            &mut out,
            w,
            h,
            &small.to_uppercase(),
            x,
            y + 48.0,
            12.0,
            2.6,
            paper,
            0.62,
        );
        face.draw(
            &mut out,
            w,
            h,
            &tag.to_uppercase(),
            x,
            h as f32 - 40.0,
            10.0,
            2.2,
            paper,
            0.34,
        );
    }
    Frame { w, h, rgba: out }
}

fn face() -> Option<text::Face<'static>> {
    const CANDIDATES: [&str; 4] = [
        "/System/Library/Fonts/Supplemental/Archivo Narrow.ttf",
        "/Library/Fonts/ArchivoNarrow-Regular.ttf",
        "/System/Library/Fonts/Monaco.ttf",
        "C:\\Windows\\Fonts\\segoeui.ttf",
    ];
    for p in CANDIDATES {
        if let Ok(bytes) = std::fs::read(p) {
            if let Some(f) = text::Face::new(Box::leak(bytes.into_boxed_slice())) {
                return Some(f);
            }
        }
    }
    None
}
