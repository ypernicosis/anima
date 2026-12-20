//! The project document (`.tcena`, JSON): shot (camera, sun, sky), look (haze + grade) and the
//! scene description (generators + imported `.tmodel` models). Field names and defaults follow the
//! cinematic-city kit's `shot.json` and `look.json`, so a study of the kit carries over unchanged.

use crate::math::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FORMAT: &str = "techne.tcena";
pub const EXT: &str = "tcena";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraKey {
    /// 0..1 position of the key along the move.
    pub at: f32,
    /// where the camera stands (metres, +Z up)
    pub loc: [f32; 3],
    /// the point it looks at
    pub look: [f32; 3],
}
impl Default for CameraKey {
    fn default() -> Self {
        CameraKey { at: 0.0, loc: [0.0, -23.0, 192.0], look: [-14.0, 206.0, 0.0] }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sun {
    /// degrees above the horizon (negative = blue hour / after sunset)
    pub elevation: f32,
    /// compass direction (degrees on the ground: 0 = +X, 90 = +Y) that shadows fall toward
    pub shadow_direction: f32,
    pub strength: f32,
    pub color: [f32; 3],
}
impl Default for Sun {
    fn default() -> Self {
        Sun { elevation: 27.0, shadow_direction: -57.5, strength: 6.9, color: [1.0, 0.83, 0.64] }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sky {
    pub strength: f32,
    pub saturation: f32,
}
impl Default for Sky {
    fn default() -> Self {
        Sky { strength: 0.115, saturation: 0.52 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sunmap {
    pub center: [f32; 3],
    pub size: f32,
}
impl Default for Sunmap {
    fn default() -> Self {
        Sunmap { center: [0.0, 150.0, 60.0], size: 460.0 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Shot {
    pub fps: f32,
    pub frames: u32,
    /// width / height of the picture (2.388 is wide cinema)
    pub aspect: f32,
    /// drone/crane float: centimetres of drift and hundredths of a degree of tilt
    pub float: f32,
    pub camera_keys: Vec<CameraKey>,
    /// focal length in millimetres on a 36 mm sensor
    pub lens: f32,
    /// ease the move with a smoothstep
    pub ease: bool,
    pub sun: Sun,
    pub sky: Sky,
    pub sunmap: Sunmap,
    /// near and far clip of the camera in metres
    pub clip: [f32; 2],
}
impl Default for Shot {
    fn default() -> Self {
        Shot {
            fps: 24.0,
            frames: 240,
            aspect: 2.388,
            float: 1.0,
            camera_keys: vec![CameraKey::default(), CameraKey { at: 1.0, loc: [0.0, 22.0, 192.0], look: [-11.0, 187.0, 0.0] }],
            lens: 32.0,
            ease: false,
            sun: Sun::default(),
            sky: Sky::default(),
            sunmap: Sunmap::default(),
            clip: [0.5, 5000.0],
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Haze {
    pub dens: f32,
    pub h0: f32,
    pub hs: f32,
    pub floor: f32,
    pub lo: f32,
    pub y0: f32,
    pub y1: f32,
    pub near: f32,
    pub far: f32,
    pub x_clear: f32,
    pub g: f32,
    pub noise: f32,
    /// light in sunny air (rgb)
    pub sun: [f32; 3],
    /// light in all air (rgb)
    pub sky: [f32; 3],
    /// clump size in metres (x, y, z)
    pub cell: [f32; 3],
}
impl Default for Haze {
    fn default() -> Self {
        // the film's values (pipeline/atmos.py P + look.json)
        Haze { dens: 0.0014, h0: 0.0, hs: 44.0, floor: 0.10, lo: 0.14, y0: -25.0, y1: 135.0, near: 105.0, far: 480.0, x_clear: 40.0, g: 0.35, noise: 0.34, sun: [3.35, 3.20, 3.10], sky: [0.23, 0.245, 0.28], cell: [7.5, 7.5, 4.6] }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Grade {
    pub exposure: f32,
    pub contrast: f32,
    pub pivot: f32,
    pub sat: f32,
    pub shadow: [f32; 3],
    pub high: [f32; 3],
    pub vig: f32,
    /// second darkening of two corners (the film's plate); 0 switches it off
    pub burn: f32,
    pub grain: f32,
    pub glow: f32,
    pub lift: f32,
    pub black: f32,
}
impl Default for Grade {
    fn default() -> Self {
        // comp.py G defaults, with burn off for other shots
        Grade { exposure: 1.95, contrast: 1.30, pivot: 0.32, sat: 1.06, shadow: [1.0, 0.985, 1.03], high: [1.085, 0.990, 0.915], vig: 0.46, burn: 0.0, grain: 0.0045, glow: 0.09, lift: 0.0045, black: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Look {
    pub haze: Haze,
    pub grade: Grade,
}

/// One entry of the scene: either a built-in generator (a city kit) or a `.tmodel` model imported
/// from the visual studio's modeling mode. `params` carries generator options.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SceneEntry {
    pub name: String,
    /// built-in generator id: "cidade" (city grid), "quarteirao" (starter block), "terreno" (ground+streets) ... or empty
    pub generator: Option<String>,
    /// path to a `.tmodel` (relative to the project folder) imported from the modeling mode
    pub model: Option<String>,
    pub seed: i64,
    pub location: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
    pub visible: bool,
    pub params: serde_json::Value,
}
impl SceneEntry {
    pub fn visible(&self) -> bool {
        self.visible
    }
}

fn default_true() -> bool {
    true
}
fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

/// The scene list with a forgiving deserializer (visible defaults to true, scale to 1).
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SceneSpec {
    #[serde(deserialize_with = "entries")]
    pub objects: Vec<SceneEntry>,
}

fn entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<SceneEntry>, D::Error> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        name: String,
        #[serde(default)]
        generator: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        seed: i64,
        #[serde(default)]
        location: [f32; 3],
        #[serde(default)]
        rotation: [f32; 3],
        #[serde(default)]
        scale: Option<[f32; 3]>,
        #[serde(default = "default_true")]
        visible: bool,
        #[serde(default)]
        params: serde_json::Value,
    }
    let raws = Vec::<Raw>::deserialize(d)?;
    Ok(raws
        .into_iter()
        .map(|r| SceneEntry { name: r.name, generator: r.generator, model: r.model, seed: r.seed, location: r.location, rotation: r.rotation, scale: r.scale.unwrap_or_else(default_scale), visible: r.visible, params: r.params })
        .collect())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub shot: Shot,
    pub look: Look,
    pub scene: SceneSpec,
}

impl Default for Project {
    fn default() -> Self {
        Project { format: FORMAT.into(), version: 1, name: "minha cidade".into(), shot: Shot::default(), look: Look::default(), scene: SceneSpec::default() }
    }
}

impl Project {
    pub fn load(path: &Path) -> Result<Project, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{e}"))?;
        let mut p: Project = serde_json::from_str(&text).map_err(|e| format!("{e}"))?;
        if p.format.is_empty() {
            p.format = FORMAT.into();
        }
        Ok(p)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }
    /// The project's frames go 1..=frames (the kit's timeline); frame 0 is allowed and clamps.
    pub fn default_frame(&self) -> f32 {
        ((self.shot.frames.max(1)) as f32 * 0.5 + 0.402).round()
    }
    /// Camera position and target at a frame: linear interpolation between keys, eased with a
    /// smoothstep when `ease` is on (`templates/shot.py: setup_camera`). A 0..1 key parameter.
    pub fn camera_at(&self, frame: f32) -> (V3, V3) {
        let n = self.shot.frames.max(1) as f32;
        let u = ((frame - 1.0) / (n - 1.0).max(1e-6)).clamp(0.0, 1.0);
        let v = if self.shot.ease {
            u * u * (3.0 - 2.0 * u)
        } else {
            u
        };
        let keys = &self.shot.camera_keys;
        if keys.is_empty() {
            return ([0.0, -23.0, 192.0], [-14.0, 206.0, 0.0]);
        }
        let ats: Vec<f32> = keys.iter().map(|k| k.at).collect();
        let mut loc = [0.0; 3];
        let mut look = [0.0; 3];
        for i in 0..3 {
            loc[i] = interp(v, &ats, &keys.iter().map(|k| k.loc[i]).collect::<Vec<_>>());
            look[i] = interp(v, &ats, &keys.iter().map(|k| k.look[i]).collect::<Vec<_>>());
        }
        (loc, look)
    }
    /// Sun direction (unit vector pointing TOWARD the sun) from elevation + shadow_direction.
    pub fn sun_dir(&self) -> V3 {
        let el = self.shot.sun.elevation.to_radians();
        let az = (self.shot.sun.shadow_direction + 180.0).to_radians();
        [az.cos() * el.cos(), az.sin() * el.cos(), el.sin()]
    }
}
