//! The data-block database and the dependency graph.
//!
//! In Blender an `ID` is a named, reference-counted data-block (Object, Mesh,
//! Material, Collection…), `Main` owns one list per type, and the dependency
//! graph turns the original data plus the modifier stack into evaluated
//! copies for the viewport. This module keeps that shape: every object, mesh
//! and material has a stable integer id, objects reference a mesh and material
//! slots, and `Main::eval_mesh` is the copy-on-write evaluation the renderer
//! consumes.

use super::anim::{AnimTrack, Interp};
use super::bmesh::{BMesh, Element};
use super::modifiers::Modifier;
use motor::math::{v3, V3, M4};

pub type Id = u32;

// ── histórico local exposto ao histórico unificado ───────────────────────

static NEXT_HISTORY_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn fresh_history_epoch() -> u64 {
    NEXT_HISTORY_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Quantos rótulos recentes o `Main` guarda para o host reconciliar.
const HISTORY_LABELS: usize = 64;

// ── materials ────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Material {
    pub id: Id,
    pub name: String,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    /// Vault-relative image used as the material preview / texture reference.
    pub image: Option<String>,
}

impl Material {
    pub fn new(id: Id, name: impl Into<String>, color: [f32; 3]) -> Material {
        Material { id, name: name.into(), base_color: color, metallic: 0.0, roughness: 0.55, image: None }
    }
}

// ── transforms ───────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Transform {
    pub location: V3,
    pub rotation: V3,
    pub scale: V3,
}

impl Default for Transform {
    fn default() -> Self {
        Transform { location: V3::default(), rotation: V3::default(), scale: v3(1.0, 1.0, 1.0) }
    }
}

impl Transform {
    pub fn matrix(&self) -> M4 {
        let (sx, cx) = self.rotation.x.to_radians().sin_cos();
        let (sy, cy) = self.rotation.y.to_radians().sin_cos();
        let (sz, cz) = self.rotation.z.to_radians().sin_cos();
        // R = Rz * Ry * Rx, the XYZ Euler order Blender uses.
        let r = [
            [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
            [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
            [-sy, cy * sx, cy * cx],
        ];
        let mut m = [0.0f32; 16];
        for row in 0..3 {
            for col in 0..3 {
                m[row * 4 + col] = r[row][col] * [self.scale.x, self.scale.y, self.scale.z][col];
            }
        }
        m[3] = self.location.x;
        m[7] = self.location.y;
        m[11] = self.location.z;
        m[15] = 1.0;
        M4 { m }
    }
}

// ── objects ──────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    Mesh,
    Empty,
    Camera,
    Light,
}

#[derive(Clone, Debug)]
pub struct Object {
    pub id: Id,
    pub name: String,
    pub kind: ObjectKind,
    pub mesh: Option<Id>,
    pub transform: Transform,
    pub modifiers: Vec<Modifier>,
    pub visible: bool,
    pub selected: bool,
    pub collection: Id,
    /// Material slots: ids into `Main::materials`.
    pub materials: Vec<Id>,
    pub color: [f32; 3],
    /// Transform keyframes of this object (`AnimTrack::is_empty` = static).
    pub anim: AnimTrack,
}

impl Object {
    pub fn active_material<'a>(&self, main: &'a Main) -> Option<&'a Material> {
        self.materials.first().and_then(|id| main.materials.iter().find(|m| m.id == *id))
    }

    pub fn face_color(&self, main: &Main, slot: u16) -> [f32; 3] {
        self.materials
            .get(slot as usize)
            .and_then(|id| main.materials.iter().find(|m| m.id == *id))
            .map(|m| m.base_color)
            .unwrap_or(self.color)
    }
}

#[derive(Clone, Debug)]
pub struct MeshData {
    pub id: Id,
    pub name: String,
    pub bm: BMesh,
}

#[derive(Clone, Debug)]
pub struct Collection {
    pub id: Id,
    pub name: String,
    pub parent: Option<Id>,
    /// Visible and expanded are viewport state in Blender; here they are kept
    /// with the collection because the outliner is the only owner.
    pub visible: bool,
    pub expanded: bool,
}

// ── the database ─────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
struct Snapshot {
    objects: Vec<Object>,
    meshes: Vec<MeshData>,
    materials: Vec<Material>,
    collections: Vec<Collection>,
    active_collection: Id,
    next_id: Id,
    label: String,
}

#[derive(Clone, Debug)]
pub struct Main {
    pub objects: Vec<Object>,
    pub meshes: Vec<MeshData>,
    pub materials: Vec<Material>,
    pub collections: Vec<Collection>,
    pub active_collection: Id,
    pub(crate) next_id: Id,
    pub revision: u64,
    pub geometry_revision: u64,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Contadores que o histórico unificado do techne lê para saber o que
    /// mudou na pilha local sem ganchos em cada botão.
    history_epoch: u64,
    history_pushes: u64,
    history_undone: u64,
    history_redone: u64,
    history_labels: Vec<String>,
}

impl Default for Main {
    fn default() -> Self {
        Self::new()
    }
}

impl Main {
    pub fn new() -> Main {
        let mut m = Main {
            objects: Vec::new(),
            meshes: Vec::new(),
            materials: Vec::new(),
            collections: Vec::new(),
            active_collection: 1,
            next_id: 1,
            revision: 1,
            geometry_revision: 1,
            undo: Vec::new(),
            redo: Vec::new(),
            history_epoch: fresh_history_epoch(),
            history_pushes: 0,
            history_undone: 0,
            history_redone: 0,
            history_labels: Vec::new(),
        };
        let root = m.id();
        m.collections.push(Collection { id: root, name: "Cena".into(), parent: None, visible: true, expanded: true });
        m.active_collection = root;
        m
    }

    fn id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn object(&self, id: Id) -> Option<&Object> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn object_mut(&mut self, id: Id) -> Option<&mut Object> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    pub fn mesh(&self, id: Id) -> Option<&MeshData> {
        self.meshes.iter().find(|m| m.id == id)
    }

    pub fn mesh_mut(&mut self, id: Id) -> Option<&mut MeshData> {
        self.meshes.iter_mut().find(|m| m.id == id)
    }

    pub fn object_mesh(&self, id: Id) -> Option<&BMesh> {
        let obj = self.object(id)?;
        let mesh = self.mesh(obj.mesh?)?;
        Some(&mesh.bm)
    }

    pub fn object_mesh_mut(&mut self, id: Id) -> Option<&mut BMesh> {
        let mesh_id = self.object(id)?.mesh?;
        Some(&mut self.mesh_mut(mesh_id)?.bm)
    }

    pub fn active_object(&self) -> Option<&Object> {
        self.objects.iter().find(|o| o.selected)
    }

    pub fn active_object_id(&self) -> Option<Id> {
        self.objects.iter().find(|o| o.selected).map(|o| o.id)
    }

    pub fn selected_objects(&self) -> Vec<Id> {
        self.objects.iter().filter(|o| o.selected).map(|o| o.id).collect()
    }

    pub fn select_only(&mut self, id: Id) {
        for o in &mut self.objects {
            o.selected = o.id == id;
        }
        self.revision += 1;
    }

    pub fn toggle_select(&mut self, id: Id) {
        if let Some(o) = self.object_mut(id) {
            o.selected = !o.selected;
        }
        self.revision += 1;
    }

    pub fn touch_geometry(&mut self) {
        self.revision += 1;
        self.geometry_revision += 1;
    }

    pub fn touch_transform(&mut self) {
        self.revision += 1;
    }

    // ── undo (whole-Main snapshots, like Blender's memfile undo) ─────────

    pub fn push_undo(&mut self, label: impl Into<String>) {
        let label = label.into();
        let snap = Snapshot {
            objects: self.objects.clone(),
            meshes: self.meshes.clone(),
            materials: self.materials.clone(),
            collections: self.collections.clone(),
            active_collection: self.active_collection,
            next_id: self.next_id,
            label: label.clone(),
        };
        self.undo.push(snap);
        if self.undo.len() > 32 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.history_pushes += 1;
        self.history_labels.push(label);
        if self.history_labels.len() > HISTORY_LABELS {
            self.history_labels.remove(0);
        }
    }

    pub fn clear_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.history_epoch = fresh_history_epoch();
        self.history_pushes = 0;
        self.history_undone = 0;
        self.history_redone = 0;
        self.history_labels.clear();
    }

    /// Época da pilha local: muda quando o histórico é zerado.
    pub fn history_epoch(&self) -> u64 {
        self.history_epoch
    }

    /// Quantos passos locais foram empilhados desde o início da época.
    pub fn history_pushes(&self) -> u64 {
        self.history_pushes
    }

    /// Quantos desfazeres locais aconteceram (inclui os roteados pelo host).
    pub fn history_undone(&self) -> u64 {
        self.history_undone
    }

    /// Quantos refazeres locais aconteceram.
    pub fn history_redone(&self) -> u64 {
        self.history_redone
    }

    /// Os últimos rótulos empilhados na pilha local.
    pub fn history_labels(&self) -> &[String] {
        &self.history_labels
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|s| s.label.as_str())
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        let now = Snapshot {
            objects: std::mem::take(&mut self.objects),
            meshes: std::mem::take(&mut self.meshes),
            materials: std::mem::take(&mut self.materials),
            collections: std::mem::take(&mut self.collections),
            active_collection: self.active_collection,
            next_id: self.next_id,
            label: prev.label.clone(),
        };
        self.objects = prev.objects;
        self.meshes = prev.meshes;
        self.materials = prev.materials;
        self.collections = prev.collections;
        self.active_collection = prev.active_collection;
        self.next_id = prev.next_id;
        self.redo.push(now);
        self.revision += 1;
        self.geometry_revision += 1;
        self.history_undone += 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        let now = Snapshot {
            objects: std::mem::take(&mut self.objects),
            meshes: std::mem::take(&mut self.meshes),
            materials: std::mem::take(&mut self.materials),
            collections: std::mem::take(&mut self.collections),
            active_collection: self.active_collection,
            next_id: self.next_id,
            label: next.label.clone(),
        };
        self.objects = next.objects;
        self.meshes = next.meshes;
        self.materials = next.materials;
        self.collections = next.collections;
        self.active_collection = next.active_collection;
        self.next_id = next.next_id;
        self.undo.push(now);
        self.revision += 1;
        self.geometry_revision += 1;
        self.history_redone += 1;
        true
    }

    // ── authoring ────────────────────────────────────────────────────────

    pub fn default_material(&mut self) -> Id {
        if let Some(m) = self.materials.iter().find(|m| m.name == "Papel") {
            return m.id;
        }
        let id = self.id();
        self.materials.push(Material::new(id, "Papel", [0.64, 0.68, 0.74]));
        id
    }

    pub fn add_material(&mut self, name: impl Into<String>, color: [f32; 3]) -> Id {
        let id = self.id();
        self.materials.push(Material::new(id, name, color));
        id
    }

    /// Create a mesh datablock and an object that uses it.
    pub fn add_mesh_object(&mut self, name: impl Into<String>, bm: BMesh) -> Id {
        let base = self.default_material();
        let mut colors: Vec<[f32; 3]> = vec![[0.64, 0.68, 0.74]];
        // honour face material slots beyond the first by creating placeholder
        // materials, so the UI always has a real slot to show
        for f in &bm.faces {
            while colors.len() <= f.material as usize {
                let i = colors.len();
                colors.push([0.55 + 0.07 * (i % 4) as f32, 0.60 + 0.05 * (i % 3) as f32, 0.66]);
            }
        }
        let mut mats = vec![base];
        for (i, c) in colors.iter().enumerate().skip(1) {
            let id = self.id();
            self.materials.push(Material::new(id, format!("material {i}"), *c));
            mats.push(id);
        }
        self.add_mesh_object_with_materials(name, bm, mats)
    }

    pub fn add_mesh_object_with_materials(&mut self, name: impl Into<String>, bm: BMesh, materials: Vec<Id>) -> Id {
        let mesh_id = self.id();
        let name = name.into();
        self.meshes.push(MeshData { id: mesh_id, name: name.clone(), bm });
        let obj_id = self.id();
        let n = self.objects.len();
        let color = [0.52 + 0.10 * (n % 4) as f32, 0.58 + 0.08 * (n % 3) as f32, 0.68];
        let collection = self.active_collection;
        self.objects.push(Object {
            id: obj_id,
            name,
            kind: ObjectKind::Mesh,
            mesh: Some(mesh_id),
            transform: Transform::default(),
            modifiers: Vec::new(),
            visible: true,
            selected: true,
            collection,
            materials,
            color,
            anim: AnimTrack::default(),
        });
        for o in &mut self.objects {
            if o.id != obj_id {
                o.selected = false;
            }
        }
        self.touch_geometry();
        obj_id
    }

    pub fn add_empty(&mut self, name: impl Into<String>, at: V3) -> Id {
        self.push_undo("adicionar vazio");
        let id = self.id();
        let collection = self.active_collection;
        self.objects.push(Object {
            id,
            name: name.into(),
            kind: ObjectKind::Empty,
            mesh: None,
            transform: Transform { location: at, ..Default::default() },
            modifiers: Vec::new(),
            visible: true,
            selected: true,
            collection,
            materials: Vec::new(),
            color: [0.9, 0.7, 0.4],
            anim: AnimTrack::default(),
        });
        for o in &mut self.objects {
            if o.id != id {
                o.selected = false;
            }
        }
        self.touch_geometry();
        id
    }

    pub fn add_primitive(&mut self, kind: Primitive, size: f32) -> Id {
        self.push_undo(format!("adicionar {}", kind.label()));
        let (name, bm) = kind.build(size);
        let id = self.add_mesh_object(name, bm);
        if let Some(o) = self.object_mut(id) {
            o.color = match kind {
                Primitive::Cube => [0.62, 0.68, 0.76],
                Primitive::Plane => [0.55, 0.61, 0.68],
                Primitive::Sphere => [0.72, 0.65, 0.57],
                Primitive::Cylinder => [0.58, 0.70, 0.64],
                Primitive::Cone => [0.74, 0.60, 0.52],
                Primitive::Torus => [0.66, 0.60, 0.74],
                Primitive::Circle => [0.60, 0.66, 0.72],
                Primitive::Grid => [0.56, 0.62, 0.68],
            };
        }
        id
    }

    pub fn delete_object(&mut self, id: Id) -> bool {
        if self.object(id).is_none() {
            return false;
        }
        self.push_undo("excluir objeto");
        self.delete_object_data(id)
    }

    /// Deletes several objects as ONE undo step (the outliner's delete of a
    /// selection). Returns how many were removed.
    pub fn delete_objects(&mut self, ids: &[Id]) -> usize {
        let alive: Vec<Id> = ids.iter().copied().filter(|id| self.object(*id).is_some()).collect();
        if alive.is_empty() {
            return 0;
        }
        self.push_undo("excluir objetos");
        for id in &alive {
            self.delete_object_data(*id);
        }
        alive.len()
    }

    fn delete_object_data(&mut self, id: Id) -> bool {
        let Some(obj) = self.object(id).cloned() else { return false };
        self.objects.retain(|o| o.id != id);
        if let Some(mesh_id) = obj.mesh {
            if !self.objects.iter().any(|o| o.mesh == Some(mesh_id)) {
                self.meshes.retain(|m| m.id != mesh_id);
            }
        }
        for c in &mut self.collections {
            c.objects_remove(id);
        }
        self.touch_geometry();
        true
    }

    pub fn duplicate_object(&mut self, id: Id) -> Option<Id> {
        let src = self.object(id)?.clone();
        self.push_undo("duplicar objeto");
        let new_id = self.id();
        let mesh_id = if let Some(m) = src.mesh {
            let data = self.mesh(m)?.clone();
            let nid = self.id();
            self.meshes.push(MeshData { id: nid, name: format!("{} cópia", data.name), bm: data.bm });
            Some(nid)
        } else {
            None
        };
        let mut o = src.clone();
        o.id = new_id;
        o.name = format!("{} cópia", src.name);
        o.mesh = mesh_id;
        o.transform.location += v3(1.0, 0.0, 0.0);
        o.selected = true;
        for x in &mut self.objects {
            x.selected = false;
        }
        self.objects.push(o);
        self.touch_geometry();
        Some(new_id)
    }

    pub fn add_modifier(&mut self, obj: Id, modifier: Modifier) {
        if self.object(obj).is_none() {
            return;
        }
        self.push_undo("adicionar modificador");
        if let Some(o) = self.object_mut(obj) {
            o.modifiers.push(modifier);
        }
        self.touch_geometry();
    }

    pub fn remove_modifier(&mut self, obj: Id, index: usize) {
        if !self.object(obj).is_some_and(|o| index < o.modifiers.len()) {
            return;
        }
        self.push_undo("remover modificador");
        if let Some(o) = self.object_mut(obj) {
            o.modifiers.remove(index);
        }
        self.touch_geometry();
    }

    pub fn move_modifier(&mut self, obj: Id, index: usize, up: bool) {
        let Some(o) = self.object(obj) else { return };
        let len = o.modifiers.len();
        let to = if up { index.checked_sub(1) } else { (index + 1 < len).then_some(index + 1) };
        let Some(to) = to else { return };
        self.push_undo("mover modificador");
        if let Some(o) = self.object_mut(obj) {
            o.modifiers.swap(index, to);
        }
        self.touch_geometry();
    }

    // ── evaluation (the dependency graph) ───────────────────────────────

    /// The evaluated mesh of an object: the base BMesh plus its modifier
    /// stack. Object mode draws this; edit mode draws the base cage.
    pub fn eval_mesh(&self, id: Id) -> Option<BMesh> {
        let mut visiting = Vec::new();
        self.eval_mesh_inner(id, &mut visiting, 0)
    }

    fn eval_mesh_inner(&self, id: Id, visiting: &mut Vec<Id>, depth: usize) -> Option<BMesh> {
        let obj = self.object(id)?;
        let mesh = self.mesh(obj.mesh?)?;
        if obj.modifiers.is_empty() {
            return Some(mesh.bm.clone());
        }
        let mut out = mesh.bm.clone();
        visiting.push(id);
        for md in &obj.modifiers {
            match md {
                Modifier::Boolean { with, .. } => {
                    // A missing target, non-mesh target, self reference, cycle
                    // or depth overflow leaves the current mesh untouched.
                    if let Some(target) = self.eval_boolean_target(id, *with, visiting, depth) {
                        out = md.apply_with_target(&out, &target);
                    }
                }
                _ => out = md.apply(&out),
            }
        }
        visiting.pop();
        Some(out)
    }

    fn eval_boolean_target(&self, current: Id, with: Id, visiting: &mut Vec<Id>, depth: usize) -> Option<BMesh> {
        const MAX_DEPTH: usize = 16;
        if with == current || visiting.contains(&with) || depth >= MAX_DEPTH {
            return None;
        }
        let target_obj = self.object(with)?;
        if target_obj.kind != ObjectKind::Mesh {
            return None;
        }
        let mesh_id = target_obj.mesh?;
        if self.mesh(mesh_id).is_none() {
            return None;
        }
        let mut target = self.eval_mesh_inner(with, visiting, depth + 1)?;
        // Bring the target from its local space into the current object's
        // local space: inv(M_current) * M_target.
        let current_obj = self.object(current)?;
        let rel = current_obj.transform.matrix().inverse().mul(&target_obj.transform.matrix());
        for v in &mut target.verts {
            v.co = rel.point(v.co);
        }
        Some(target)
    }

    pub fn object_world(&self, id: Id) -> Option<M4> {
        Some(self.object(id)?.transform.matrix())
    }

    pub fn set_object_visible(&mut self, id: Id, visible: bool) {
        if let Some(o) = self.object_mut(id) {
            o.visible = visible;
        }
        self.revision += 1;
    }

    pub fn rename_object(&mut self, id: Id, name: impl Into<String>) {
        if let Some(o) = self.object_mut(id) {
            o.name = name.into();
        }
        self.revision += 1;
    }

    // ── object animation (transform keyframes) ───────────────────────────

    /// Inserts or replaces a key at `time` (seconds) holding the object's
    /// current transform. Returns false when the object does not exist.
    pub fn key_object(&mut self, id: Id, time: f32, interp: Interp) -> bool {
        let Some(o) = self.object_mut(id) else { return false };
        let key = super::anim::Keyframe::from_transform(time, &o.transform, interp);
        o.anim.insert(key);
        self.revision += 1;
        true
    }

    pub fn remove_key(&mut self, id: Id, time: f32) -> bool {
        let Some(o) = self.object_mut(id) else { return false };
        let removed = o.anim.remove_at(time);
        if removed {
            self.revision += 1;
        }
        removed
    }

    pub fn clear_animation(&mut self, id: Id) -> bool {
        let Some(o) = self.object_mut(id) else { return false };
        let had = !o.anim.is_empty();
        o.anim.keys.clear();
        if had {
            self.revision += 1;
        }
        had
    }

    /// Evaluates every animated object's track at `time` and writes the result
    /// into its transform (the dependency-graph side of the playhead). Returns
    /// how many objects were updated. Undo snapshots keep the keys, so an
    /// evaluation is not an undo step and never touches the undo stack.
    pub fn apply_animation(&mut self, time: f32) -> usize {
        let mut n = 0;
        for o in &mut self.objects {
            if o.anim.is_empty() {
                continue;
            }
            if let Some(tf) = o.anim.evaluate(time) {
                o.transform = tf;
                n += 1;
            }
        }
        if n > 0 {
            self.revision += 1;
        }
        n
    }

    /// Largest key time across all objects (0 when nothing is animated).
    pub fn animation_duration(&self) -> f32 {
        self.objects.iter().map(|o| o.anim.duration()).fold(0.0, f32::max)
    }

    /// Total number of keys in the scene.
    pub fn key_count(&self) -> usize {
        self.objects.iter().map(|o| o.anim.len()).sum()
    }

    // ── RNA-style property access ───────────────────────────────────────

    pub fn get_prop(&self, id: Id, path: &str) -> Option<PropValue> {
        let o = self.object(id)?;
        let (base, comp) = match path.split_once('/') {
            Some((b, c)) => (b, Some(c)),
            None => (path, None),
        };
        match (base, comp) {
            ("location", None) => Some(PropValue::Vec3(o.transform.location.to_arr())),
            ("rotation", None) => Some(PropValue::Vec3(o.transform.rotation.to_arr())),
            ("scale", None) => Some(PropValue::Vec3(o.transform.scale.to_arr())),
            ("location", Some(c)) => Some(PropValue::Float(component(o.transform.location, c)?)),
            ("rotation", Some(c)) => Some(PropValue::Float(component(o.transform.rotation, c)?)),
            ("scale", Some(c)) => Some(PropValue::Float(component(o.transform.scale, c)?)),
            ("name", None) => Some(PropValue::Text(o.name.clone())),
            ("visible", None) => Some(PropValue::Bool(o.visible)),
            ("kind", None) => Some(PropValue::Text(match o.kind {
                ObjectKind::Mesh => "mesh".into(),
                ObjectKind::Empty => "empty".into(),
                ObjectKind::Camera => "camera".into(),
                ObjectKind::Light => "light".into(),
            })),
            _ => None,
        }
    }

    pub fn set_prop(&mut self, id: Id, path: &str, value: PropValue) -> bool {
        let Some(o) = self.object_mut(id) else { return false };
        let (base, comp) = match path.split_once('/') {
            Some((b, c)) => (b, Some(c)),
            None => (path, None),
        };
        let ok = match (base, comp, value) {
            ("location", None, PropValue::Vec3(v)) => { o.transform.location = v3(v[0], v[1], v[2]); true }
            ("rotation", None, PropValue::Vec3(v)) => { o.transform.rotation = v3(v[0], v[1], v[2]); true }
            ("scale", None, PropValue::Vec3(v)) => { o.transform.scale = v3(v[0], v[1], v[2]); true }
            ("location", Some(c), PropValue::Float(v)) => set_component(&mut o.transform.location, c, v),
            ("rotation", Some(c), PropValue::Float(v)) => set_component(&mut o.transform.rotation, c, v),
            ("scale", Some(c), PropValue::Float(v)) => set_component(&mut o.transform.scale, c, v),
            ("name", None, PropValue::Text(v)) => { o.name = v; true }
            ("visible", None, PropValue::Bool(v)) => { o.visible = v; true }
            _ => false,
        };
        if ok {
            self.revision += 1;
        }
        ok
    }
}

impl Collection {
    fn objects_remove(&mut self, _id: Id) {
        // object membership is stored on the object (`collection`) and the
        // outliner groups from it; the collection keeps no duplicate list.
    }
}

fn component(v: V3, c: &str) -> Option<f32> {
    match c {
        "x" | "0" => Some(v.x),
        "y" | "1" => Some(v.y),
        "z" | "2" => Some(v.z),
        _ => None,
    }
}

fn set_component(v: &mut V3, c: &str, x: f32) -> bool {
    match c {
        "x" | "0" => v.x = x,
        "y" | "1" => v.y = x,
        "z" | "2" => v.z = x,
        _ => return false,
    }
    true
}

#[derive(Clone, Debug, PartialEq)]
pub enum PropValue {
    Float(f32),
    Vec3([f32; 3]),
    Bool(bool),
    Text(String),
}

// ── primitives ───────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primitive {
    Cube,
    Plane,
    Sphere,
    Cylinder,
    Cone,
    Torus,
    Circle,
    Grid,
}

impl Primitive {
    pub const ALL: [Primitive; 8] = [
        Primitive::Cube,
        Primitive::Plane,
        Primitive::Sphere,
        Primitive::Cylinder,
        Primitive::Cone,
        Primitive::Torus,
        Primitive::Circle,
        Primitive::Grid,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Primitive::Cube => "cubo",
            Primitive::Plane => "plano",
            Primitive::Sphere => "esfera",
            Primitive::Cylinder => "cilindro",
            Primitive::Cone => "cone",
            Primitive::Torus => "toro",
            Primitive::Circle => "círculo",
            Primitive::Grid => "grade",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Primitive::Cube => "cube",
            Primitive::Plane => "square",
            Primitive::Sphere => "circle",
            Primitive::Cylinder => "cylinder",
            Primitive::Cone => "cone",
            Primitive::Torus => "torus",
            Primitive::Circle => "circle-dashed",
            Primitive::Grid => "grid",
        }
    }

    pub fn build(self, size: f32) -> (&'static str, BMesh) {
        let s = size.max(0.05);
        match self {
            Primitive::Cube => ("cubo", BMesh::cube(s)),
            Primitive::Plane => ("plano", BMesh::plane(s)),
            Primitive::Sphere => ("esfera", BMesh::uv_sphere(32, 16, s * 0.5)),
            Primitive::Cylinder => ("cilindro", BMesh::cylinder(32, s * 0.5, s)),
            Primitive::Cone => ("cone", BMesh::cone(32, s * 0.5, s)),
            Primitive::Torus => ("toro", BMesh::torus(32, 16, s * 0.35, s * 0.14)),
            Primitive::Circle => ("círculo", BMesh::circle(32, s * 0.5)),
            Primitive::Grid => ("grade", BMesh::grid(8, 8, s)),
        }
    }
}

// ── scene ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectMode {
    Object,
    Edit,
}

#[derive(Clone)]
pub struct Scene {
    pub main: Main,
    pub mode: ObjectMode,
    pub elem: Element,
    pub edit_object: Option<Id>,
}

impl Default for Scene {
    fn default() -> Self {
        Scene { main: Main::new(), mode: ObjectMode::Object, elem: Element::Face, edit_object: None }
    }
}

impl Scene {
    pub fn enter_edit(&mut self, id: Id) {
        if self.main.object(id).is_some_and(|o| o.kind == ObjectKind::Mesh) {
            self.edit_object = Some(id);
            self.mode = ObjectMode::Edit;
            if let Some(bm) = self.main.object_mesh_mut(id) {
                bm.clear_selection();
            }
        }
    }

    pub fn leave_edit(&mut self) {
        self.mode = ObjectMode::Object;
        self.edit_object = None;
    }

    pub fn edit_mesh(&self) -> Option<&BMesh> {
        self.main.object_mesh(self.edit_object?)
    }

    pub fn edit_mesh_mut(&mut self) -> Option<&mut BMesh> {
        let id = self.edit_object?;
        self.main.object_mesh_mut(id)
    }

    /// The face material's viewport colour for the active object.
    pub fn active_face_color(&self, slot: u16) -> [f32; 3] {
        self.edit_object
            .or_else(|| self.main.active_object_id())
            .and_then(|id| self.main.object(id))
            .map(|o| o.face_color(&self.main, slot))
            .unwrap_or([0.64, 0.68, 0.74])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adicionar_um_cubo_cria_objeto_malha_e_material() {
        let mut m = Main::new();
        let id = m.add_primitive(Primitive::Cube, 2.0);
        assert!(m.object(id).is_some());
        assert_eq!(m.object(id).unwrap().kind, ObjectKind::Mesh);
        assert_eq!(m.object(id).unwrap().modifiers.len(), 0);
        assert!(m.object(id).unwrap().selected);
        assert!(m.default_material() > 0);
    }

    #[test]
    fn o_espelho_no_pilha_nao_muda_o_original() {
        let mut m = Main::new();
        let id = m.add_primitive(Primitive::Cube, 2.0);
        m.add_modifier(id, Modifier::Subsurf { levels: 1 });
        let base = m.object_mesh(id).unwrap().faces.len();
        let eval = m.eval_mesh(id).unwrap();
        assert_eq!(base, 6);
        assert_eq!(eval.faces.len(), 24);
    }

    #[test]
    fn undo_desfaz_o_ultimo_objeto() {
        let mut m = Main::new();
        m.add_primitive(Primitive::Cube, 2.0);
        assert_eq!(m.objects.len(), 1);
        assert!(m.undo());
        assert_eq!(m.objects.len(), 0);
        assert!(m.redo());
        assert_eq!(m.objects.len(), 1);
    }

    #[test]
    fn a_rna_le_e_escreve_a_posicao() {
        let mut m = Main::new();
        let id = m.add_primitive(Primitive::Cube, 2.0);
        assert!(m.set_prop(id, "location", PropValue::Vec3([1.0, 2.0, 3.0])));
        assert!(m.set_prop(id, "location/y", PropValue::Float(9.0)));
        match m.get_prop(id, "location") {
            Some(PropValue::Vec3(v)) => assert_eq!(v, [1.0, 9.0, 3.0]),
            other => panic!("{other:?}"),
        }
        assert!(m.set_prop(id, "scale/x", PropValue::Float(2.0)));
        let world = m.object_world(id).unwrap();
        assert!((world.m[0] - 2.0).abs() < 1e-5);
        assert!((world.m[3] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn animar_um_objeto_avalia_a_trilha_e_escreve_o_transform_na_cena() {
        let mut m = Main::new();
        let id = m.add_primitive(Primitive::Cube, 2.0);
        assert_eq!(m.animation_duration(), 0.0);
        assert_eq!(m.apply_animation(1.0), 0, "sem chaves nada é tocado");

        // key 1 at t=0: origin, unit scale
        assert!(m.key_object(id, 0.0, Interp::Linear));
        // key 2 at t=2: moved and scaled
        {
            let o = m.object_mut(id).unwrap();
            o.transform.location = v3(4.0, 0.0, 2.0);
            o.transform.scale = v3(2.0, 2.0, 2.0);
        }
        assert!(m.key_object(id, 2.0, Interp::Linear));
        assert_eq!(m.key_count(), 2);
        assert!((m.animation_duration() - 2.0).abs() < 1e-5);

        // moving the playhead to t=1 interpolates halfway
        assert_eq!(m.apply_animation(1.0), 1);
        let tf = m.object(id).unwrap().transform.clone();
        assert!((tf.location.x - 2.0).abs() < 1e-4, "{:?}", tf.location);
        assert!((tf.location.z - 1.0).abs() < 1e-4, "{:?}", tf.location);
        assert!((tf.scale.x - 1.5).abs() < 1e-4);
        // t=0 returns to the first key; t=5 clamps to the last one
        m.apply_animation(0.0);
        assert!(m.object(id).unwrap().transform.location.len() < 1e-5);
        m.apply_animation(5.0);
        assert!((m.object(id).unwrap().transform.location.x - 4.0).abs() < 1e-4);

        // undo keeps the keys: the track lives on the object, inside the snapshot
        assert_eq!(m.key_count(), 2);
        m.push_undo("inserir chave");
        m.key_object(id, 1.0, Interp::Constant);
        assert_eq!(m.key_count(), 3);
        assert!(m.undo());
        assert_eq!(m.object(id).unwrap().anim.len(), 2, "o desfazer volta as chaves junto");
        assert!(m.remove_key(id, 2.0));
        assert_eq!(m.object(id).unwrap().anim.len(), 1);
        assert!(m.clear_animation(id));
        assert_eq!(m.key_count(), 0);
    }

    #[test]
    fn transformar_com_euler_gira_em_torno_do_eixo() {
        let mut m = Main::new();
        let id = m.add_primitive(Primitive::Cube, 2.0);
        m.object_mut(id).unwrap().transform.rotation = v3(0.0, 0.0, 90.0);
        let w = m.object_world(id).unwrap();
        let p = w.point(v3(1.0, 0.0, 0.0));
        assert!((p.x - 0.0).abs() < 1e-5, "{p:?}");
        assert!((p.y - 1.0).abs() < 1e-5, "{p:?}");
    }

    #[test]
    fn booleano_subtrai_o_alvo_e_mantem_a_malha_original() {
        use crate::model::BooleanOp;
        let mut m = Main::new();
        let a = m.add_primitive(Primitive::Cube, 2.0);
        let b = m.add_primitive(Primitive::Cube, 1.0);
        m.object_mut(b).unwrap().transform.location = v3(1.0, 0.0, 0.0);
        m.add_modifier(a, Modifier::Boolean { op: BooleanOp::Subtract, with: b });

        let r = m.eval_mesh(a).unwrap();
        assert!((r.signed_volume() - 7.5).abs() < 0.05, "volume: {}", r.signed_volume());
        assert!(r.faces.len() >= 6);
        assert!(r.edges.len() > 0);
        assert_eq!(m.object_mesh(a).unwrap().faces.len(), 6, "a malha base fica intacta");
        assert_eq!(m.object_mesh(b).unwrap().faces.len(), 6);
    }

    #[test]
    fn booleano_respeita_transform_do_alvo_e_do_objeto_atual() {
        use crate::model::BooleanOp;

        // Alvo escalado 2x e deslocado: cubo 1 vira [-0.5, 1.5] x [-1,1]^2,
        // interseção com o cubo 2 = 1.5*2*2 = 6, subtração = 2.
        let mut m = Main::new();
        let a = m.add_primitive(Primitive::Cube, 2.0);
        let b = m.add_primitive(Primitive::Cube, 1.0);
        {
            let o = m.object_mut(b).unwrap();
            o.transform.location = v3(0.5, 0.0, 0.0);
            o.transform.scale = v3(2.0, 2.0, 2.0);
        }
        m.add_modifier(a, Modifier::Boolean { op: BooleanOp::Subtract, with: b });
        let r = m.eval_mesh(a).unwrap();
        assert!((r.signed_volume() - 2.0).abs() < 0.05, "alvo escalado: {}", r.signed_volume());

        // Objeto atual deslocado: A em x=2 cobre [1,3], B em x=2.5 cobre
        // [2,3] x [-0.5,0.5]^2 no mundo -> em local de A, B cobre
        // [0,1] x [-0.5,0.5]^2; interseção 1 -> volume 7.
        let mut m = Main::new();
        let a = m.add_primitive(Primitive::Cube, 2.0);
        let b = m.add_primitive(Primitive::Cube, 1.0);
        m.object_mut(a).unwrap().transform.location = v3(2.0, 0.0, 0.0);
        m.object_mut(b).unwrap().transform.location = v3(2.5, 0.0, 0.0);
        m.add_modifier(a, Modifier::Boolean { op: BooleanOp::Subtract, with: b });
        let r = m.eval_mesh(a).unwrap();
        assert!((r.signed_volume() - 7.0).abs() < 0.05, "objeto atual movido: {}", r.signed_volume());
    }

    #[test]
    fn booleano_segue_a_pilha_depois_do_csg() {
        use crate::model::BooleanOp;
        let mut m = Main::new();
        let a = m.add_primitive(Primitive::Cube, 2.0);
        let b = m.add_primitive(Primitive::Cube, 1.0);
        m.object_mut(b).unwrap().transform.location = v3(1.0, 0.0, 0.0);
        m.add_modifier(a, Modifier::Boolean { op: BooleanOp::Subtract, with: b });
        let before = m.eval_mesh(a).unwrap();
        assert!((before.signed_volume() - 7.5).abs() < 0.05);

        m.add_modifier(a, Modifier::Mirror { axis: 2, merge: 0.001 });
        let after = m.eval_mesh(a).unwrap();
        assert_eq!(after.faces.len(), before.faces.len() * 2, "o modificador seguinte da pilha roda");
        assert!((after.signed_volume() - before.signed_volume() * 2.0).abs() < 0.1, "volume espelhado: {}", after.signed_volume());
    }

    #[test]
    fn booleano_auto_referencia_alvo_ausente_e_ciclo_nao_travam() {
        use crate::model::BooleanOp;
        let mut m = Main::new();
        let a = m.add_primitive(Primitive::Cube, 2.0);

        // Auto-referência: sem alvo válido, mantém a malha.
        m.add_modifier(a, Modifier::Boolean { op: BooleanOp::Subtract, with: a });
        let r = m.eval_mesh(a).unwrap();
        assert_eq!(r.faces.len(), 6);
        assert!((r.signed_volume() - 8.0).abs() < 0.01);

        // Ciclo A <-> B: termina e devolve malhas válidas.
        let mut m = Main::new();
        let a = m.add_primitive(Primitive::Cube, 2.0);
        let b = m.add_primitive(Primitive::Cube, 1.0);
        m.add_modifier(a, Modifier::Boolean { op: BooleanOp::Subtract, with: b });
        m.add_modifier(b, Modifier::Boolean { op: BooleanOp::Union, with: a });
        let ra = m.eval_mesh(a).unwrap();
        assert!((ra.signed_volume() - 7.0).abs() < 0.05, "ciclo em A: {}", ra.signed_volume());
        let rb = m.eval_mesh(b).unwrap();
        assert!((rb.signed_volume() - 8.0).abs() < 0.05, "ciclo em B: {}", rb.signed_volume());

        // Alvo inexistente e alvo que não é malha (Empty).
        let mut m = Main::new();
        let a = m.add_primitive(Primitive::Cube, 2.0);
        let empty = m.add_empty("vazio", v3(0.0, 0.0, 0.0));
        m.add_modifier(a, Modifier::Boolean { op: BooleanOp::Subtract, with: 999_999 });
        m.add_modifier(a, Modifier::Boolean { op: BooleanOp::Union, with: empty });
        let r = m.eval_mesh(a).unwrap();
        assert_eq!(r.faces.len(), 6);
        assert!((r.signed_volume() - 8.0).abs() < 0.01);

        // Cadeia longa além do limite de profundidade termina sem estourar a pilha.
        let mut m = Main::new();
        let ids: Vec<Id> = (0..20).map(|_| m.add_primitive(Primitive::Cube, 2.0)).collect();
        for w in ids.windows(2) {
            m.add_modifier(w[0], Modifier::Boolean { op: BooleanOp::Union, with: w[1] });
        }
        let r = m.eval_mesh(ids[0]).unwrap();
        assert!(r.signed_volume().is_finite());
        assert!((r.signed_volume() - 8.0).abs() < 0.1);
    }

    #[test]
    fn booleano_sobrevive_ao_tmodel() {
        use crate::model::io;
        use crate::model::BooleanOp;
        let mut m = Main::new();
        let a = m.add_primitive(Primitive::Cube, 2.0);
        let b = m.add_primitive(Primitive::Cube, 1.0);
        m.object_mut(b).unwrap().transform.location = v3(1.0, 0.0, 0.0);
        m.add_modifier(a, Modifier::Boolean { op: BooleanOp::Subtract, with: b });
        let before = m.eval_mesh(a).unwrap().signed_volume();

        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("booleano.tmodel");
        io::save(&m, &p).unwrap();
        let mut n = Main::new();
        io::load(&mut n, &p).unwrap();
        let loaded = n.objects.iter().find(|o| !o.modifiers.is_empty()).expect("objeto com modificador");
        match &loaded.modifiers[0] {
            Modifier::Boolean { op, with } => {
                assert_eq!(*op, BooleanOp::Subtract);
                assert_eq!(*with, b);
            }
            other => panic!("esperava Boolean, veio {other:?}"),
        }
        let after = n.eval_mesh(loaded.id).unwrap().signed_volume();
        assert!((after - before).abs() < 0.05, "volume antes {before}, depois {after}");
    }
}
