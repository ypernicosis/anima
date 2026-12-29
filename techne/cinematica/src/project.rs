//! The city/scenario project document (`.tcidade`, JSON): shot (camera, sun, sky), look (haze + grade)
//! and the scene description (generators + imported `.tmodel` models). Field names and defaults
//! follow the cinematic-city kit's `shot.json` and `look.json`, so a study of the kit carries over
//! unchanged. `.tcena` belongs exclusively to the 3D engine's native scenes (`anima.cena`); older
//! city projects stored as `.tcena` with `format: "techne.tcena"` are still read and migrate to the
//! `.tcidade` format automatically.
//!
//! Compatibility with the official kit repository (`0xGoldTooth/cinematic-city-blender`, MIT):
//! [`Project::from_kit`], [`Project::apply_kit`] and [`Project::save_kit`] read and write the
//! `shot.json` / `look.json` pair directly. Keys that the kit uses but [`Shot`] / [`Look`] do not
//! model (`modules`, `moving_collections`, `solve`, `ridge_far`, ...) are kept verbatim in
//! `meta["kit"]` (`{"shot": {...}, "look": {...}}`) and re-inserted on save.

use crate::math::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Formato atual do projeto de cidade/cenário. O antigo `"techne.tcena"` é aceito
/// na leitura e normalizado para este valor (a extensão `.tcena` é exclusiva das
/// cenas nativas da engine 3D, `anima.cena`).
pub const FORMAT: &str = "techne.tcidade";
pub const FORMAT_LEGACY: &str = "techne.tcena";
pub const EXT: &str = "tcidade";
pub const EXT_LEGACY: &str = "tcena";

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
        CameraKey {
            at: 0.0,
            loc: [0.0, -23.0, 192.0],
            look: [-14.0, 206.0, 0.0],
        }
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
        Sun {
            elevation: 27.0,
            shadow_direction: -57.5,
            strength: 6.9,
            color: [1.0, 0.83, 0.64],
        }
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
        Sky {
            strength: 0.115,
            saturation: 0.52,
        }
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
        Sunmap {
            center: [0.0, 150.0, 60.0],
            size: 460.0,
        }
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
            camera_keys: vec![
                CameraKey::default(),
                CameraKey {
                    at: 1.0,
                    loc: [0.0, 22.0, 192.0],
                    look: [-11.0, 187.0, 0.0],
                },
            ],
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
        Haze {
            dens: 0.0014,
            h0: 0.0,
            hs: 44.0,
            floor: 0.10,
            lo: 0.14,
            y0: -25.0,
            y1: 135.0,
            near: 105.0,
            far: 480.0,
            x_clear: 40.0,
            g: 0.35,
            noise: 0.34,
            sun: [3.35, 3.20, 3.10],
            sky: [0.23, 0.245, 0.28],
            cell: [7.5, 7.5, 4.6],
        }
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
        Grade {
            exposure: 1.95,
            contrast: 1.30,
            pivot: 0.32,
            sat: 1.06,
            shadow: [1.0, 0.985, 1.03],
            high: [1.085, 0.990, 0.915],
            vig: 0.46,
            burn: 0.0,
            grain: 0.0045,
            glow: 0.09,
            lift: 0.0045,
            black: 0.0,
        }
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
        .map(|r| SceneEntry {
            name: r.name,
            generator: r.generator,
            model: r.model,
            seed: r.seed,
            location: r.location,
            rotation: r.rotation,
            scale: r.scale.unwrap_or_else(default_scale),
            visible: r.visible,
            params: r.params,
        })
        .collect())
}

fn empty_meta() -> Value {
    json!({})
}

fn meta_is_empty(v: &Value) -> bool {
    v.is_null() || v.as_object().map(|m| m.is_empty()).unwrap_or(false)
}

const SHOT_KEYS: &[&str] = &[
    "fps",
    "frames",
    "aspect",
    "float",
    "camera_keys",
    "lens",
    "ease",
    "sun",
    "sky",
    "sunmap",
    "clip",
];
const LOOK_KEYS: &[&str] = &["haze", "grade"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub shot: Shot,
    pub look: Look,
    pub scene: SceneSpec,
    /// Free-form extras: kit keys unknown to [`Shot`]/[`Look`] live under `meta["kit"]`
    /// (`{"shot": {...}, "look": {...}}`) and survive load/save/apply. Empty projects omit it.
    #[serde(default = "empty_meta", skip_serializing_if = "meta_is_empty")]
    pub meta: Value,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            format: FORMAT.into(),
            version: 1,
            name: "minha cidade".into(),
            shot: Shot::default(),
            look: Look::default(),
            scene: SceneSpec::default(),
            meta: empty_meta(),
        }
    }
}

fn read_json_object(path: &Path, what: &str) -> Result<Map<String, Value>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("não consegui ler {what} ({}): {e}", path.display()))?;
    let value: Value = serde_json::from_str(&text).map_err(|e| {
        format!(
            "{what} inválido ({}): JSON mal formado: {e}",
            path.display()
        )
    })?;
    match value {
        Value::Object(m) => Ok(m),
        _ => Err(format!(
            "{what} inválido ({}): esperado um objeto JSON",
            path.display()
        )),
    }
}

fn extras_of(obj: &Map<String, Value>, known: &[&str]) -> Value {
    let mut out = Map::new();
    for (k, v) in obj {
        if !known.contains(&k.as_str()) {
            out.insert(k.clone(), v.clone());
        }
    }
    Value::Object(out)
}

/// Read a kit `shot.json`/`look.json` pair, returning the typed shot/look and the unknown-key
/// extras as `{"shot": {...}, "look": {...}}`.
fn load_kit_pair(shot_path: &Path, look_path: &Path) -> Result<(Shot, Look, Value), String> {
    let sm = read_json_object(shot_path, "shot.json")?;
    let lm = read_json_object(look_path, "look.json")?;
    let shot: Shot = serde_json::from_value(Value::Object(sm.clone()))
        .map_err(|e| format!("shot inválido ({}): {e}", shot_path.display()))?;
    let look: Look = serde_json::from_value(Value::Object(lm.clone()))
        .map_err(|e| format!("look inválido ({}): {e}", look_path.display()))?;
    let kit = json!({
        "shot": extras_of(&sm, SHOT_KEYS),
        "look": extras_of(&lm, LOOK_KEYS),
    });
    Ok((shot, look, kit))
}

fn merge_extras(dst: &mut Value, extras: Option<&Value>) {
    if let (Some(d), Some(Value::Object(src))) = (dst.as_object_mut(), extras) {
        for (k, v) in src {
            // Known fields serialized from Shot/Look stay authoritative; extras only fill keys
            // the typed structs do not produce (`modules`, `ridge_far`, `solve`, ...).
            d.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
}

static NEXT_TMP: AtomicU64 = AtomicU64::new(0);

fn write_json_atomic(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("arquivo.json");
    let n = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".{fname}.tmp-{}-{n}", std::process::id()));
    std::fs::write(&tmp, text.as_bytes())
        .map_err(|e| format!("não consegui escrever {}: {e}", tmp.display()))?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("não consegui gravar {}: {e}", path.display()));
    }
    Ok(())
}

impl Project {
    /// Lê um projeto `.tcidade` (ou um antigo `.tcena` de cidade com
    /// `format: "techne.tcena"` / vazio). O campo `format` é normalizado para
    /// [`FORMAT`] em memória; o próximo `save` grava o formato/extensão novos.
    /// Um `.tcena` de cena da engine (`anima.cena`) ou um arquivo texto novo do
    /// motor não é confundido com projeto de cidade/cenário.
    pub fn load(path: &Path) -> Result<Project, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler {}: {e}", path.display()))?;
        let trimmed = text.trim_start();
        if trimmed.starts_with('[') {
            return Err(format!(
                "{}: este arquivo é uma cena/recurso nativo da engine 3D, não um projeto de cidade/cenário (.tcidade)",
                path.display()
            ));
        }
        let value: Value = serde_json::from_str(&text).map_err(|e| {
            format!(
                "{}: projeto de cidade/cenário inválido: {e}",
                path.display()
            )
        })?;
        let obj = value.as_object().ok_or_else(|| {
            format!(
                "{}: projeto de cidade/cenário deve ser um objeto JSON",
                path.display()
            )
        })?;
        let format = obj
            .get("format")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if format == "anima.cena" || format.starts_with("anima.") {
            return Err(format!(
                "{}: este .tcena é uma cena da engine 3D ({}), não um projeto de cidade/cenário (.tcidade)",
                path.display(),
                format
            ));
        }
        let mut p: Project = serde_json::from_value(value).map_err(|e| {
            format!(
                "{}: projeto de cidade/cenário inválido: {e}",
                path.display()
            )
        })?;
        if p.format.is_empty() || p.format == FORMAT_LEGACY || p.format == "techne.tfilme" {
            p.format = FORMAT.into();
        }
        if p.meta.is_null() {
            p.meta = empty_meta();
        }
        Ok(p)
    }

    /// Migra um arquivo antigo no disco: se `path` ainda tem extensão `.tcena`
    /// (formato antigo de cidade), grava o irmão `.tcidade` no formato atual
    /// sem apagar o original e devolve o novo caminho. Se já é `.tcidade` (ou
    /// outra extensão), apenas devolve `path`.
    pub fn migrate_legacy_path(path: &Path) -> Result<PathBuf, String> {
        let is_legacy_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(EXT_LEGACY));
        if !is_legacy_ext {
            return Ok(path.to_path_buf());
        }
        let p = Project::load(path)?;
        let target = path.with_extension(EXT);
        if target != path {
            p.save(&target)?;
        }
        Ok(target)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let mut clean = self.clone();
        clean.format = FORMAT.into();
        let text = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    /// Load a kit `shot.json` + `look.json` pair into a fresh project (empty scene, default name).
    /// Unknown keys of both files are preserved in `meta["kit"]`.
    pub fn from_kit(shot_path: &Path, look_path: &Path) -> Result<Project, String> {
        let (shot, look, kit) = load_kit_pair(shot_path, look_path)?;
        let mut p = Project::default();
        p.shot = shot;
        p.look = look;
        p.meta = json!({ "kit": kit });
        Ok(p)
    }

    /// Replace only `shot` and `look` from a kit pair, keeping the current scene, name and any
    /// other `meta` keys; the kit extras are stored in `meta["kit"]`. On error nothing changes.
    pub fn apply_kit(&mut self, shot_path: &Path, look_path: &Path) -> Result<(), String> {
        let (shot, look, kit) = load_kit_pair(shot_path, look_path)?;
        self.shot = shot;
        self.look = look;
        if !self.meta.is_object() {
            self.meta = empty_meta();
        }
        if let Some(m) = self.meta.as_object_mut() {
            m.insert("kit".into(), kit);
        }
        Ok(())
    }

    /// Write `dir/shot.json` and `dir/look.json` in the official kit's schema, merging back the
    /// extras stored in `meta["kit"]`. Creates the directory and writes atomically per file.
    pub fn save_kit(&self, dir: &Path) -> Result<(PathBuf, PathBuf), String> {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
        let shot_path = dir.join("shot.json");
        let look_path = dir.join("look.json");
        let mut shot_v = serde_json::to_value(&self.shot).map_err(|e| e.to_string())?;
        let mut look_v = serde_json::to_value(&self.look).map_err(|e| e.to_string())?;
        let kit = self.meta.get("kit");
        merge_extras(&mut shot_v, kit.and_then(|k| k.get("shot")));
        merge_extras(&mut look_v, kit.and_then(|k| k.get("look")));
        write_json_atomic(&shot_path, &shot_v)?;
        write_json_atomic(&look_path, &look_v)?;
        Ok((shot_path, look_path))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn kit_dir(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("exemplos")
            .join("kit")
            .join(name)
    }

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cinematica_project_{}_{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn approx(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn from_kit_le_exemplos_reais_harbour_e_village() {
        let h = kit_dir("harbour");
        let harbour = Project::from_kit(&h.join("shot.json"), &h.join("look.json")).unwrap();
        assert!(harbour.scene.objects.is_empty());
        assert!(approx(harbour.shot.lens, 26.5, 1e-4));
        assert!(approx(harbour.shot.aspect, 2.388, 1e-4));
        assert_eq!(harbour.shot.camera_keys.len(), 2);
        assert_eq!(harbour.shot.camera_keys[0].loc, [-40.0, -26.0, 41.0]);
        assert_eq!(harbour.shot.camera_keys[0].look, [-28.0, 160.0, 16.6]);
        assert!(harbour.shot.ease);
        assert!(approx(harbour.shot.sun.elevation, 9.0, 1e-4));
        assert!(approx(harbour.shot.sun.strength, 5.0, 1e-4));
        assert_eq!(harbour.shot.sun.color, [1.0, 0.66, 0.36]);
        assert!(
            !harbour.shot.sky.saturation.is_nan()
                && approx(harbour.shot.sky.saturation, 0.75, 1e-4)
        );
        assert!(approx(harbour.look.grade.exposure, 1.85, 1e-4));
        assert!(approx(harbour.look.grade.contrast, 1.42, 1e-4));
        assert!(approx(harbour.look.grade.glow, 0.17, 1e-4));
        assert_eq!(harbour.look.haze.sun, [0.047, 0.0275, 0.011]);
        assert_eq!(harbour.meta["kit"]["shot"]["solve"], json!(""));
        assert_eq!(
            harbour.meta["kit"]["shot"]["modules"],
            json!(["quay", "stacks", "cranes", "ship", "warehouse", "far"])
        );
        assert_eq!(
            harbour.meta["kit"]["shot"]["moving_collections"],
            json!(["gulls"])
        );
        assert_eq!(harbour.meta["kit"]["look"], json!({}));

        let v = kit_dir("village");
        let village = Project::from_kit(&v.join("shot.json"), &v.join("look.json")).unwrap();
        assert!(village.scene.objects.is_empty());
        assert!(approx(village.shot.lens, 25.0, 1e-4));
        assert!(approx(village.shot.aspect, 1.85, 1e-4));
        assert_eq!(village.shot.clip, [0.5, 12000.0]);
        assert_eq!(village.shot.camera_keys[0].loc, [3.0, -68.0, 31.0]);
        assert!(approx(village.shot.sun.elevation, 3.0, 1e-4));
        assert!(approx(village.shot.sun.shadow_direction, 55.0, 1e-4));
        assert_eq!(village.shot.sun.color, [1.0, 0.46, 0.28]);
        assert!(
            !village.look.grade.exposure.is_nan()
                && approx(village.look.grade.exposure, 1.75, 1e-4)
        );
        assert!(approx(village.look.grade.vig, 0.3, 1e-4));
        assert!(approx(village.look.haze.dens, 0.0026, 1e-4));
        assert_eq!(village.meta["kit"]["shot"]["ridge_far"], json!(1500));
        assert_eq!(village.meta["kit"]["shot"]["ridge_height"], json!(330));
        assert_eq!(
            village.meta["kit"]["shot"]["modules"],
            json!([
                "terrain",
                "houses",
                "church",
                "forest",
                "dressing",
                "sky_veil",
                "smoke_spots"
            ])
        );
        assert_eq!(village.meta["kit"]["shot"]["moving_collections"], json!([]));
    }

    #[test]
    fn save_kit_roundtrip_preserva_extras_e_formato_do_repo() {
        let h = kit_dir("harbour");
        let original = Project::from_kit(&h.join("shot.json"), &h.join("look.json")).unwrap();
        let dir = tmp_dir("save_harbour");
        let out_dir = dir.join("sub").join("harbour");
        let (sp, lp) = original.save_kit(&out_dir).unwrap();
        assert!(sp.is_file() && lp.is_file());
        assert_eq!(sp.file_name().unwrap(), "shot.json");
        assert_eq!(lp.file_name().unwrap(), "look.json");

        let shot_raw: Value = serde_json::from_str(&std::fs::read_to_string(&sp).unwrap()).unwrap();
        let look_raw: Value = serde_json::from_str(&std::fs::read_to_string(&lp).unwrap()).unwrap();
        assert_eq!(
            shot_raw["modules"],
            json!(["quay", "stacks", "cranes", "ship", "warehouse", "far"])
        );
        assert_eq!(shot_raw["moving_collections"], json!(["gulls"]));
        assert_eq!(shot_raw["solve"], json!(""));
        assert!(
            shot_raw.get("meta").is_none(),
            "save_kit não deve gravar meta do .tcena"
        );
        assert!(approx(
            shot_raw["lens"].as_f64().unwrap() as f32,
            26.5,
            1e-4
        ));
        assert!(look_raw.get("haze").is_some() && look_raw.get("grade").is_some());

        let again = Project::from_kit(&sp, &lp).unwrap();
        assert!(approx(again.shot.lens, original.shot.lens, 1e-6));
        assert_eq!(
            again.shot.camera_keys[0].loc,
            original.shot.camera_keys[0].loc
        );
        assert_eq!(again.shot.sun.color, original.shot.sun.color);
        assert!(approx(
            again.look.grade.exposure,
            original.look.grade.exposure,
            1e-6
        ));
        assert_eq!(again.look.haze.sun, original.look.haze.sun);
        assert_eq!(again.meta["kit"], original.meta["kit"]);

        // village: ridge_far / ridge_height / modules / moving_collections
        let v = kit_dir("village");
        let village = Project::from_kit(&v.join("shot.json"), &v.join("look.json")).unwrap();
        let vdir = dir.join("village");
        let (vsp, vlp) = village.save_kit(&vdir).unwrap();
        let vshot: Value = serde_json::from_str(&std::fs::read_to_string(&vsp).unwrap()).unwrap();
        assert_eq!(vshot["ridge_far"], json!(1500));
        assert_eq!(vshot["ridge_height"], json!(330));
        assert_eq!(vshot["modules"][0], json!("terrain"));
        assert_eq!(vshot["moving_collections"], json!([]));
        let vagain = Project::from_kit(&vsp, &vlp).unwrap();
        assert_eq!(vagain.shot.clip, [0.5, 12000.0]);
        assert_eq!(vagain.meta["kit"], village.meta["kit"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_kit_preserva_cena_nome_e_outros_metadados() {
        let mut p = Project::default();
        p.name = "minha cena".into();
        p.scene.objects = vec![SceneEntry {
            name: "cidade".into(),
            generator: Some("cidade".into()),
            model: None,
            seed: 11,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params: json!({"colunas": 2, "filas": 2}),
        }];
        p.meta = json!({"outro": 7});
        let scene_before = serde_json::to_value(&p.scene).unwrap();
        let v = kit_dir("village");
        p.apply_kit(&v.join("shot.json"), &v.join("look.json"))
            .unwrap();
        assert_eq!(p.name, "minha cena");
        assert_eq!(serde_json::to_value(&p.scene).unwrap(), scene_before);
        assert!(approx(p.shot.lens, 25.0, 1e-4));
        assert!(approx(p.shot.aspect, 1.85, 1e-4));
        assert_eq!(p.shot.clip, [0.5, 12000.0]);
        assert!(approx(p.look.grade.exposure, 1.75, 1e-4));
        assert_eq!(p.meta["outro"], json!(7));
        assert_eq!(p.meta["kit"]["shot"]["ridge_far"], json!(1500));
        assert_eq!(p.meta["kit"]["shot"]["modules"][0], json!("terrain"));
    }

    #[test]
    fn json_invalido_retorna_err_sem_alterar_projeto() {
        let dir = tmp_dir("invalid");
        let good_shot = kit_dir("harbour").join("shot.json");
        let good_look = kit_dir("harbour").join("look.json");
        let bad = dir.join("shot.json");
        std::fs::write(&bad, "{ isso não é json").unwrap();

        let err = Project::from_kit(&bad, &good_look).unwrap_err();
        assert!(
            err.contains("shot.json") && err.contains("inválido"),
            "{err}"
        );
        let bad_look = dir.join("look.json");
        std::fs::write(&bad_look, "[1, 2, 3]").unwrap();
        let err2 = Project::from_kit(&good_shot, &bad_look).unwrap_err();
        assert!(
            err2.contains("look.json") && err2.contains("objeto"),
            "{err2}"
        );
        let err3 = Project::from_kit(&dir.join("nao_existe.json"), &good_look).unwrap_err();
        assert!(err3.contains("não consegui ler"), "{err3}");

        let mut p = Project::default();
        p.name = "intocada".into();
        let shot_before = serde_json::to_value(&p.shot).unwrap();
        let look_before = serde_json::to_value(&p.look).unwrap();
        let err4 = p.apply_kit(&bad, &good_look).unwrap_err();
        assert!(err4.contains("shot.json"), "{err4}");
        assert_eq!(serde_json::to_value(&p.shot).unwrap(), shot_before);
        assert_eq!(serde_json::to_value(&p.look).unwrap(), look_before);
        assert!(p.scene.objects.is_empty());
        assert_eq!(p.meta, json!({}));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tcidade_antigo_sem_meta_carrega_e_salva_meta_quando_nao_vazio() {
        let old = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("exemplos")
            .join("quarteirao.tcidade");
        let p = Project::load(&old).unwrap();
        assert_eq!(p.format, FORMAT);
        assert_eq!(p.meta, json!({}));
        assert!(approx(p.shot.lens, 32.0, 1e-4));
        assert_eq!(p.scene.objects.len(), 1);

        let dir = tmp_dir("tcidade_meta");
        let plain = dir.join("plain.tcidade");
        Project::default().save(&plain).unwrap();
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(&plain).unwrap()).unwrap();
        assert_eq!(raw["format"], FORMAT);
        assert!(raw.get("meta").is_none(), "meta vazio não precisa aparecer");
        assert_eq!(Project::load(&plain).unwrap().meta, json!({}));

        let mut with_meta = Project::default();
        with_meta.meta = json!({"kit": {"shot": {"solve": ""}}, "outro": [1, 2]});
        let path = dir.join("meta.tcidade");
        with_meta.save(&path).unwrap();
        let raw2: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw2["meta"], with_meta.meta);
        let back = Project::load(&path).unwrap();
        assert_eq!(back.meta, with_meta.meta);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn projeto_antigo_tcena_migra_pelo_campo_format_e_nao_confunde_com_cena_do_motor() {
        let dir = tmp_dir("tcidade_legado");
        std::fs::create_dir_all(&dir).unwrap();
        let mut old = Project::default();
        old.format = FORMAT_LEGACY.into();
        old.name = "cidade antiga".into();
        old.scene.objects = vec![SceneEntry {
            name: "quarteirao".into(),
            generator: Some("quarteirao".into()),
            model: None,
            seed: 7,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params: Value::Null,
        }];
        let legacy = dir.join("cidade_antiga.tcena");
        std::fs::write(&legacy, serde_json::to_string_pretty(&old).unwrap()).unwrap();
        let loaded = Project::load(&legacy).unwrap();
        assert_eq!(loaded.format, FORMAT);
        assert_eq!(loaded.name, "cidade antiga");
        assert_eq!(loaded.scene.objects.len(), 1);

        // O save do projeto migrado usa o formato novo; o caminho .tcidade é o
        // destino natural (a migração de arquivo preserva o original).
        let new_path = Project::migrate_legacy_path(&legacy).unwrap();
        assert_eq!(new_path, dir.join("cidade_antiga.tcidade"));
        assert!(legacy.is_file(), "o arquivo antigo é preservado");
        assert!(new_path.is_file());
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(&new_path).unwrap()).unwrap();
        assert_eq!(raw["format"], FORMAT);
        assert_eq!(Project::load(&new_path).unwrap().name, "cidade antiga");

        // Uma cena nativa do motor no mesmo .tcena não é aceita como projeto de cidade/cenário.
        let motor_scene = dir.join("motor.tcena");
        std::fs::write(
            &motor_scene,
            r#"{"format":"anima.cena","version":1,"name":"x","nodes":[]}"#,
        )
        .unwrap();
        let err = Project::load(&motor_scene).unwrap_err();
        assert!(
            err.contains("engine 3D") || err.contains("anima.cena"),
            "{err}"
        );
        let native_text = dir.join("motor_texto.tcena");
        std::fs::write(&native_text, "[tcena format=2]\n").unwrap();
        let err = Project::load(&native_text).unwrap_err();
        assert!(err.contains("engine 3D"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exemplo_cidade_viva_carrega_com_os_geradores_novos() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("exemplos")
            .join("cidade_viva.tcidade");
        let p = Project::load(&path).unwrap();
        assert_eq!(p.meta, json!({}));
        let gens: Vec<&str> = p
            .scene
            .objects
            .iter()
            .filter_map(|e| e.generator.as_deref())
            .collect();
        assert!(gens.contains(&"cidade"), "{gens:?}");
        assert!(gens.contains(&"pessoas"), "{gens:?}");
        assert!(gens.contains(&"veiculos"), "{gens:?}");
        assert!(p.shot.camera_keys.len() >= 2);
        assert!(p.look.grade.exposure > 0.0);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("exemplos");
        let sc = crate::scene::build(&p, &root, &|_, _| {});
        assert!(sc.errors.is_empty(), "{:?}", sc.errors);
        let names: Vec<&str> = sc.objects.iter().map(|o| o.name.as_str()).collect();
        assert!(
            names.contains(&"ruas") && names.contains(&"praca_1_1"),
            "cena do exemplo incompleta"
        );
        assert!(names.contains(&"pessoa_0") && names.contains(&"veiculo_0"));
        let (lo, hi) = sc.bounds();
        assert!(
            lo.iter()
                .chain(hi.iter())
                .all(|v| v.is_finite() && v.abs() < 400.0),
            "{lo:?} {hi:?}"
        );
    }
}
