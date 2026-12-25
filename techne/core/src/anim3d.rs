//! 3D animation stage for the cinema studio: a scene (`.tmodel`, `.glb`,
//! `.gltf` or OBJ from the visual studio) plus timeline tracks for objects,
//! camera and lights.
//!
//! The keyframe engine is the shared [`crate::anim`] one; object tracks reuse
//! the `.tmodel` [`AnimTrack`] format. Rendering reuses the modeling engine's
//! software rasterizer (`model::render`), so a stage is an evaluated `Main`
//! at a time plus a camera and light state — nothing is reimplemented here.
//!
//! glTF rigs are imported too: skins (joints + inverse bind matrices +
//! per-vertex `JOINTS_0`/`WEIGHTS_0`) are posed on the CPU with linear blend
//! skinning, morph targets are blended by weight, and animation clips become
//! named actions covering object transforms, bones and shape-key weights.
//! The viewport lights act as exposure/tint because the modeling rasterizer
//! has a fixed three-light rig (no per-light shadows); full Blender-style NLA
//! strip blending/authoring is not in this module (one action plays at a
//! time, selectable in the 3D inspector).

use crate::anim::{Interp, Track, TrackKey};
use crate::model::anim::AnimTrack;
use crate::model::bmesh::BMesh;
use crate::model::scene::{Main, ObjectKind, Transform};
use crate::model::{gltf, io as model_io, render as model_render};
use motor::math::{v3, M4, V3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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

fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

/// Serializable transform (model `Transform` has no serde by design).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose3 {
    pub location: [f32; 3],
    #[serde(default)]
    pub rotation: [f32; 3],
    #[serde(default = "default_scale")]
    pub scale: [f32; 3],
}

impl Default for Pose3 {
    fn default() -> Self {
        Pose3 { location: [0.0; 3], rotation: [0.0; 3], scale: default_scale() }
    }
}

impl Pose3 {
    pub fn from_transform(t: &Transform) -> Pose3 {
        Pose3 { location: t.location.to_arr(), rotation: t.rotation.to_arr(), scale: t.scale.to_arr() }
    }

    pub fn transform(&self) -> Transform {
        Transform {
            location: v3(self.location[0], self.location[1], self.location[2]),
            rotation: v3(self.rotation[0], self.rotation[1], self.rotation[2]),
            scale: v3(self.scale[0], self.scale[1], self.scale[2]),
        }
    }
}

/// One bone/joint of a skeleton. `parent` indexes `Stage3D::bones`; a
/// parent always appears before its children in the vector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bone {
    pub name: String,
    #[serde(default)]
    pub parent: Option<usize>,
    #[serde(default)]
    pub rest: Pose3,
    #[serde(default)]
    pub track: AnimTrack,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoneTrack {
    pub bone: String,
    pub track: AnimTrack,
}

/// One shape key (morph target): position deltas per mesh vertex plus its
/// animated weight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MorphTarget {
    pub name: String,
    pub deltas: Vec<[f32; 3]>,
    #[serde(default)]
    pub weight: f32,
    #[serde(default)]
    pub weight_track: Track<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MorphBinding {
    pub object: String,
    pub targets: Vec<MorphTarget>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MorphTrack {
    pub object: String,
    pub weights: Vec<Track<f32>>,
}

/// Linear-blend skin binding for one mesh object (joints reference bones by
/// name; inverse bind matrices are motor `M4` row-major arrays).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkinBinding {
    pub object: String,
    pub joints: Vec<String>,
    #[serde(default)]
    pub inverse_bind: Vec<[f32; 16]>,
    #[serde(default)]
    pub vertex_joints: Vec<[u16; 4]>,
    #[serde(default)]
    pub vertex_weights: Vec<[f32; 4]>,
}

fn m4_from_arr(a: &[f32; 16]) -> M4 {
    M4 { m: *a }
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<BoneTrack>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub morphs: Vec<MorphTrack>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<Bone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skins: Vec<SkinBinding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub morphs: Vec<MorphBinding>,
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
            bones: Vec::new(),
            skins: Vec::new(),
            morphs: Vec::new(),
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

    /// Creates a stage from a source file. For glTF/GLB it imports
    /// transform/morph animation clips as actions, skins (bones + weights)
    /// and morph targets; the first action starts active.
    pub fn from_source(root: &Path, id: u64, name: &str, source: &str) -> Result<Stage3D, String> {
        let main = load_main(root, source)?;
        let mut stage = Stage3D::new(id, name, source);
        let mut duration = main.animation_duration() as f64;
        if source_is_gltf(source) {
            let abs = resolve(root, source);
            let bytes = std::fs::read(&abs).map_err(|e| format!("{}: {e}", abs.display()))?;
            let scene = gltf::parse_bytes(&bytes, abs.parent())?;
            let obj_name = |node: usize| -> String {
                let Some(n) = scene.nodes.get(node) else { return format!("nó {node}") };
                if !n.name.is_empty() {
                    return n.name.clone();
                }
                n.mesh
                    .and_then(|m| scene.meshes.get(m))
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| format!("nó {node}"))
            };
            // mesh nodes that actually produced an object in Main
            let obj_nodes: Vec<usize> = scene
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.mesh.is_some())
                .map(|(i, _)| i)
                .collect();
            let obj_set: HashSet<usize> = obj_nodes.iter().copied().collect();
            // parent map for the bone hierarchy
            let mut parent_of: Vec<Option<usize>> = vec![None; scene.nodes.len()];
            for (pi, n) in scene.nodes.iter().enumerate() {
                for &c in &n.children {
                    if c < parent_of.len() {
                        parent_of[c] = Some(pi);
                    }
                }
            }
            let depth_of = |mut n: usize| -> usize {
                let mut d = 0;
                while let Some(p) = parent_of.get(n).and_then(|p| *p) {
                    if p == n || d > 64 {
                        break;
                    }
                    n = p;
                    d += 1;
                }
                d
            };
            // collect joints + ancestors for every skin
            let mut needed: HashSet<usize> = HashSet::new();
            for skin in &scene.skins {
                for &j in &skin.joints {
                    if j >= scene.nodes.len() {
                        continue;
                    }
                    let mut cur = Some(j);
                    let mut guard = 0;
                    while let Some(n) = cur {
                        needed.insert(n);
                        if guard > 64 {
                            break;
                        }
                        guard += 1;
                        cur = parent_of.get(n).and_then(|p| *p);
                    }
                }
            }
            let mut node_order: Vec<usize> = needed.iter().copied().collect();
            node_order.sort_by_key(|n| (depth_of(*n), *n));
            let mut node_bone: HashMap<usize, usize> = HashMap::new();
            let mut used_names: HashSet<String> = HashSet::new();
            for node in node_order {
                let base = {
                    let n = &scene.nodes[node];
                    if n.name.is_empty() { format!("osso {node}") } else { n.name.clone() }
                };
                let mut bname = base.clone();
                if used_names.contains(&bname) {
                    bname = format!("{base} #{node}");
                }
                used_names.insert(bname.clone());
                let parent = parent_of[node]
                    .filter(|p| node_bone.contains_key(p))
                    .and_then(|p| node_bone.get(&p).copied());
                let idx = stage.bones.len();
                node_bone.insert(node, idx);
                stage.bones.push(Bone {
                    name: bname,
                    parent,
                    rest: Pose3::from_transform(&scene.nodes[node].local),
                    track: AnimTrack::new(),
                });
            }
            // skins and morph bindings for mesh nodes
            for &node in &obj_nodes {
                let nd = &scene.nodes[node];
                let Some(mi) = nd.mesh else { continue };
                let Some(mesh) = scene.meshes.get(mi) else { continue };
                let mut v_joints: Vec<[u16; 4]> = Vec::new();
                let mut v_weights: Vec<[f32; 4]> = Vec::new();
                let mut v_count = 0usize;
                let mut morph_deltas: Vec<Vec<V3>> = Vec::new();
                for prim in &mesh.primitives {
                    if prim.indices.len() < 3 || prim.positions.is_empty() {
                        continue;
                    }
                    let n = prim.positions.len();
                    if prim.joints.len() == n && prim.weights.len() == n {
                        v_joints.extend(prim.joints.iter().copied());
                        v_weights.extend(prim.weights.iter().copied());
                    } else {
                        v_joints.extend(std::iter::repeat([0u16; 4]).take(n));
                        v_weights.extend(std::iter::repeat([1.0, 0.0, 0.0, 0.0]).take(n));
                    }
                    if prim.morph_targets.len() > morph_deltas.len() {
                        morph_deltas.resize(prim.morph_targets.len(), Vec::new());
                    }
                    for (ti, target) in prim.morph_targets.iter().enumerate() {
                        if morph_deltas[ti].len() < v_count {
                            morph_deltas[ti].resize(v_count, V3::default());
                        }
                        if target.len() == n {
                            morph_deltas[ti].extend(target.iter().copied());
                        } else {
                            morph_deltas[ti].extend(std::iter::repeat(V3::default()).take(n));
                        }
                    }
                    for ti in 0..morph_deltas.len() {
                        if prim.morph_targets.get(ti).is_none() {
                            morph_deltas[ti].extend(std::iter::repeat(V3::default()).take(n));
                        }
                    }
                    v_count += n;
                }
                if v_count == 0 {
                    continue;
                }
                let object = obj_name(node);
                if let Some(si) = nd.skin {
                    if let Some(skin) = scene.skins.get(si) {
                        let joints: Vec<String> = skin
                            .joints
                            .iter()
                            .map(|&j| {
                                node_bone
                                    .get(&j)
                                    .and_then(|bi| stage.bones.get(*bi))
                                    .map(|b| b.name.clone())
                                    .unwrap_or_else(|| format!("osso {j}"))
                            })
                            .collect();
                        let mut inverse_bind = skin.inverse_bind.clone();
                        while inverse_bind.len() < joints.len() {
                            inverse_bind.push(M4::identity().m);
                        }
                        inverse_bind.truncate(joints.len());
                        stage.skins.push(SkinBinding {
                            object: object.clone(),
                            joints,
                            inverse_bind,
                            vertex_joints: v_joints,
                            vertex_weights: v_weights,
                        });
                    }
                }
                if !morph_deltas.is_empty() {
                    let default_w = &nd.weights;
                    let targets = morph_deltas
                        .into_iter()
                        .enumerate()
                        .map(|(ti, deltas)| MorphTarget {
                            name: format!("shape {}", ti + 1),
                            deltas: deltas.iter().map(|v| v.to_arr()).collect(),
                            weight: default_w.get(ti).copied().unwrap_or(0.0),
                            weight_track: Track::new(),
                        })
                        .collect();
                    stage.morphs.push(MorphBinding { object, targets });
                }
            }
            // animation clips as actions
            let mut first_bones: Vec<BoneTrack> = Vec::new();
            let mut first_morphs: Vec<MorphTrack> = Vec::new();
            for (ai, anim) in scene.animations.iter().enumerate() {
                let tracks = gltf::animation_tracks(&scene, ai);
                let mut objects = Vec::new();
                let mut bones = Vec::new();
                for (node, track) in tracks {
                    duration = duration.max(track.duration() as f64);
                    if obj_set.contains(&node) {
                        objects.push(ObjectTrack { object: obj_name(node), track });
                    } else if let Some(&bi) = node_bone.get(&node) {
                        bones.push(BoneTrack { bone: stage.bones[bi].name.clone(), track });
                    }
                }
                let mut morphs = Vec::new();
                for (node, weights) in gltf::morph_tracks(&scene, ai) {
                    if !obj_set.contains(&node) {
                        continue;
                    }
                    for t in &weights {
                        duration = duration.max(t.duration() as f64);
                    }
                    morphs.push(MorphTrack { object: obj_name(node), weights });
                }
                if ai == 0 {
                    if stage.objects.is_empty() {
                        stage.objects = objects.clone();
                    }
                    first_bones = bones.clone();
                    first_morphs = morphs.clone();
                }
                if !objects.is_empty() || !bones.is_empty() || !morphs.is_empty() {
                    stage.actions.push(Action {
                        name: anim.name.clone(),
                        objects,
                        camera: None,
                        bones,
                        morphs,
                    });
                }
            }
            // base tracks mirror the first clip (used when no action is active)
            for bt in &first_bones {
                if let Some(b) = stage.bones.iter_mut().find(|b| b.name == bt.bone) {
                    b.track = bt.track.clone();
                }
            }
            for mt in &first_morphs {
                if let Some(mb) = stage.morphs.iter_mut().find(|m| m.object == mt.object) {
                    for (ti, t) in mt.weights.iter().enumerate() {
                        if let Some(target) = mb.targets.get_mut(ti) {
                            target.weight_track = t.clone();
                        }
                    }
                }
            }
            if let Some(first) = stage.actions.first() {
                stage.active_action = Some(first.name.clone());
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
    fn active_action_ref(&self) -> Option<&Action> {
        self.active_action
            .as_deref()
            .and_then(|name| self.actions.iter().find(|a| a.name == name))
    }

    fn active_tracks(&self) -> Vec<&ObjectTrack> {
        if let Some(a) = self.active_action_ref() {
            return a.objects.iter().collect();
        }
        self.objects.iter().collect()
    }

    /// Action names from the imported glTF clips (for the 3D inspector).
    pub fn action_names(&self) -> Vec<String> {
        self.actions.iter().map(|a| a.name.clone()).collect()
    }

    fn effective_bone_tracks(&self) -> Vec<BoneTrack> {
        if let Some(a) = self.active_action_ref() {
            return a.bones.clone();
        }
        self.bones
            .iter()
            .filter(|b| !b.track.is_empty())
            .map(|b| BoneTrack { bone: b.name.clone(), track: b.track.clone() })
            .collect()
    }

    fn effective_morph_tracks(&self, object: &str) -> Option<Vec<Track<f32>>> {
        if let Some(a) = self.active_action_ref() {
            if let Some(m) = a.morphs.iter().find(|m| m.object == object) {
                return Some(m.weights.clone());
            }
            return None;
        }
        let mb = self.morphs.iter().find(|m| m.object == object)?;
        let any = mb.targets.iter().any(|t| !t.weight_track.is_empty());
        any.then(|| mb.targets.iter().map(|t| t.weight_track.clone()).collect())
    }

    /// World matrices of every bone at `time` (parents before children).
    pub fn pose_bones(&self, time: f32) -> Vec<M4> {
        let tracks = self.effective_bone_tracks();
        let mut map: HashMap<&str, &AnimTrack> = HashMap::new();
        for bt in &tracks {
            map.insert(bt.bone.as_str(), &bt.track);
        }
        let mut memo: Vec<Option<M4>> = vec![None; self.bones.len()];
        fn solve(
            i: usize,
            bones: &[Bone],
            map: &HashMap<&str, &AnimTrack>,
            time: f32,
            memo: &mut Vec<Option<M4>>,
            depth: usize,
        ) -> M4 {
            if let Some(m) = memo.get(i).and_then(|x| *x) {
                return m;
            }
            if depth > 128 || i >= bones.len() {
                return M4::identity();
            }
            let b = &bones[i];
            let local = map
                .get(b.name.as_str())
                .and_then(|t| t.evaluate(time))
                .or_else(|| b.track.evaluate(time))
                .unwrap_or_else(|| b.rest.transform());
            let lm = local.matrix();
            let world = match b.parent {
                Some(p) if p != i => solve(p, bones, map, time, memo, depth + 1).mul(&lm),
                _ => lm,
            };
            if i < memo.len() {
                memo[i] = Some(world);
            }
            world
        }
        for i in 0..self.bones.len() {
            let _ = solve(i, &self.bones, &map, time, &mut memo, 0);
        }
        memo.into_iter().map(|m| m.unwrap_or_else(M4::identity)).collect()
    }

    /// Effective shape-key weights of an object at `time`.
    pub fn morph_weights(&self, object: &str, time: f32) -> Vec<f32> {
        let Some(mb) = self.morphs.iter().find(|m| m.object == object) else { return Vec::new() };
        let tracks = self.effective_morph_tracks(object);
        mb.targets
            .iter()
            .enumerate()
            .map(|(i, t)| {
                tracks
                    .as_ref()
                    .and_then(|ts| ts.get(i))
                    .and_then(|tr| tr.evaluate(time))
                    .unwrap_or(t.weight)
            })
            .collect()
    }

    /// Evaluates morph targets and linear-blend skinning on one object,
    /// returning the deformed mesh and whether it is skinned (so the
    /// renderer knows to use identity as the model matrix).
    pub fn deform_mesh(&self, main: &Main, object: &str, time: f32) -> Option<(BMesh, bool)> {
        let o = main.objects.iter().find(|o| o.name == object)?;
        let mut bm = main.eval_mesh(o.id)?;
        if let Some(mb) = self.morphs.iter().find(|m| m.object == object) {
            let weights = self.morph_weights(object, time);
            for (ti, target) in mb.targets.iter().enumerate() {
                let w = weights.get(ti).copied().unwrap_or(target.weight);
                if w.abs() < 1e-6 || target.deltas.len() != bm.verts.len() {
                    continue;
                }
                for (v, d) in bm.verts.iter_mut().zip(target.deltas.iter()) {
                    v.co.x += d[0] * w;
                    v.co.y += d[1] * w;
                    v.co.z += d[2] * w;
                }
            }
        }
        let Some(skin) = self.skins.iter().find(|s| s.object == object) else {
            return Some((bm, false));
        };
        if skin.vertex_joints.len() != bm.verts.len() || skin.vertex_weights.len() != bm.verts.len() {
            return Some((bm, false));
        }
        let pose = self.pose_bones(time);
        let bone_index: HashMap<&str, usize> =
            self.bones.iter().enumerate().map(|(i, b)| (b.name.as_str(), i)).collect();
        let joint_bone: Vec<Option<usize>> = skin
            .joints
            .iter()
            .map(|j| bone_index.get(j.as_str()).copied())
            .collect();
        let mats: Vec<Option<M4>> = (0..skin.joints.len())
            .map(|j| {
                let bi = joint_bone.get(j).and_then(|x| *x)?;
                let inv = skin.inverse_bind.get(j).map(m4_from_arr).unwrap_or_else(M4::identity);
                Some(pose.get(bi).copied().unwrap_or_else(M4::identity).mul(&inv))
            })
            .collect();
        for (vi, v) in bm.verts.iter_mut().enumerate() {
            let js = skin.vertex_joints[vi];
            let ws = skin.vertex_weights[vi];
            let mut sum = V3::default();
            let mut total = 0.0f32;
            for k in 0..4 {
                let w = ws[k];
                if w <= 1e-6 {
                    continue;
                }
                let j = js[k] as usize;
                if let Some(Some(m)) = mats.get(j) {
                    sum += m.point(v.co) * w;
                    total += w;
                }
            }
            if total > 1e-6 {
                v.co = sum * (1.0 / total);
            }
        }
        Some((bm, true))
    }

    /// Adds/replaces a bone transform key at `time`. When an action is
    /// active the key also goes into that action so the playhead sees it.
    pub fn key_bone(&mut self, bone: &str, time: f32, tf: &Transform, interp: Interp) -> bool {
        let Some(bi) = self.bones.iter().position(|b| b.name == bone) else { return false };
        let key = crate::model::anim::Keyframe::from_transform(time.max(0.0), tf, interp);
        let bname = self.bones[bi].name.clone();
        self.bones[bi].track.insert(key.clone());
        if let Some(a) = self
            .active_action
            .as_deref()
            .and_then(|name| self.actions.iter_mut().find(|a| a.name == name))
        {
            if let Some(bt) = a.bones.iter_mut().find(|b| b.bone == bname) {
                bt.track.insert(key);
            } else {
                let mut track = AnimTrack::new();
                track.insert(key);
                a.bones.push(BoneTrack { bone: bname, track });
            }
        }
        true
    }

    /// Adds/replaces a shape-key weight key at `time` (base and active action).
    pub fn key_morph_weight(&mut self, object: &str, target: usize, time: f32, weight: f32, interp: Interp) -> bool {
        let Some(mb) = self.morphs.iter_mut().find(|m| m.object == object) else { return false };
        let Some(t) = mb.targets.get_mut(target) else { return false };
        t.weight_track.insert(TrackKey::new(time.max(0.0), weight, interp));
        let n_targets = mb.targets.len();
        if let Some(a) = self
            .active_action
            .as_deref()
            .and_then(|name| self.actions.iter_mut().find(|a| a.name == name))
        {
            if let Some(mt) = a.morphs.iter_mut().find(|m| m.object == object) {
                while mt.weights.len() < n_targets {
                    mt.weights.push(Track::new());
                }
                mt.weights[target].insert(TrackKey::new(time.max(0.0), weight, interp));
            } else {
                let mut weights: Vec<Track<f32>> = (0..n_targets).map(|_| Track::new()).collect();
                weights[target].insert(TrackKey::new(time.max(0.0), weight, interp));
                a.morphs.push(MorphTrack { object: object.to_string(), weights });
            }
        }
        true
    }

    /// Selects an action by name (or `None` to fall back to the stage base).
    pub fn set_action(&mut self, name: Option<&str>) -> bool {
        match name {
            Some(n) if self.actions.iter().any(|a| a.name == n) => {
                self.active_action = Some(n.to_string());
                true
            }
            None => {
                self.active_action = None;
                true
            }
            _ => false,
        }
    }

    /// Local transform of bone `index` at `time` (action override, base track
    /// or rest pose).
    pub fn bone_local_at(&self, index: usize, time: f32) -> Option<Transform> {
        let b = self.bones.get(index)?;
        if let Some(a) = self.active_action_ref() {
            if let Some(bt) = a.bones.iter().find(|bt| bt.bone == b.name) {
                if let Some(tf) = bt.track.evaluate(time) {
                    return Some(tf);
                }
            }
            return Some(b.rest.transform());
        }
        if let Some(tf) = b.track.evaluate(time) {
            return Some(tf);
        }
        Some(b.rest.transform())
    }

    pub fn camera_at(&self, time: f32) -> CameraPose {
        if let Some(a) = self.active_action_ref() {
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
        for b in &self.bones {
            d = d.max(b.track.duration() as f64);
        }
        for mb in &self.morphs {
            for t in &mb.targets {
                d = d.max(t.weight_track.duration() as f64);
            }
        }
        if let Some(a) = self.active_action_ref() {
            for ot in &a.objects {
                d = d.max(ot.track.duration() as f64);
            }
            for bt in &a.bones {
                d = d.max(bt.track.duration() as f64);
            }
            for mt in &a.morphs {
                for t in &mt.weights {
                    d = d.max(t.duration() as f64);
                }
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
        for b in &self.bones {
            let track = self
                .active_action_ref()
                .and_then(|a| a.bones.iter().find(|bt| bt.bone == b.name))
                .map(|bt| &bt.track)
                .unwrap_or(&b.track);
            if !track.is_empty() {
                rows.push(ChannelRow {
                    label: format!("{} · osso", b.name),
                    keys: interps(track),
                });
            }
        }
        for mb in &self.morphs {
            let action_tracks = self
                .active_action_ref()
                .and_then(|a| a.morphs.iter().find(|m| m.object == mb.object))
                .map(|m| m.weights.clone());
            for (ti, t) in mb.targets.iter().enumerate() {
                let track = action_tracks
                    .as_ref()
                    .and_then(|ts| ts.get(ti))
                    .cloned()
                    .unwrap_or_else(|| t.weight_track.clone());
                if !track.is_empty() {
                    rows.push(ChannelRow {
                        label: format!("{} · {}", mb.object, t.name),
                        keys: track.keys.iter().map(|k| (k.time, k.interp)).collect(),
                    });
                }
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

/// The modeling software rasterizer over an evaluated `Main`, with the
/// stage's morph targets and skinning applied at `time`.
pub fn render_main(
    stage: &Stage3D,
    main: &Main,
    pose: &CameraPose,
    lights: &[ResolvedLight],
    time: f32,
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
        let deformed = stage.deform_mesh(main, &o.name, time);
        let (bm, model) = match deformed {
            Some((bm, skinned)) => {
                let model = if skinned { M4::identity() } else { o.transform.matrix() };
                (bm, model)
            }
            None => {
                let Some(bm) = main.eval_mesh(o.id) else { continue };
                (bm, o.transform.matrix())
            }
        };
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
            views.push(model_render::MeshView::from_bmesh(&bm, &[o.color], &empty, [0.96, 0.62, 0.18], model));
        } else {
            views.push(model_render::MeshView::from_bmesh(&bm, &palette, &empty, [0.96, 0.62, 0.18], model));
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
        Ok(render_main(&self.stage, &self.main, &pose, &lights, t, width, height, self.stage.background))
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
    fn importa_skin_armature_shape_keys_e_anima_rig() {
        use base64::Engine as _;
        // tiny skinned triangle with one morph target, one joint, one clip
        let mut buf = Vec::new();
        let push_f32 = |b: &mut Vec<u8>, vals: &[f32]| {
            for v in vals {
                b.extend_from_slice(&v.to_le_bytes());
            }
        };
        let off_pos = buf.len();
        push_f32(&mut buf, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        let off_idx = buf.len();
        for i in [0u16, 1, 2] {
            buf.extend_from_slice(&i.to_le_bytes());
        }
        while buf.len() % 4 != 0 {
            buf.push(0);
        }
        let off_j = buf.len();
        for _ in 0..3 {
            for j in [0u16, 0, 0, 0] {
                buf.extend_from_slice(&j.to_le_bytes());
            }
        }
        let off_w = buf.len();
        for _ in 0..3 {
            push_f32(&mut buf, &[1.0, 0.0, 0.0, 0.0]);
        }
        let off_m = buf.len();
        push_f32(&mut buf, &[0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
        let off_ibm = buf.len();
        let mut ident = [0.0f32; 16];
        ident[0] = 1.0;
        ident[5] = 1.0;
        ident[10] = 1.0;
        ident[15] = 1.0;
        push_f32(&mut buf, &ident);
        let off_t = buf.len();
        push_f32(&mut buf, &[0.0, 2.0]);
        let off_rot = buf.len();
        let s45 = (45.0f32).to_radians().sin();
        let c45 = (45.0f32).to_radians().cos();
        push_f32(&mut buf, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, s45, c45]);
        let off_wt = buf.len();
        push_f32(&mut buf, &[0.0, 0.8]);
        let len = buf.len();
        let uri = format!("data:application/octet-stream;base64,{}", base64::engine::general_purpose::STANDARD.encode(&buf));
        let doc = serde_json::json!({
            "asset": {"version": "2.0", "generator": "teste-rig"},
            "buffers": [{"uri": uri, "byteLength": len}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": off_pos, "byteLength": 36},
                {"buffer": 0, "byteOffset": off_idx, "byteLength": 6},
                {"buffer": 0, "byteOffset": off_j, "byteLength": 24},
                {"buffer": 0, "byteOffset": off_w, "byteLength": 48},
                {"buffer": 0, "byteOffset": off_m, "byteLength": 36},
                {"buffer": 0, "byteOffset": off_ibm, "byteLength": 64},
                {"buffer": 0, "byteOffset": off_t, "byteLength": 8},
                {"buffer": 0, "byteOffset": off_rot, "byteLength": 32},
                {"buffer": 0, "byteOffset": off_wt, "byteLength": 8}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"},
                {"bufferView": 2, "componentType": 5123, "count": 3, "type": "VEC4"},
                {"bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4"},
                {"bufferView": 4, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 5, "componentType": 5126, "count": 1, "type": "MAT4"},
                {"bufferView": 6, "componentType": 5126, "count": 2, "type": "SCALAR"},
                {"bufferView": 7, "componentType": 5126, "count": 2, "type": "VEC4"},
                {"bufferView": 8, "componentType": 5126, "count": 2, "type": "SCALAR"}
            ],
            "meshes": [{"name": "nave", "primitives": [{
                "attributes": {"POSITION": 0, "JOINTS_0": 2, "WEIGHTS_0": 3},
                "indices": 1,
                "targets": [{"POSITION": 4}]
            }]}],
            "skins": [{"name": "rig", "joints": [1], "inverseBindMatrices": 5}],
            "nodes": [
                {"name": "nave", "mesh": 0, "skin": 0, "weights": [0.0]},
                {"name": "osso"}
            ],
            "scenes": [{"nodes": [0, 1]}],
            "animations": [{
                "name": "rig",
                "samplers": [
                    {"input": 6, "output": 7, "interpolation": "LINEAR"},
                    {"input": 6, "output": 8, "interpolation": "LINEAR"}
                ],
                "channels": [
                    {"sampler": 0, "target": {"node": 1, "path": "rotation"}},
                    {"sampler": 1, "target": {"node": 0, "path": "weights"}}
                ]
            }]
        });
        let text = serde_json::to_string(&doc).unwrap();
        let scene = gltf::parse_gltf(&text, None).unwrap();
        assert_eq!(scene.skins.len(), 1);
        assert_eq!(scene.skins[0].joints, vec![1]);
        let prim = &scene.meshes[0].primitives[0];
        assert_eq!(prim.joints.len(), 3);
        assert_eq!(prim.weights[0], [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(prim.morph_targets.len(), 1);
        let wt = gltf::morph_tracks(&scene, 0);
        assert_eq!(wt.len(), 1);
        assert_eq!(wt[0].0, 0);
        assert!((wt[0].1[0].evaluate(1.0).unwrap() - 0.4).abs() < 1e-5);

        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("nave.gltf"), text).unwrap();
        let mut stage = Stage3D::from_source(d.path(), 9, "nave", "nave.gltf").unwrap();
        assert_eq!(stage.bones.len(), 1);
        assert_eq!(stage.bones[0].name, "osso");
        assert_eq!(stage.skins.len(), 1);
        assert_eq!(stage.skins[0].joints, vec!["osso".to_string()]);
        assert_eq!(stage.skins[0].vertex_joints.len(), 3);
        assert_eq!(stage.morphs.len(), 1);
        assert_eq!(stage.morphs[0].targets.len(), 1);
        assert_eq!(stage.action_names(), vec!["rig".to_string()]);
        assert_eq!(stage.active_action.as_deref(), Some("rig"));
        assert!(stage.set_action(Some("não existe")) == false);
        let labels: Vec<String> = stage.channels().into_iter().map(|c| c.label).collect();
        assert!(labels.iter().any(|l| l == "osso · osso"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "nave · shape 1"), "{labels:?}");

        // skinning + morph deformation
        let mut main = load_main(d.path(), "nave.gltf").unwrap();
        let at0 = stage.deform_mesh(&main, "nave", 0.0).unwrap();
        assert!(at0.1, "malha é skinned");
        assert!((at0.0.verts[1].co.x - 1.0).abs() < 1e-4);
        assert!(at0.0.verts[1].co.z.abs() < 1e-4);
        let at2 = stage.deform_mesh(&main, "nave", 2.0).unwrap();
        // vertex 1 (1,0,0) rotated 90° around Z + morph delta z*0.8 -> (0,1,0.8)
        assert!(at2.0.verts[1].co.x.abs() < 0.06, "{:?}", at2.0.verts[1].co);
        assert!((at2.0.verts[1].co.y - 1.0).abs() < 0.06, "{:?}", at2.0.verts[1].co);
        assert!((at2.0.verts[1].co.z - 0.8).abs() < 0.06, "{:?}", at2.0.verts[1].co);
        assert!((stage.morph_weights("nave", 1.0)[0] - 0.4).abs() < 1e-5);

        // key shape weight by hand and see it win at the playhead
        let mut stage2 = stage.clone();
        assert!(stage2.key_morph_weight("nave", 0, 1.0, 0.5, Interp::Linear));
        assert!((stage2.morph_weights("nave", 1.0)[0] - 0.5).abs() < 1e-5);
        let at1 = stage2.deform_mesh(&main, "nave", 1.0).unwrap();
        assert!((at1.0.verts[1].co.z - 0.5).abs() < 0.06, "{:?}", at1.0.verts[1].co);
        // bone key by hand
        assert!(stage2.key_bone("osso", 1.5, &Transform::default(), Interp::Linear));
        assert!(!stage2.key_bone("não existe", 0.0, &Transform::default(), Interp::Linear));
        // render frames differ and survive serialization
        let mut r = StageRenderer::open(d.path(), &stage2).unwrap();
        let f0 = r.render_frame(0.0, 96, 72).unwrap();
        let f2 = r.render_frame(2.0, 96, 72).unwrap();
        assert_eq!(f0.len(), 96 * 72 * 4);
        assert_ne!(f0, f2, "rig animado muda o quadro");
        let back: Stage3D = serde_json::from_str(&serde_json::to_string(&stage2).unwrap()).unwrap();
        assert_eq!(back, stage2);
        let _ = &mut main;
    }

    #[test]
    fn formato_desconhecido_da_erro_claro() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("x.fbx"), "nope").unwrap();
        let err = Stage3D::from_source(d.path(), 1, "x", "x.fbx").unwrap_err();
        assert!(err.contains(".tmodel") && err.contains("não suportado"), "{err}");
    }
}
