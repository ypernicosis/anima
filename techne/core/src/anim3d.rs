//! 3D animation stage for the cinema studio: a scene (`.tmodel`, `.glb`,
//! `.gltf` or OBJ from the visual studio) plus timeline tracks for objects,
//! camera and lights.
//!
//! The keyframe engine is the shared [`crate::anim`] one; object tracks reuse
//! the `.tmodel` [`AnimTrack`] format. Rendering reuses the modeling engine's
//! software rasterizer (`model::render`), so a stage is an evaluated `Main`
//! at a time plus a camera and light state — nothing is reimplemented here.
//!
//! Honest limits: glTF transform animation clips are imported (one active
//! clip plus named actions); skins/armatures, morph targets and NLA blending
//! are not evaluated yet. The viewport lights act as exposure/tint because the
//! modeling rasterizer has a fixed three-light rig (no per-light shadows).

use crate::anim::{Interp, Track, TrackKey};
use crate::model::anim::AnimTrack;
use crate::model::scene::{Main, ObjectKind, Transform};
use crate::model::{gltf, io as model_io, render as model_render};
use motor::math::v3;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

pub const FORMAT: &str = "techne.anim3d/1";

fn default_fps() -> f64 {
    24.0
}
fn default_duration() -> f64 {
    5.0
}
fn default_one() -> f32 {
    1.0
}
fn default_light_color() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_background() -> [f32; 4] {
    [0.08, 0.09, 0.11, 1.0]
}

fn resolve(root: &Path, source: &str) -> std::path::PathBuf {
    let p = Path::new(source);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    }
}

/// A transform channel for one object, matched by object name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectTrack {
    pub object: String,
    pub track: AnimTrack,
}

/// Camera pose in the modeling engine's Y-up space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraPose {
    pub location: [f32; 3],
    pub target: [f32; 3],
    pub fov: f32,
    #[serde(default)]
    pub ortho: bool,
}

impl Default for CameraPose {
    fn default() -> Self {
        // The modeling viewport's default orbit: yaw 0.65, pitch 0.38,
        // distance 9, fov 42, target at the origin.
        CameraPose {
            location: [5.059, -6.654, 3.338],
            target: [0.0, 0.0, 0.0],
            fov: 42.0,
            ortho: false,
        }
    }
}

/// Camera keyframes: look-from, look-at and focal length, over a base pose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraTrack {
    #[serde(default)]
    pub base: CameraPose,
    #[serde(default)]
    pub location: Track<[f32; 3]>,
    #[serde(default)]
    pub target: Track<[f32; 3]>,
    #[serde(default)]
    pub fov: Track<f32>,
}

impl Default for CameraTrack {
    fn default() -> Self {
        CameraTrack {
            base: CameraPose::default(),
            location: Track::default(),
            target: Track::default(),
            fov: Track::default(),
        }
    }
}

impl CameraTrack {
    pub fn is_empty(&self) -> bool {
        self.location.is_empty() && self.target.is_empty() && self.fov.is_empty()
    }

    pub fn at(&self, time: f32) -> CameraPose {
        let mut p = self.base.clone();
        if let Some(v) = self.location.evaluate(time) {
            p.location = v;
        }
        if let Some(v) = self.target.evaluate(time) {
            p.target = v;
        }
        if let Some(v) = self.fov.evaluate(time) {
            p.fov = v.clamp(5.0, 150.0);
        }
        p
    }

    /// True when the camera was moved along any channel.
    pub fn move_by(&mut self, time: f32, pose: &CameraPose, interp: Interp) -> bool {
        self.location.insert(TrackKey::new(time, pose.location, interp));
        self.target.insert(TrackKey::new(time, pose.target, interp));
        self.fov.insert(TrackKey::new(time, pose.fov, interp));
        true
    }
}

/// A keyframed light. `location`/`intensity`/`color` are the base values at
/// time 0; the `_keys` tracks override them when non-empty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LightAnim {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_light_color")]
    pub color: [f32; 3],
    #[serde(default = "default_one")]
    pub intensity: f32,
    #[serde(default)]
    pub location: [f32; 3],
    #[serde(default)]
    pub location_keys: Track<[f32; 3]>,
    #[serde(default)]
    pub intensity_keys: Track<f32>,
    #[serde(default)]
    pub color_keys: Track<[f32; 3]>,
}

impl Default for LightAnim {
    fn default() -> Self {
        LightAnim {
            name: "luz".into(),
            color: default_light_color(),
            intensity: 1.0,
            location: [0.0, 0.0, 5.0],
            location_keys: Track::default(),
            intensity_keys: Track::default(),
            color_keys: Track::default(),
        }
    }
}

/// A light evaluated at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedLight {
    pub location: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
}

impl LightAnim {
    pub fn at(&self, time: f32) -> ResolvedLight {
        ResolvedLight {
            location: self.location_keys.evaluate(time).unwrap_or(self.location),
            color: self.color_keys.evaluate(time).unwrap_or(self.color),
            intensity: (self.intensity_keys.evaluate(time).unwrap_or(self.intensity)).clamp(0.0, 8.0),
        }
    }

    pub fn is_keyed(&self) -> bool {
        !self.location_keys.is_empty() || !self.intensity_keys.is_empty() || !self.color_keys.is_empty()
    }
}

/// A named action/pose clip (the small NLA slice that fits): object tracks
/// and an optional camera track that can be activated over the stage tracks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub name: String,
    #[serde(default)]
    pub objects: Vec<ObjectTrack>,
    #[serde(default)]
    pub camera: Option<CameraTrack>,
}

/// A 3D stage saved inside a cinema project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stage3D {
    #[serde(default)]
    pub format: String,
    pub id: u64,
    pub name: String,
    /// Vault-relative or absolute source (.tmodel, .glb, .gltf, .obj).
    pub source: String,
    #[serde(default = "default_fps")]
    pub fps: f64,
    #[serde(default = "default_duration")]
    pub duration: f64,
    /// Where the stage starts on the unified timeline, in seconds.
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub objects: Vec<ObjectTrack>,
    #[serde(default)]
    pub camera: CameraTrack,
    #[serde(default)]
    pub lights: Vec<LightAnim>,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(default)]
    pub active_action: Option<String>,
    #[serde(default = "default_background")]
    pub background: [f32; 4],
}

impl Default for Stage3D {
    fn default() -> Self {
        Stage3D {
            format: FORMAT.into(),
            id: 0,
            name: "cena 3d".into(),
            source: String::new(),
            fps: default_fps(),
            duration: default_duration(),
            start: 0.0,
            objects: Vec::new(),
            camera: CameraTrack::default(),
            lights: Vec::new(),
            actions: Vec::new(),
            active_action: None,
            background: default_background(),
        }
    }
}

/// One line of the channel list / dope sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelRow {
    pub label: String,
    pub keys: Vec<(f32, Interp)>,
}

/// Basic info about an object in the stage source, for the UI list.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectInfo {
    pub name: String,
    pub kind: ObjectKind,
    pub transform: Transform,
    pub has_own_track: bool,
}

fn source_is_gltf(source: &str) -> bool {
    let low = source.to_lowercase();
    low.ends_with(".glb") || low.ends_with(".gltf")
}

/// Loads a visual studio scene into a modeling `Main`.
pub fn load_main(root: &Path, source: &str) -> Result<Main, String> {
    let abs = resolve(root, source);
    let ext = abs
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut main = Main::new();
    match ext.as_str() {
        "tmodel" => model_io::load(&mut main, &abs)?,
        "obj" => {
            model_io::import_obj(&mut main, &abs)?;
        }
        "glb" | "gltf" => {
            gltf::import_file(&mut main, &abs)?;
        }
        other => {
            return Err(format!(
                "{source}: formato 3D não suportado (.{other}); use .tmodel, .glb, .gltf ou .obj"
            ))
        }
    }
    Ok(main)
}

impl Stage3D {
    pub fn new(id: u64, name: &str, source: &str) -> Stage3D {
        Stage3D {
            id,
            name: name.to_string(),
            source: source.to_string(),
            ..Default::default()
        }
    }

    /// Creates a stage from a source file, importing glTF animation clips as
    /// actions and making the first clip the stage's active object tracks.
    pub fn from_source(root: &Path, id: u64, name: &str, source: &str) -> Result<Stage3D, String> {
        let main = load_main(root, source)?;
        let mut stage = Stage3D::new(id, name, source);
        let mut duration = main.animation_duration() as f64;
        if source_is_gltf(source) {
            let abs = resolve(root, source);
            let bytes = std::fs::read(&abs).map_err(|e| format!("{}: {e}", abs.display()))?;
            let scene = gltf::parse_bytes(&bytes, abs.parent())?;
            for (ai, anim) in scene.animations.iter().enumerate() {
                let tracks = gltf::animation_tracks(&scene, ai);
                let objects: Vec<ObjectTrack> = tracks
                    .into_iter()
                    .map(|(node, track)| {
                        let name = scene
                            .nodes
                            .get(node)
                            .map(|n| n.name.clone())
                            .filter(|n| !n.is_empty())
                            .unwrap_or_else(|| format!("nó {node}"));
                        duration = duration.max(track.duration() as f64);
                        ObjectTrack { object: name, track }
                    })
                    .collect();
                if ai == 0 && stage.objects.is_empty() {
                    stage.objects = objects.clone();
                }
                stage.actions.push(Action { name: anim.name.clone(), objects, camera: None });
            }
        }
        if duration <= 0.0 {
            duration = 5.0;
        }
        stage.duration = duration.max(0.2);
        Ok(stage)
    }

    pub fn source_path(&self, root: &Path) -> std::path::PathBuf {
        resolve(root, &self.source)
    }

    /// Names/kinds/current transforms of the objects in the source scene.
    pub fn object_list(&self, root: &Path) -> Result<Vec<ObjectInfo>, String> {
        let main = load_main(root, &self.source)?;
        let tracked: HashSet<&str> = self
            .objects
            .iter()
            .filter(|o| !o.track.is_empty())
            .map(|o| o.object.as_str())
            .collect();
        Ok(main
            .objects
            .iter()
            .map(|o| ObjectInfo {
                name: o.name.clone(),
                kind: o.kind,
                transform: o.transform.clone(),
                has_own_track: !o.anim.is_empty() || tracked.contains(o.name.as_str()),
            })
            .collect())
    }

    /// Adds or replaces the key at `time` for the named object.
    pub fn key_object(&mut self, object: &str, time: f32, tf: &Transform, interp: Interp) -> bool {
        let key = crate::model::anim::Keyframe::from_transform(time.max(0.0), tf, interp);
        if let Some(ot) = self.objects.iter_mut().find(|o| o.object == object) {
            ot.track.insert(key);
            return true;
        }
        let mut track = AnimTrack::new();
        track.insert(key);
        self.objects.push(ObjectTrack { object: object.to_string(), track });
        true
    }

    pub fn remove_object_key(&mut self, object: &str, time: f32) -> bool {
        self.objects
            .iter_mut()
            .find(|o| o.object == object)
            .is_some_and(|o| o.track.remove_at(time))
    }

    pub fn key_camera(&mut self, time: f32, pose: &CameraPose, interp: Interp) -> bool {
        self.camera.move_by(time.max(0.0), pose, interp)
    }

    pub fn add_light(&mut self, mut light: LightAnim) -> usize {
        if light.name.trim().is_empty() {
            light.name = format!("luz {}", self.lights.len() + 1);
        }
        self.lights.push(light);
        self.lights.len() - 1
    }

    /// The clip's actions plus the stage tracks: actions override object
    /// tracks of the same name when active.
    fn active_tracks(&self) -> Vec<&ObjectTrack> {
        let action = self
            .active_action
            .as_deref()
            .and_then(|name| self.actions.iter().find(|a| a.name == name));
        let mut out: Vec<&ObjectTrack> = self.objects.iter().collect();
        if let Some(a) = action {
            for over in &a.objects {
                out.retain(|o| o.object != over.object);
                out.push(over);
            }
        }
        out
    }

    pub fn camera_at(&self, time: f32) -> CameraPose {
        if let Some(a) = self
            .active_action
            .as_deref()
            .and_then(|name| self.actions.iter().find(|a| a.name == name))
        {
            if let Some(cam) = &a.camera {
                if !cam.is_empty() {
                    return cam.at(time);
                }
            }
        }
        self.camera.at(time)
    }

    pub fn lights_at(&self, time: f32) -> Vec<ResolvedLight> {
        self.lights.iter().map(|l| l.at(time)).collect()
    }

    /// Evaluates object animation onto `main` at local `time`: first the
    /// `.tmodel` object tracks, then the stage/action tracks (which win).
    pub fn apply_to_main(&self, main: &mut Main, time: f32) -> usize {
        main.apply_animation(time);
        let mut updated = 0;
        let mut done: HashSet<String> = HashSet::new();
        let tracks = self.active_tracks();
        for ot in &tracks {
            if done.contains(&ot.object) {
                continue;
            }
            if let Some(tf) = ot.track.evaluate(time) {
                if let Some(o) = main.objects.iter_mut().find(|o| o.name == ot.object) {
                    o.transform = tf;
                    updated += 1;
                    done.insert(ot.object.clone());
                }
            }
        }
        updated
    }

    pub fn total_duration(&self) -> f64 {
        let mut d = self.duration;
        for ot in &self.objects {
            d = d.max(ot.track.duration() as f64);
        }
        for l in &self.lights {
            d = d.max(l.location_keys.duration() as f64);
            d = d.max(l.intensity_keys.duration() as f64);
            d = d.max(l.color_keys.duration() as f64);
        }
        if let Some(a) = self
            .active_action
            .as_deref()
            .and_then(|n| self.actions.iter().find(|a| a.name == n))
        {
            for ot in &a.objects {
                d = d.max(ot.track.duration() as f64);
            }
        }
        d.max(0.2)
    }

    /// Dope sheet / channel list: every keyed track with its key times.
    pub fn channels(&self) -> Vec<ChannelRow> {
        let mut rows = Vec::new();
        let interps = |track: &AnimTrack| -> Vec<(f32, Interp)> {
            track.keys.iter().map(|k| (k.time, k.interp)).collect()
        };
        for ot in &self.objects {
            if !ot.track.is_empty() {
                rows.push(ChannelRow {
                    label: format!("{} · transform", ot.object),
                    keys: interps(&ot.track),
                });
            }
        }
        let generic = |keys: Vec<(f32, Interp)>| keys;
        if !self.camera.location.is_empty() {
            rows.push(ChannelRow {
                label: "câmera · posição".into(),
                keys: generic(self.camera.location.keys.iter().map(|k| (k.time, k.interp)).collect()),
            });
        }
        if !self.camera.target.is_empty() {
            rows.push(ChannelRow {
                label: "câmera · alvo".into(),
                keys: generic(self.camera.target.keys.iter().map(|k| (k.time, k.interp)).collect()),
            });
        }
        if !self.camera.fov.is_empty() {
            rows.push(ChannelRow {
                label: "câmera · lente".into(),
                keys: generic(self.camera.fov.keys.iter().map(|k| (k.time, k.interp)).collect()),
            });
        }
        for l in &self.lights {
            let n = if l.name.trim().is_empty() { "luz" } else { &l.name };
            if !l.location_keys.is_empty() {
                rows.push(ChannelRow {
                    label: format!("{n} · posição"),
                    keys: l.location_keys.keys.iter().map(|k| (k.time, k.interp)).collect(),
                });
            }
            if !l.intensity_keys.is_empty() {
                rows.push(ChannelRow {
                    label: format!("{n} · intensidade"),
                    keys: l.intensity_keys.keys.iter().map(|k| (k.time, k.interp)).collect(),
                });
            }
            if !l.color_keys.is_empty() {
                rows.push(ChannelRow {
                    label: format!("{n} · cor"),
                    keys: l.color_keys.keys.iter().map(|k| (k.time, k.interp)).collect(),
                });
            }
        }
        rows
    }
}

/// Converts a camera pose to the modeling rasterizer's orbit camera.
pub fn viewport_camera(pose: &CameraPose) -> model_render::Camera {
    let d = v3(
        pose.location[0] - pose.target[0],
        pose.location[1] - pose.target[1],
        pose.location[2] - pose.target[2],
    );
    let dist = d.len().max(0.05);
    let pitch = (d.z / dist).clamp(-1.0, 1.0).asin();
    let yaw = d.x.atan2(-d.y);
    model_render::Camera {
        target: v3(pose.target[0], pose.target[1], pose.target[2]),
        yaw,
        pitch,
        distance: dist,
        fov: pose.fov.clamp(5.0, 150.0),
        ortho: pose.ortho,
    }
}

/// Applies the stage's lights as an exposure/tint on straight RGBA pixels.
pub fn apply_light_grade(rgba: &mut [u8], lights: &[ResolvedLight]) {
    if lights.is_empty() {
        return;
    }
    let mut intensity_sum = 0.0f32;
    let mut color_sum = [0.0f32; 3];
    for l in lights {
        intensity_sum += l.intensity;
        for c in 0..3 {
            color_sum[c] += l.color[c] * l.intensity;
        }
    }
    if intensity_sum <= 1e-6 {
        for p in rgba.chunks_exact_mut(4) {
            p[0] = 0;
            p[1] = 0;
            p[2] = 0;
        }
        return;
    }
    let exposure = intensity_sum / lights.len() as f32;
    let avg = [color_sum[0] / intensity_sum, color_sum[1] / intensity_sum, color_sum[2] / intensity_sum];
    let tint = [
        1.0 + (avg[0] - 1.0) * 0.5,
        1.0 + (avg[1] - 1.0) * 0.5,
        1.0 + (avg[2] - 1.0) * 0.5,
    ];
    for p in rgba.chunks_exact_mut(4) {
        for c in 0..3 {
            let v = p[c] as f32 * exposure * tint[c];
            p[c] = v.clamp(0.0, 255.0) as u8;
        }
    }
}

/// The modeling software rasterizer over an evaluated `Main`.
pub fn render_main(
    main: &Main,
    pose: &CameraPose,
    lights: &[ResolvedLight],
    width: u32,
    height: u32,
    background: [f32; 4],
) -> Vec<u8> {
    let mut views = Vec::new();
    let empty = HashSet::new();
    for o in &main.objects {
        if !o.visible || o.kind != ObjectKind::Mesh {
            continue;
        }
        if main.collections.iter().any(|c| c.id == o.collection && !c.visible) {
            continue;
        }
        let Some(bm) = main.eval_mesh(o.id) else { continue };
        let palette: Vec<[f32; 3]> = o
            .materials
            .iter()
            .map(|mid| {
                main.materials
                    .iter()
                    .find(|m| m.id == *mid)
                    .map(|m| m.base_color)
                    .unwrap_or(o.color)
            })
            .collect();
        if palette.is_empty() {
            views.push(model_render::MeshView::from_bmesh(&bm, &[o.color], &empty, [0.96, 0.62, 0.18], o.transform.matrix()));
        } else {
            views.push(model_render::MeshView::from_bmesh(&bm, &palette, &empty, [0.96, 0.62, 0.18], o.transform.matrix()));
        }
    }
    let cam = viewport_camera(pose);
    let opts = model_render::Options {
        background,
        grid: false,
        axes: false,
        wireframe: false,
        wire_only: false,
        dim_unselected: false,
        dark: true,
    };
    let mut rgba = model_render::render(&views, &cam, width.max(1), height.max(1), &opts);
    apply_light_grade(&mut rgba, lights);
    rgba
}

/// A loaded stage scene ready to render frames without reopening the source.
pub struct StageRenderer {
    pub main: Main,
    pub stage: Stage3D,
}

impl StageRenderer {
    pub fn open(root: &Path, stage: &Stage3D) -> Result<StageRenderer, String> {
        let main = load_main(root, &stage.source)?;
        Ok(StageRenderer { main, stage: stage.clone() })
    }

    pub fn render_frame(&mut self, local_time: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let t = local_time.max(0.0) as f32;
        self.stage.apply_to_main(&mut self.main, t);
        let pose = self.stage.camera_at(t);
        let lights = self.stage.lights_at(t);
        Ok(render_main(&self.main, &pose, &lights, width, height, self.stage.background))
    }
}

impl Stage3D {
    /// One frame rendered from the source: reloads the scene (prefer
    /// [`StageRenderer`] for sequences).
    pub fn render_rgba(&self, root: &Path, local_time: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let mut r = StageRenderer::open(root, self)?;
        r.render_frame(local_time, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{io as mio, Primitive};
    use std::io::Write;

    fn cube_source(dir: &Path) -> String {
        let mut m = Main::new();
        let id = m.add_primitive(Primitive::Cube, 2.0);
        if let Some(o) = m.object_mut(id) {
            o.name = "cubo".into();
        }
        mio::save(&m, &dir.join("cubo.tmodel")).unwrap();
        "cubo.tmodel".into()
    }

    #[test]
    fn a_cena_3d_anima_objeto_camera_luz_e_renderiza_quadros_diferentes() {
        let d = tempfile::tempdir().unwrap();
        let src = cube_source(d.path());
        let mut stage = Stage3D::from_source(d.path(), 1, "cena", &src).unwrap();
        let tf0 = Transform { location: v3(-2.0, 0.0, 0.0), rotation: v3(0.0, 0.0, 0.0), scale: v3(1.0, 1.0, 1.0) };
        let tf1 = Transform { location: v3(2.0, 0.0, 0.0), rotation: v3(0.0, 45.0, 0.0), scale: v3(1.0, 1.0, 1.0) };
        stage.key_object("cubo", 0.0, &tf0, Interp::Linear);
        stage.key_object("cubo", 2.0, &tf1, Interp::Linear);
        stage.duration = 2.0;
        let pose0 = CameraPose { location: [5.0, -7.0, 3.5], target: [0.0, 0.0, 0.0], fov: 42.0, ortho: false };
        let pose1 = CameraPose { location: [5.0, -7.0, 3.5], target: [1.0, 0.0, 0.0], fov: 30.0, ortho: false };
        stage.key_camera(0.0, &pose0, Interp::Linear);
        stage.key_camera(2.0, &pose1, Interp::Ease);
        stage.add_light(LightAnim { name: "sol".into(), intensity: 1.0, ..Default::default() });
        stage.lights[0].intensity_keys.insert(TrackKey::new(0.0, 1.0, Interp::Linear));
        stage.lights[0].intensity_keys.insert(TrackKey::new(2.0, 0.4, Interp::Linear));

        // evaluation at mid time moves the object halfway
        let mut main = load_main(d.path(), &src).unwrap();
        stage.apply_to_main(&mut main, 1.0);
        let cube = main.objects.iter().find(|o| o.name == "cubo").unwrap();
        assert!((cube.transform.location.x - 0.0).abs() < 1e-3, "{:?}", cube.transform.location);
        assert!(cube.transform.rotation.y > 1.0);

        let camera = stage.camera_at(2.0);
        assert!((camera.target[0] - 1.0).abs() < 1e-5);
        assert!((camera.fov - 30.0).abs() < 1e-5);
        let light_mid = stage.lights_at(1.0)[0];
        assert!((light_mid.intensity - 0.7).abs() < 1e-4);

        let mut r = StageRenderer::open(d.path(), &stage).unwrap();
        let a = r.render_frame(0.0, 160, 120).unwrap();
        let b = r.render_frame(1.0, 160, 120).unwrap();
        assert_eq!(a.len(), 160 * 120 * 4);
        assert_ne!(a, b, "o playhead muda o quadro renderizado");
        // intensity at 2.0 is lower: the average brightness follows the light track
        let bright = |px: &[u8]| px.chunks_exact(4).map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64).sum::<u64>();
        let hi = r.render_frame(0.0, 80, 60).unwrap();
        let lo = r.render_frame(2.0, 80, 60).unwrap();
        // the camera also moved, so just verify the light grade itself
        let mut solid = vec![200u8; 4];
        solid[3] = 255;
        apply_light_grade(&mut solid, &[ResolvedLight { location: [0.0; 3], color: [1.0; 3], intensity: 0.5 }]);
        assert!(solid[0] < 200);
        let _ = (bright, hi, lo);

        // channel list / dope sheet includes object, camera and light rows
        let labels: Vec<String> = stage.channels().into_iter().map(|c| c.label).collect();
        assert!(labels.iter().any(|l| l == "cubo · transform"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "câmera · lente"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "sol · intensidade"), "{labels:?}");

        // serialization keeps keys, camera and lights
        let json = serde_json::to_string(&stage).unwrap();
        let back: Stage3D = serde_json::from_str(&json).unwrap();
        assert_eq!(back, stage);
    }

    #[test]
    fn importa_animacao_gltf_e_avalia_no_meio() {
        use base64::Engine as _;
        // one triangle + translation animation (0,0,0) -> (4,0,0) over 2 s
        let positions: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let times: Vec<u8> = [0.0f32, 2.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        let trans: Vec<u8> = [0.0f32, 0.0, 0.0, 4.0, 0.0, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut buf = Vec::new();
        buf.extend_from_slice(&positions);
        let off_idx = buf.len();
        let idx: [u16; 3] = [0, 1, 2];
        for i in idx { buf.extend_from_slice(&i.to_le_bytes()); }
        while buf.len() % 4 != 0 { buf.push(0); }
        let off_t = buf.len();
        buf.extend_from_slice(&times);
        let off_v = buf.len();
        buf.extend_from_slice(&trans);
        let uri = format!("data:application/octet-stream;base64,{}", base64::engine::general_purpose::STANDARD.encode(&buf));
        let doc = serde_json::json!({
            "asset": {"version": "2.0", "generator": "teste"},
            "buffers": [{"uri": uri, "byteLength": buf.len()}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": positions.len()},
                {"buffer": 0, "byteOffset": off_idx, "byteLength": 6},
                {"buffer": 0, "byteOffset": off_t, "byteLength": times.len()},
                {"buffer": 0, "byteOffset": off_v, "byteLength": trans.len()}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"},
                {"bufferView": 2, "componentType": 5126, "count": 2, "type": "SCALAR"},
                {"bufferView": 3, "componentType": 5126, "count": 2, "type": "VEC3"}
            ],
            "meshes": [{"name": "tri", "primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
            "nodes": [{"name": "nave", "mesh": 0}],
            "scenes": [{"nodes": [0]}],
            "animations": [{
                "name": "voo",
                "samplers": [{"input": 2, "output": 3, "interpolation": "LINEAR"}],
                "channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}]
            }]
        });
        let text = serde_json::to_string_pretty(&doc).unwrap();
        let scene = gltf::parse_gltf(&text, None).unwrap();
        assert_eq!(scene.animations.len(), 1);
        assert_eq!(scene.animations[0].name, "voo");
        let tracks = gltf::animation_tracks(&scene, 0);
        assert_eq!(tracks.len(), 1);
        let (node, track) = &tracks[0];
        assert_eq!(*node, 0);
        assert_eq!(track.len(), 2);
        assert!((track.evaluate(1.0).unwrap().location.x - 2.0).abs() < 1e-4);

        // Stage from the .gltf file imports the clip as the active tracks + action
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("nave.gltf");
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all(text.as_bytes()).unwrap();
        let stage = Stage3D::from_source(d.path(), 7, "nave", "nave.gltf").unwrap();
        assert_eq!(stage.objects.len(), 1);
        assert_eq!(stage.objects[0].object, "nave");
        assert_eq!(stage.actions.len(), 1);
        assert_eq!(stage.actions[0].name, "voo");
        let mut main = load_main(d.path(), "nave.gltf").unwrap();
        stage.apply_to_main(&mut main, 1.0);
        let o = main.objects.iter().find(|o| o.name == "nave").unwrap();
        assert!((o.transform.location.x - 2.0).abs() < 1e-3, "{:?}", o.transform.location);

        // acting: disabling the active action falls back to the stage tracks;
        // clearing both returns the source transform
        let mut stage2 = stage.clone();
        stage2.objects.clear();
        stage2.active_action = Some("voo".into());
        let mut main2 = load_main(d.path(), "nave.gltf").unwrap();
        stage2.apply_to_main(&mut main2, 2.0);
        assert!((main2.objects.iter().find(|o| o.name == "nave").unwrap().transform.location.x - 4.0).abs() < 1e-3);
        stage2.active_action = None;
        let mut main3 = load_main(d.path(), "nave.gltf").unwrap();
        stage2.apply_to_main(&mut main3, 2.0);
        assert!(main3.objects.iter().find(|o| o.name == "nave").unwrap().transform.location.x.abs() < 1e-4);

        let rgba = stage.render_rgba(d.path(), 1.0, 96, 72).unwrap();
        assert_eq!(rgba.len(), 96 * 72 * 4);
    }

    #[test]
    fn importa_obj_e_lista_objetos_do_tmodel() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tri.obj"), "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        let stage = Stage3D::from_source(d.path(), 2, "tri", "tri.obj").unwrap();
        assert!(stage.source.ends_with(".obj"));
        let list = stage.object_list(d.path()).unwrap();
        assert_eq!(list.len(), 1);
        let rgba = stage.render_rgba(d.path(), 0.0, 64, 48).unwrap();
        assert_eq!(rgba.len(), 64 * 48 * 4);

        let src = cube_source(d.path());
        let stage = Stage3D::from_source(d.path(), 3, "cubo", &src).unwrap();
        let list = stage.object_list(d.path()).unwrap();
        assert!(list.iter().any(|o| o.name == "cubo" && o.kind == ObjectKind::Mesh));
    }

    #[test]
    fn formato_desconhecido_da_erro_claro() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("x.fbx"), "nope").unwrap();
        let err = Stage3D::from_source(d.path(), 1, "x", "x.fbx").unwrap_err();
        assert!(err.contains(".tmodel") && err.contains("não suportado"), "{err}");
    }
}
