//! Cenas nativas da engine 3D (`.tcena`, `format: "anima.cena"`).
//!
//! Uma cena é uma lista de nós com hierarquia por `parent` (id do nó),
//! `owner`, `groups`, `unique_name_in_owner` e `instance` de subcena. O
//! formato texto novo (version 2) usa seções `[tcena]`, `[ext_resource]`,
//! `[sub_resource]` e `[node]` com propriedades `Variant` tipadas
//! (`transform = Transform3D(...)`, `visible = true`, `primitive/camera/light/
//! collision/body` como dicionários, `mesh/material/script` como
//! `ExtResource("id")`, `node_paths = PackedStringArray(...)` e
//! `extra_properties` preservadas).
//!
//! O JSON legado (`format:"anima.cena"`, version 1) continua aceito por
//! `Cena::from_json`/`Cena::load`; `save` grava sempre texto novo. Um arquivo
//! com `format:"techne.tcena"` é o projeto de cidade/cenário da cinemática e é
//! recusado com erro claro (deve ser migrado para `.tcidade`).

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use super::doc::{write_atomic, Document, Property, Section};
use super::project::{resolve_existing, safe_relative};
use super::resource::{from_res_path, to_res_path, validate_variant, ExtResource, SubResource};
use super::uid::Uid;
use super::variant::{Transform3D, Variant};
use crate::math::{v3, M4};

pub const FORMAT: &str = "anima.cena";
/// Versão do formato texto novo; JSON legado v1 é aceito e migrado.
pub const VERSION: u32 = 2;
pub const LEGACY_VERSION: u32 = 1;

fn default_format() -> String {
    FORMAT.to_string()
}
fn default_version() -> u32 {
    VERSION
}
fn default_cena_uid() -> Uid {
    Uid::from_seed("cena", "cena")
}
fn default_meta() -> Value {
    serde_json::json!({})
}
fn default_true() -> bool {
    true
}

/// Tipos de nó aceitos pela cena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Node3d,
    MeshInstance,
    Camera,
    DirectionalLight,
    OmniLight,
    SpotLight,
    StaticBody,
    CharacterBody,
    RigidBody,
    Area,
    CollisionShape,
    Environment,
    Marker,
    Script,
}

impl NodeKind {
    pub const ALL: [NodeKind; 14] = [
        NodeKind::Node3d,
        NodeKind::MeshInstance,
        NodeKind::Camera,
        NodeKind::DirectionalLight,
        NodeKind::OmniLight,
        NodeKind::SpotLight,
        NodeKind::StaticBody,
        NodeKind::CharacterBody,
        NodeKind::RigidBody,
        NodeKind::Area,
        NodeKind::CollisionShape,
        NodeKind::Environment,
        NodeKind::Marker,
        NodeKind::Script,
    ];

    /// Nome canônico snake_case (JSON legado e API existente).
    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::Node3d => "node3d",
            NodeKind::MeshInstance => "mesh_instance",
            NodeKind::Camera => "camera",
            NodeKind::DirectionalLight => "directional_light",
            NodeKind::OmniLight => "omni_light",
            NodeKind::SpotLight => "spot_light",
            NodeKind::StaticBody => "static_body",
            NodeKind::CharacterBody => "character_body",
            NodeKind::RigidBody => "rigid_body",
            NodeKind::Area => "area",
            NodeKind::CollisionShape => "collision_shape",
            NodeKind::Environment => "environment",
            NodeKind::Marker => "marker",
            NodeKind::Script => "script",
        }
    }

    /// Nome estilo Godot usado no texto `.tcena` (`Node3D`, `MeshInstance3D`, ...).
    pub fn godot_name(self) -> &'static str {
        match self {
            NodeKind::Node3d => "Node3D",
            NodeKind::MeshInstance => "MeshInstance3D",
            NodeKind::Camera => "Camera3D",
            NodeKind::DirectionalLight => "DirectionalLight3D",
            NodeKind::OmniLight => "OmniLight3D",
            NodeKind::SpotLight => "SpotLight3D",
            NodeKind::StaticBody => "StaticBody3D",
            NodeKind::CharacterBody => "CharacterBody3D",
            NodeKind::RigidBody => "RigidBody3D",
            NodeKind::Area => "Area3D",
            NodeKind::CollisionShape => "CollisionShape3D",
            NodeKind::Environment => "Environment",
            NodeKind::Marker => "Marker3D",
            NodeKind::Script => "Script",
        }
    }

    /// Aceita os nomes snake_case atuais e os nomes Godot-like.
    pub fn parse(s: &str) -> Option<NodeKind> {
        let lower = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        if let Some(k) = NodeKind::ALL.iter().copied().find(|k| k.as_str() == lower) {
            return Some(k);
        }
        NodeKind::ALL
            .iter()
            .copied()
            .find(|k| k.godot_name().eq_ignore_ascii_case(s.trim()))
            .or_else(|| match s.trim() {
                "Node3D" | "Node3d" => Some(NodeKind::Node3d),
                "MeshInstance3D" => Some(NodeKind::MeshInstance),
                "Camera3D" => Some(NodeKind::Camera),
                "DirectionalLight3D" => Some(NodeKind::DirectionalLight),
                "OmniLight3D" => Some(NodeKind::OmniLight),
                "SpotLight3D" => Some(NodeKind::SpotLight),
                "StaticBody3D" => Some(NodeKind::StaticBody),
                "CharacterBody3D" => Some(NodeKind::CharacterBody),
                "RigidBody3D" => Some(NodeKind::RigidBody),
                "Area3D" => Some(NodeKind::Area),
                "CollisionShape3D" => Some(NodeKind::CollisionShape),
                "Marker3D" => Some(NodeKind::Marker),
                _ => None,
            })
    }

    pub fn is_body(self) -> bool {
        matches!(
            self,
            NodeKind::StaticBody | NodeKind::CharacterBody | NodeKind::RigidBody | NodeKind::Area
        )
    }
}

impl std::fmt::Display for NodeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl serde::Serialize for NodeKind {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for NodeKind {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        NodeKind::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "kind de nó inválido \"{s}\" (válidos: node3d, mesh_instance, camera, directional_light, \
                 omni_light, spot_light, static_body, character_body, rigid_body, area, collision_shape, \
                 environment, marker, script; ou nomes Godot como Node3D, MeshInstance3D)"
            ))
        })
    }
}

fn default_rotation() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}
fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

/// Transformação local: translação, rotação quatérnio `[x, y, z, w]` e escala.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default)]
    pub translation: [f32; 3],
    #[serde(default = "default_rotation")]
    pub rotation: [f32; 4],
    #[serde(default = "default_scale")]
    pub scale: [f32; 3],
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            translation: [0.0, 0.0, 0.0],
            rotation: default_rotation(),
            scale: default_scale(),
        }
    }
}

impl Transform {
    /// Matriz 4×4 local (translação × rotação × escala).
    pub fn matrix(&self) -> M4 {
        let t = v3(
            self.translation[0],
            self.translation[1],
            self.translation[2],
        );
        let s = v3(self.scale[0], self.scale[1], self.scale[2]);
        let len = (self.rotation[0] * self.rotation[0]
            + self.rotation[1] * self.rotation[1]
            + self.rotation[2] * self.rotation[2]
            + self.rotation[3] * self.rotation[3])
            .sqrt();
        let q = if len > 1e-8 {
            [
                self.rotation[0] / len,
                self.rotation[1] / len,
                self.rotation[2] / len,
                self.rotation[3] / len,
            ]
        } else {
            default_rotation()
        };
        M4::trs(t, q, s)
    }

    pub fn position(&self) -> crate::math::V3 {
        v3(
            self.translation[0],
            self.translation[1],
            self.translation[2],
        )
    }

    pub fn is_finite(&self) -> bool {
        self.translation.iter().all(|v| v.is_finite())
            && self.rotation.iter().all(|v| v.is_finite())
            && self.scale.iter().all(|v| v.is_finite())
    }
}

fn default_size3() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_plane_size() -> [f32; 2] {
    [1.0, 1.0]
}
fn default_radius() -> f32 {
    0.5
}
fn default_capsule_height() -> f32 {
    1.8
}

/// Primitiva geométrica de um nó `mesh_instance` (ou qualquer nó com `primitive`).
///
/// Serializa no esquema nativo do `motor` (`{"type":"box","size":[x,y,z]}`…).
/// Na desserialização também aceita o esquema da ponte Godot
/// (`{"type":"BoxMesh","properties":{"size":"Vector3(x, y, z)"}}`…).
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PrimitiveDef {
    Box { size: [f32; 3] },
    Sphere { radius: f32 },
    Plane { size: [f32; 2] },
    Capsule { radius: f32, height: f32 },
}

impl<'de> Deserialize<'de> for PrimitiveDef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        use serde::de::Error as _;
        let valor = Value::deserialize(deserializer)?;
        let Some(obj) = valor.as_object() else {
            return Err(D::Error::custom("primitive deve ser um objeto JSON"));
        };
        let tipo = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let props = obj.get("properties").and_then(Value::as_object);
        let vetor = |chave: &str, n: usize| -> Result<Option<Vec<f32>>, String> {
            if let Some(v) = obj.get(chave) {
                let Some(arr) = v.as_array() else {
                    return Err(format!("\"{chave}\" deve ser uma lista de números"));
                };
                if arr.len() < n {
                    return Err(format!("\"{chave}\" precisa de {n} números"));
                }
                return arr[..n]
                    .iter()
                    .map(|x| {
                        x.as_f64()
                            .map(|f| f as f32)
                            .ok_or_else(|| format!("\"{chave}\" contém valor não numérico"))
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map(Some);
            }
            if let Some(p) = props {
                if let Some(Value::String(s)) = p.get(chave) {
                    let (Some(ini), Some(fim)) = (s.find('('), s.rfind(')')) else {
                        return Err(format!("\"{chave}\" com formato inválido: {s:?}"));
                    };
                    let nums: Vec<f32> = s[ini + 1..fim]
                        .split(',')
                        .map(|x| {
                            x.trim()
                                .parse::<f32>()
                                .map_err(|_| format!("\"{chave}\" contém número inválido: {s:?}"))
                        })
                        .collect::<Result<_, _>>()?;
                    if nums.len() < n {
                        return Err(format!("\"{chave}\" precisa de {n} números"));
                    }
                    return Ok(Some(nums[..n].to_vec()));
                }
            }
            Ok(None)
        };
        let escalar = |chave: &str| -> Result<Option<f32>, String> {
            if let Some(v) = obj.get(chave) {
                return v
                    .as_f64()
                    .map(|f| Some(f as f32))
                    .ok_or_else(|| format!("\"{chave}\" deve ser numérico"));
            }
            if let Some(p) = props {
                if let Some(v) = p.get(chave) {
                    return match v {
                        Value::String(s) => s
                            .trim()
                            .parse::<f32>()
                            .map(Some)
                            .map_err(|_| format!("\"{chave}\" contém número inválido: {s:?}")),
                        outro => outro
                            .as_f64()
                            .map(|f| Some(f as f32))
                            .ok_or_else(|| format!("\"{chave}\" deve ser numérico")),
                    };
                }
            }
            Ok(None)
        };
        match tipo {
            "box" | "BoxMesh" | "box_mesh" => {
                let s = vetor("size", 3)
                    .map_err(D::Error::custom)?
                    .unwrap_or_else(|| default_size3().to_vec());
                Ok(PrimitiveDef::Box {
                    size: [s[0], s[1], s[2]],
                })
            }
            "plane" | "PlaneMesh" | "plane_mesh" => {
                let s = vetor("size", 2)
                    .map_err(D::Error::custom)?
                    .unwrap_or_else(|| default_plane_size().to_vec());
                Ok(PrimitiveDef::Plane { size: [s[0], s[1]] })
            }
            "sphere" | "SphereMesh" | "sphere_mesh" => {
                let radius = escalar("radius")
                    .map_err(D::Error::custom)?
                    .unwrap_or_else(default_radius);
                Ok(PrimitiveDef::Sphere { radius })
            }
            "capsule" | "CapsuleMesh" | "capsule_mesh" => {
                let radius = escalar("radius")
                    .map_err(D::Error::custom)?
                    .unwrap_or_else(default_radius);
                let height = escalar("height")
                    .map_err(D::Error::custom)?
                    .unwrap_or_else(default_capsule_height);
                Ok(PrimitiveDef::Capsule { radius, height })
            }
            outro => Err(D::Error::custom(format!(
                "tipo de primitive inválido ou desconhecido: {outro:?}"
            ))),
        }
    }
}

fn default_fov() -> f32 {
    75.0
}
fn default_near() -> f32 {
    0.05
}
fn default_far() -> f32 {
    1000.0
}

/// Configuração do nó `camera`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraDef {
    #[serde(default = "default_fov")]
    pub fov: f32,
    #[serde(default = "default_near")]
    pub near: f32,
    #[serde(default = "default_far")]
    pub far: f32,
    /// `active` no `.tcena` do `motor`; aceita `current` vindo da ponte Godot.
    #[serde(default = "default_true", alias = "current")]
    pub active: bool,
    /// `"perspective"`, `"orthogonal"` ou `"frustum"` (como no Godot).
    #[serde(default = "default_camera_projection")]
    pub projection: String,
    /// Tamanho da câmera ortográfica (campo `size` do Godot).
    #[serde(default = "default_camera_size")]
    pub size: f32,
}

fn default_camera_projection() -> String {
    "perspective".to_string()
}
fn default_camera_size() -> f32 {
    1.0
}

impl Default for CameraDef {
    fn default() -> Self {
        CameraDef {
            fov: default_fov(),
            near: default_near(),
            far: default_far(),
            active: true,
            projection: default_camera_projection(),
            size: default_camera_size(),
        }
    }
}

fn default_color3() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_energy() -> f32 {
    1.0
}
fn default_light_range() -> f32 {
    10.0
}
fn default_light_angle() -> f32 {
    45.0
}

/// Configuração de luz (direcional, omni ou spot).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LightDef {
    #[serde(default = "default_color3")]
    pub color: [f32; 3],
    #[serde(default = "default_energy")]
    pub energy: f32,
    #[serde(default = "default_light_range")]
    pub range: f32,
    /// Abertura do spot em graus; aceita `spot_angle` vindo da ponte Godot.
    #[serde(default = "default_light_angle", alias = "spot_angle")]
    pub angle: f32,
    /// Sombras (campo `shadow_enabled` da ponte Godot).
    #[serde(default)]
    pub shadow_enabled: bool,
    /// Atenuação (omni/spot) quando conhecida; `null` omite no `.tcena`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attenuation: Option<f32>,
    /// Atenuação do cone do spot quando conhecida.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot_angle_attenuation: Option<f32>,
}

impl Default for LightDef {
    fn default() -> Self {
        LightDef {
            color: default_color3(),
            energy: default_energy(),
            range: default_light_range(),
            angle: default_light_angle(),
            shadow_enabled: false,
            attenuation: None,
            spot_angle_attenuation: None,
        }
    }
}

/// Forma do colisor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollisionShape {
    Box,
    Sphere,
    Capsule,
    Cylinder,
    WorldBoundary,
    ConvexPolygon,
    ConcavePolygon,
    Unknown,
}

impl CollisionShape {
    pub const ALL: [CollisionShape; 8] = [
        CollisionShape::Box,
        CollisionShape::Sphere,
        CollisionShape::Capsule,
        CollisionShape::Cylinder,
        CollisionShape::WorldBoundary,
        CollisionShape::ConvexPolygon,
        CollisionShape::ConcavePolygon,
        CollisionShape::Unknown,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            CollisionShape::Box => "box",
            CollisionShape::Sphere => "sphere",
            CollisionShape::Capsule => "capsule",
            CollisionShape::Cylinder => "cylinder",
            CollisionShape::WorldBoundary => "world_boundary",
            CollisionShape::ConvexPolygon => "convex_polygon",
            CollisionShape::ConcavePolygon => "concave_polygon",
            CollisionShape::Unknown => "unknown",
        }
    }

    pub fn parse(s: &str) -> Option<CollisionShape> {
        CollisionShape::ALL
            .iter()
            .copied()
            .find(|k| k.as_str() == s)
    }
}

impl std::fmt::Display for CollisionShape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

fn default_collision_shape() -> CollisionShape {
    CollisionShape::Box
}

/// Colisor de um corpo ou área.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollisionDef {
    #[serde(default = "default_collision_shape")]
    pub shape: CollisionShape,
    #[serde(default)]
    pub size: Option<[f32; 3]>,
    #[serde(default)]
    pub radius: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
    #[serde(default)]
    pub trigger: bool,
}

impl Default for CollisionDef {
    fn default() -> Self {
        CollisionDef {
            shape: CollisionShape::Box,
            size: None,
            radius: None,
            height: None,
            trigger: false,
        }
    }
}

impl CollisionDef {
    pub fn box_size(&self) -> [f32; 3] {
        self.size.unwrap_or([1.0, 1.0, 1.0])
    }

    pub fn radius_value(&self) -> f32 {
        self.radius.unwrap_or(0.5)
    }

    pub fn height_value(&self) -> f32 {
        self.height.unwrap_or(1.8)
    }
}

fn default_mass() -> f32 {
    1.0
}
fn default_speed() -> f32 {
    5.0
}
fn default_run() -> f32 {
    8.0
}
fn default_jump() -> f32 {
    4.5
}

/// Parâmetros de corpo/controlador.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyDef {
    #[serde(default = "default_mass")]
    pub mass: f32,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default = "default_run")]
    pub run: f32,
    #[serde(default = "default_jump")]
    pub jump: f32,
    /// `null` usa a gravidade do projeto.
    #[serde(default)]
    pub gravity: Option<f32>,
}

impl Default for BodyDef {
    fn default() -> Self {
        BodyDef {
            mass: default_mass(),
            speed: default_speed(),
            run: default_run(),
            jump: default_jump(),
            gravity: None,
        }
    }
}

/// Um nó da cena. Os campos anuláveis são `None`/`null` quando não se aplicam.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub kind: NodeKind,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub mesh: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub primitive: Option<PrimitiveDef>,
    #[serde(default)]
    pub script: Option<String>,
    #[serde(default)]
    pub camera: Option<CameraDef>,
    #[serde(default)]
    pub light: Option<LightDef>,
    #[serde(default)]
    pub collision: Option<CollisionDef>,
    #[serde(default)]
    pub body: Option<BodyDef>,
    #[serde(default = "default_meta")]
    pub meta: Value,
    /// Dono no sentido do Godot (`"."` ou id/nome de nó).
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(default)]
    pub unique_name_in_owner: bool,
    /// Caminho (`res://...`/relativo) ou UID de uma subcena `.tcena`.
    #[serde(default)]
    pub instance: Option<String>,
    /// Caminhos de nós referenciados (`NodePath`/`PackedStringArray`).
    #[serde(default)]
    pub node_paths: Vec<String>,
    /// Propriedades desconhecidas preservadas para roundtrip.
    #[serde(default)]
    pub extra_properties: BTreeMap<String, Variant>,
}

impl Node {
    /// Nó mínimo com transformação identidade.
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: NodeKind) -> Node {
        Node {
            id: id.into(),
            name: name.into(),
            kind,
            parent: None,
            transform: Transform::default(),
            visible: true,
            mesh: None,
            material: None,
            primitive: None,
            script: None,
            camera: None,
            light: None,
            collision: None,
            body: None,
            meta: default_meta(),
            owner: None,
            groups: Vec::new(),
            unique_name_in_owner: false,
            instance: None,
            node_paths: Vec::new(),
            extra_properties: BTreeMap::new(),
        }
    }

    pub fn at(mut self, x: f32, y: f32, z: f32) -> Node {
        self.transform.translation = [x, y, z];
        self
    }

    pub fn with_parent(mut self, parent: impl Into<String>) -> Node {
        self.parent = Some(parent.into());
        self
    }

    pub fn with_owner(mut self, owner: impl Into<String>) -> Node {
        self.owner = Some(owner.into());
        self
    }

    pub fn with_groups(mut self, groups: impl IntoIterator<Item = impl Into<String>>) -> Node {
        self.groups = groups.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_instance(mut self, instance: impl Into<String>) -> Node {
        self.instance = Some(instance.into());
        self
    }
}

/// Documento `.tcena` (`anima.cena`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cena {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_cena_uid")]
    pub uid: Uid,
    #[serde(default)]
    pub name: String,
    /// Id (ou nome) do nó raiz explícito; `None` usa o primeiro nó sem parent.
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default = "default_meta")]
    pub meta: Value,
    #[serde(default)]
    pub ext_resources: Vec<ExtResource>,
    #[serde(default)]
    pub sub_resources: Vec<SubResource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_sections: Vec<Section>,
}

impl Default for Cena {
    fn default() -> Self {
        Cena {
            format: default_format(),
            version: default_version(),
            uid: default_cena_uid(),
            name: String::new(),
            root: None,
            nodes: Vec::new(),
            meta: default_meta(),
            ext_resources: Vec::new(),
            sub_resources: Vec::new(),
            extra_sections: Vec::new(),
        }
    }
}

impl Cena {
    /// Cena vazia com nome e UID determinístico.
    pub fn new(name: impl Into<String>) -> Cena {
        let name = name.into();
        let uid = Uid::from_seed("cena", &format!("cena|{name}"));
        Cena {
            name,
            uid,
            ..Cena::default()
        }
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    /// Raiz efetiva: `root` explícito ou o primeiro nó sem parent.
    pub fn root_id(&self) -> Option<&str> {
        if let Some(root) = self.root.as_deref() {
            if root != "." {
                return Some(root);
            }
        }
        self.nodes
            .iter()
            .find(|n| n.parent.is_none())
            .map(|n| n.id.as_str())
    }

    pub fn ext_resource(&self, id: &str) -> Option<&ExtResource> {
        self.ext_resources.iter().find(|r| r.id == id)
    }

    pub fn sub_resource(&self, id: &str) -> Option<&SubResource> {
        self.sub_resources.iter().find(|r| r.id == id)
    }

    /// Resolve `ExtResource("id")` para o caminho relativo.
    pub fn resolve_ext_path(&self, id: &str) -> Option<&str> {
        self.ext_resource(id).and_then(|r| r.path.as_deref())
    }

    pub fn normalize(&mut self) {
        if self.format.is_empty() {
            self.format = FORMAT.to_string();
        }
        if self.version == 0 || self.version == LEGACY_VERSION {
            self.version = VERSION;
        }
        for ext in &mut self.ext_resources {
            if let Some(p) = &ext.path {
                ext.path = Some(from_res_path(p));
            }
        }
        for sub in &mut self.sub_resources {
            if let Some(p) = &sub.path {
                sub.path = Some(from_res_path(p));
            }
        }
        for n in &mut self.nodes {
            for field in [&mut n.mesh, &mut n.material, &mut n.script] {
                if let Some(p) = field.as_deref() {
                    if !p.starts_with("sub://") {
                        *field = Some(from_res_path(p));
                    }
                }
            }
            if let Some(inst) = n.instance.as_deref() {
                if !inst.starts_with("uid://") && !inst.starts_with("sub://") {
                    n.instance = Some(from_res_path(inst));
                }
            }
        }
    }

    /// Valida ids, hierarquia, kinds, referências e parâmetros numéricos.
    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!(
                "formato inválido: esperado \"{FORMAT}\", veio \"{}\"",
                self.format
            ));
        }
        if self.version != VERSION && self.version != LEGACY_VERSION {
            return Err(format!(
                "versão de cena não suportada: {} (esperado {VERSION}, legado {LEGACY_VERSION})",
                self.version
            ));
        }
        self.uid.validate()?;
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut names: HashSet<&str> = HashSet::new();
        for (i, n) in self.nodes.iter().enumerate() {
            if n.id.trim().is_empty() {
                return Err(format!("nó #{i} sem id"));
            }
            if let Some(prev) = seen.insert(n.id.as_str(), i) {
                return Err(format!(
                    "id de nó duplicado: \"{}\" (nós #{prev} e #{i})",
                    n.id
                ));
            }
            if !n.name.trim().is_empty() {
                names.insert(n.name.as_str());
            }
        }
        // recursos externos/embutidos
        let mut res_ids: HashSet<&str> = HashSet::new();
        for ext in &self.ext_resources {
            if ext.id.trim().is_empty() {
                return Err("ext_resource sem id".into());
            }
            if !res_ids.insert(ext.id.as_str()) {
                return Err(format!("id de recurso duplicado: \"{}\"", ext.id));
            }
            if let Some(path) = &ext.path {
                if safe_relative(path).is_none() {
                    return Err(format!(
                        "caminho inseguro no ext_resource \"{}\": {path:?}",
                        ext.id
                    ));
                }
            }
            if let Some(uid) = &ext.uid {
                uid.validate()?;
            }
        }
        for sub in &self.sub_resources {
            if sub.id.trim().is_empty() {
                return Err("sub_resource sem id".into());
            }
            if !res_ids.insert(sub.id.as_str()) {
                return Err(format!("id de recurso duplicado: \"{}\"", sub.id));
            }
            if sub.type_.trim().is_empty() {
                return Err(format!("sub_resource \"{}\" sem type", sub.id));
            }
            validate_variant(&Variant::Dictionary(sub.properties.clone()))?;
        }
        if let Some(root) = &self.root {
            if root != "." && !seen.contains_key(root.as_str()) && !names.contains(root.as_str()) {
                return Err(format!(
                    "root \"{root}\" não corresponde a nenhum nó da cena"
                ));
            }
        }
        for (i, n) in self.nodes.iter().enumerate() {
            if let Some(parent) = &n.parent {
                if !seen.contains_key(parent.as_str()) {
                    return Err(format!(
                        "nó \"{}\" aponta para parent inexistente \"{parent}\"",
                        n.id
                    ));
                }
                if parent == &n.id {
                    return Err(format!("nó \"{}\" é pai de si mesmo (ciclo)", n.id));
                }
            }
            if let Some(owner) = &n.owner {
                if owner != "."
                    && !seen.contains_key(owner.as_str())
                    && !names.contains(owner.as_str())
                {
                    return Err(format!(
                        "owner \"{owner}\" do nó \"{}\" não existe na cena",
                        n.id
                    ));
                }
            }
            for g in &n.groups {
                if g.trim().is_empty() {
                    return Err(format!("grupo vazio no nó \"{}\"", n.id));
                }
            }
            for p in &n.node_paths {
                if p.trim().is_empty() {
                    return Err(format!("node_path vazio no nó \"{}\"", n.id));
                }
            }
            if let Some(inst) = &n.instance {
                if inst.starts_with("uid://") {
                    Uid::parse(inst)?;
                } else if inst.starts_with("sub://") {
                    let id = inst.trim_start_matches("sub://");
                    if !res_ids.contains(id) {
                        return Err(format!(
                            "instance SubResource(\"{id}\") inexistente no nó \"{}\"",
                            n.id
                        ));
                    }
                } else if safe_relative(inst).is_none() {
                    return Err(format!(
                        "instance inválida no nó \"{}\" (use res:///relativo seguro ou uid://): {inst:?}",
                        n.id
                    ));
                }
            }
            if !n.transform.is_finite() {
                return Err(format!("transformação não finita no nó \"{}\"", n.id));
            }
            let q = &n.transform.rotation;
            let qlen = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
            if !qlen.is_finite() || qlen < 1e-6 {
                return Err(format!("quatérnio de rotação inválido no nó \"{}\"", n.id));
            }
            if n.transform.scale.contains(&0.0) {
                return Err(format!("escala zero no nó \"{}\"", n.id));
            }
            for (campo, valor) in [
                ("mesh", &n.mesh),
                ("material", &n.material),
                ("script", &n.script),
            ] {
                if let Some(rel) = valor {
                    if let Some(id) = rel.strip_prefix("sub://") {
                        if !res_ids.contains(id) {
                            return Err(format!(
                                "caminho {campo} do nó \"{}\" referencia SubResource(\"{id}\") inexistente",
                                n.id
                            ));
                        }
                    } else if safe_relative(rel).is_none() {
                        return Err(format!(
                            "caminho {campo} inseguro no nó \"{}\" (use relativo seguro): {rel:?}",
                            n.id
                        ));
                    }
                }
            }
            for (key, v) in &n.extra_properties {
                if key.trim().is_empty() {
                    return Err(format!(
                        "propriedade extra com chave vazia no nó \"{}\"",
                        n.id
                    ));
                }
                validate_variant(v).map_err(|e| {
                    format!("propriedade extra {key:?} inválida no nó \"{}\": {e}", n.id)
                })?;
            }
            validate_node_blocks(n)?;
            // caminhada de pais: se voltar a um nó já visto, há ciclo
            let mut visited: HashSet<&str> = HashSet::new();
            visited.insert(n.id.as_str());
            let mut cur = n.parent.as_deref();
            while let Some(pid) = cur {
                if !visited.insert(pid) {
                    return Err(format!(
                        "ciclo na hierarquia de nós envolvendo \"{}\" (nó {i})",
                        n.id
                    ));
                }
                cur = self.node(pid).and_then(|p| p.parent.as_deref());
            }
        }
        Ok(())
    }

    /// Lê e valida uma cena do disco (texto novo ou JSON legado; recusa
    /// `techne.tcena` de cidade/cenário com erro claro).
    pub fn load(path: &Path) -> Result<Cena, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler a cena {}: {e}", path.display()))?;
        let trimmed = text.trim_start();
        let mut cena = if trimmed.starts_with('{') {
            let value: Value = serde_json::from_str(&text)
                .map_err(|e| format!("cena inválida em {}: {e}", path.display()))?;
            let fmt = value.get("format").and_then(Value::as_str).unwrap_or("");
            if fmt == "techne.tcena"
                || fmt == "techne.tfilm"
                || fmt == "techne.tcidade"
                || fmt == "techne.tfilme"
            {
                return Err(format!(
                    "{} é um projeto de cidade/cenário ({fmt}), não uma cena do motor (.tcena anima.cena); use a extensão .tcidade (cinematica)",
                    path.display()
                ));
            }
            let mut c: Cena = serde_json::from_value(value.clone())
                .map_err(|e| format!("cena inválida em {}: {e}", path.display()))?;
            if value.get("uid").is_none() {
                c.uid = Uid::from_seed("cena", &path.to_string_lossy());
            }
            c
        } else if trimmed.starts_with("[tcena") {
            Cena::from_text(&text)
                .map_err(|e| format!("cena inválida em {}: {e}", path.display()))?
        } else if trimmed.starts_with('[') {
            let kind = trimmed
                .trim_start_matches('[')
                .split(|c: char| c.is_whitespace() || c == ']')
                .next()
                .unwrap_or("");
            return Err(format!(
                "cena inválida em {}: arquivo [{}] não é uma cena [tcena]",
                path.display(),
                kind
            ));
        } else {
            return Err(format!(
                "cena inválida em {}: esperado [tcena ...] ou JSON legado",
                path.display()
            ));
        };
        cena.normalize();
        cena.validate()?;
        Ok(cena)
    }

    /// Lê o JSON legado (`format:"anima.cena"`, version 1 ou 2).
    pub fn from_json(text: &str) -> Result<Cena, String> {
        let value: Value = serde_json::from_str(text).map_err(|e| format!("cena inválida: {e}"))?;
        if let Some(fmt) = value.get("format").and_then(Value::as_str) {
            if fmt == "techne.tcena" || fmt == "techne.tcidade" || fmt == "techne.tfilme" {
                return Err(format!(
                    "formato {fmt:?} é projeto de cidade/cenário (.tcidade/cinematica), não uma cena do motor (.tcena anima.cena)"
                ));
            }
        }
        let mut c: Cena =
            serde_json::from_value(value.clone()).map_err(|e| format!("cena inválida: {e}"))?;
        if value.get("uid").is_none() {
            c.uid = Uid::from_seed("cena", &format!("cena|{}|{}", c.name, c.nodes.len()));
        }
        c.normalize();
        c.validate()?;
        Ok(c)
    }

    /// Lê o formato texto novo (`[tcena ...]`).
    pub fn from_text(text: &str) -> Result<Cena, String> {
        let doc = Document::parse(text).map_err(|e| format!("cena inválida: {e}"))?;
        let Some(first) = doc.sections.first() else {
            return Err("cena vazia".into());
        };
        if first.kind != "tcena" {
            return Err(format!(
                "formato de cena inválido: esperado [tcena ...], veio [{} ...]",
                first.kind
            ));
        }
        let mut cena = Cena::default();
        cena.nodes.clear();
        cena.ext_resources.clear();
        cena.sub_resources.clear();
        cena.extra_sections.clear();
        cena.format = FORMAT.to_string();
        cena.version = VERSION;
        if let Some(fmt) = first.attr("format") {
            match fmt {
                Variant::Int(i) => cena.version = u32::try_from(*i).unwrap_or(0),
                Variant::String(s) if s == FORMAT => cena.format = s.clone(),
                Variant::String(s) if s == "2" => cena.version = 2,
                Variant::String(s) if s == "1" => cena.version = LEGACY_VERSION,
                outro => {
                    return Err(format!(
                        "atributo format inválido no cabeçalho [tcena]: {}",
                        outro.type_name()
                    ))
                }
            }
        }
        let mut uid_attr = None;
        if let Some(uid) = first.attr_str("uid") {
            uid_attr = Some(Uid::parse(uid)?);
        }
        if let Some(name) = first.attr_str("name") {
            cena.name = name.to_string();
        }
        if let Some(root) = first.attr_str("root") {
            cena.root = if root.is_empty() || root == "." {
                None
            } else {
                Some(root.to_string())
            };
        }
        if let Some(meta) = first.property("meta") {
            cena.meta = meta.to_json();
        }
        // 1ª passada: recursos externos/embutidos
        for sec in doc.sections.iter().skip(1) {
            match sec.kind.as_str() {
                "ext_resource" => cena.ext_resources.push(parse_ext(sec)?),
                "sub_resource" => cena.sub_resources.push(parse_sub(sec)?),
                _ => {}
            }
        }
        // 2ª passada: nós, meta e seções desconhecidas
        for sec in doc.sections.iter().skip(1) {
            match sec.kind.as_str() {
                "ext_resource" | "sub_resource" => {}
                "node" => {
                    let node = parse_node(sec, &cena)?;
                    cena.nodes.push(node);
                }
                "meta" => {
                    if let Some(data) = sec.property("data") {
                        cena.meta = data.to_json();
                    } else if !sec.properties.is_empty() {
                        let mut map = serde_json::Map::new();
                        for p in &sec.properties {
                            map.insert(p.name.clone(), p.value.to_json());
                        }
                        cena.meta = Value::Object(map);
                    }
                }
                _ => cena.extra_sections.push(sec.clone()),
            }
        }
        if let Some(uid) = uid_attr {
            cena.uid = uid;
        } else {
            cena.uid = Uid::from_seed("cena", &format!("cena|{}", cena.name));
        }
        cena.normalize();
        cena.validate()?;
        Ok(cena)
    }

    /// Serializa no formato texto novo (`.tcena`), gerando `[ext_resource]`
    /// para malhas/materiais/scripts/instâncias referenciados por caminho.
    pub fn to_text(&self) -> Result<String, String> {
        let mut clean = self.clone();
        clean.normalize();
        clean.validate()?;

        let mut exts = clean.ext_resources.clone();
        let mut ids_used: HashSet<String> = exts.iter().map(|e| e.id.clone()).collect();
        let mut node_ext_ids: Vec<[Option<String>; 3]> = Vec::with_capacity(clean.nodes.len());
        for node in &clean.nodes {
            let mut row = [None, None, None];
            for (k, (field, value)) in [
                ("mesh", &node.mesh),
                ("material", &node.material),
                ("script", &node.script),
            ]
            .into_iter()
            .enumerate()
            {
                let Some(path) = value else { continue };
                if path.starts_with("sub://") {
                    continue;
                }
                let rel = from_res_path(path);
                let type_ = infer_ext_type(field, &rel);
                let id = ensure_ext(&mut exts, &mut ids_used, type_, &rel);
                row[k] = Some(id);
            }
            node_ext_ids.push(row);
        }
        let mut node_instance_ext: Vec<Option<String>> = Vec::with_capacity(clean.nodes.len());
        for node in &clean.nodes {
            if let Some(inst) = &node.instance {
                if inst.starts_with("uid://") || inst.starts_with("sub://") {
                    node_instance_ext.push(None);
                } else {
                    let rel = from_res_path(inst);
                    let id = ensure_ext(&mut exts, &mut ids_used, "Scene", &rel);
                    node_instance_ext.push(Some(id));
                }
            } else {
                node_instance_ext.push(None);
            }
        }

        let mut doc = Document::default();
        let mut main = Section::with_attrs(
            "tcena",
            vec![
                Property::new("format", Variant::Int(i64::from(clean.version))),
                Property::new("uid", Variant::String(clean.uid.to_string())),
            ],
        );
        if !clean.name.is_empty() {
            main.attrs
                .push(Property::new("name", Variant::String(clean.name.clone())));
        }
        if let Some(root) = &clean.root {
            main.attrs
                .push(Property::new("root", Variant::String(root.clone())));
        }
        if clean.meta != default_meta() {
            main.properties
                .push(Property::new("meta", Variant::from_json(&clean.meta)));
        }
        doc.sections.push(main);

        for ext in &exts {
            doc.sections.push(ext_to_section(ext));
        }
        for sub in &clean.sub_resources {
            doc.sections.push(sub_to_section(sub));
        }
        for (idx, node) in clean.nodes.iter().enumerate() {
            let mut sec = Section::new("node");
            sec.attrs.push(Property::new(
                "name",
                Variant::String(if node.name.is_empty() {
                    node.id.clone()
                } else {
                    node.name.clone()
                }),
            ));
            sec.attrs.push(Property::new(
                "type",
                Variant::String(node.kind.godot_name().to_string()),
            ));
            sec.attrs
                .push(Property::new("id", Variant::String(node.id.clone())));
            if let Some(parent) = &node.parent {
                sec.attrs
                    .push(Property::new("parent", Variant::String(parent.clone())));
            }
            if let Some(owner) = &node.owner {
                sec.attrs
                    .push(Property::new("owner", Variant::String(owner.clone())));
            }
            if !node.groups.is_empty() {
                sec.attrs.push(Property::new(
                    "groups",
                    Variant::Array(
                        node.groups
                            .iter()
                            .map(|g| Variant::String(g.clone()))
                            .collect(),
                    ),
                ));
            }
            if node.unique_name_in_owner {
                sec.attrs
                    .push(Property::new("unique_name_in_owner", Variant::Bool(true)));
            }
            if let Some(inst) = &node.instance {
                let value = if let Some(id) = &node_instance_ext[idx] {
                    Variant::ExtResource(id.clone())
                } else {
                    Variant::String(inst.clone())
                };
                sec.attrs.push(Property::new("instance", value));
            }

            sec.properties.push(Property::new(
                "transform",
                Variant::Transform3D(Transform3D::from_trs(
                    node.transform.translation,
                    node.transform.rotation,
                    node.transform.scale,
                )),
            ));
            sec.properties
                .push(Property::new("visible", Variant::Bool(node.visible)));
            for (k, (name, value)) in [
                ("mesh", &node.mesh),
                ("material", &node.material),
                ("script", &node.script),
            ]
            .into_iter()
            .enumerate()
            {
                let Some(path) = value else { continue };
                let variant = if let Some(id) = path.strip_prefix("sub://") {
                    Variant::SubResource(id.to_string())
                } else if let Some(id) = &node_ext_ids[idx][k] {
                    Variant::ExtResource(id.clone())
                } else {
                    Variant::String(to_res_path(path))
                };
                sec.properties.push(Property::new(name, variant));
            }
            if let Some(p) = &node.primitive {
                sec.properties
                    .push(Property::new("primitive", primitive_to_variant(p)));
            }
            if let Some(c) = &node.camera {
                sec.properties
                    .push(Property::new("camera", camera_to_variant(c)));
            }
            if let Some(l) = &node.light {
                sec.properties
                    .push(Property::new("light", light_to_variant(l)));
            }
            if let Some(c) = &node.collision {
                sec.properties
                    .push(Property::new("collision", collision_to_variant(c)));
            }
            if let Some(b) = &node.body {
                sec.properties
                    .push(Property::new("body", body_to_variant(b)));
            }
            if !node.node_paths.is_empty() {
                sec.properties.push(Property::new(
                    "node_paths",
                    Variant::PackedStringArray(node.node_paths.clone()),
                ));
            }
            if node.meta != default_meta() {
                sec.properties
                    .push(Property::new("meta", Variant::from_json(&node.meta)));
            }
            for (key, value) in &node.extra_properties {
                if is_reserved_node_property(key) {
                    continue;
                }
                sec.properties
                    .push(Property::new(key.clone(), value.clone()));
            }
            doc.sections.push(sec);
        }
        for extra in &clean.extra_sections {
            doc.sections.push(extra.clone());
        }
        Ok(doc.format())
    }

    /// Serializa a cena/packed scene no formato texto (alias de `to_text`).
    pub fn pack(&self) -> Result<String, String> {
        self.to_text()
    }

    /// Expande instâncias de subcena usando o diretório atual como raiz; sem
    /// instâncias devolve um clone válido.
    pub fn instantiate(&self) -> Result<Cena, String> {
        self.instantiate_in(Path::new("."))
    }

    /// Alias de [`Cena::instantiate_in`].
    pub fn instantiate_with_root(&self, root: &Path) -> Result<Cena, String> {
        self.instantiate_in(root)
    }

    /// Expande instâncias de subcena resolvendo caminhos relativos/UID a partir
    /// de `root`. O nó com `instance` permanece como pai dos nós da subcena
    /// (ids prefixados por `<id>_`), e o campo `instance` é limpo no resultado.
    pub fn instantiate_in(&self, root: &Path) -> Result<Cena, String> {
        self.validate()?;
        if !self.nodes.iter().any(|n| n.instance.is_some()) {
            return Ok(self.clone());
        }
        let mut out = self.clone();
        out.validate()?;
        let pending: Vec<(String, String)> = self
            .nodes
            .iter()
            .filter_map(|n| n.instance.as_ref().map(|i| (n.id.clone(), i.clone())))
            .collect();
        for (base_id, inst) in pending {
            let child_path = if inst.starts_with("uid://") {
                let mut loader = super::resource::ResourceLoader::new(root.to_path_buf());
                let (path, _doc) = loader
                    .load_by_uid(&inst)
                    .map_err(|e| format!("não consegui resolver instância {inst}: {e}"))?;
                path
            } else {
                let rel = from_res_path(&inst);
                resolve_existing(root, "", &rel).ok_or_else(|| {
                    format!(
                        "instância de subcena não encontrada: {inst:?} (raiz {})",
                        root.display()
                    )
                })?
            };
            let child =
                Cena::load(&child_path).map_err(|e| format!("instância {inst} inválida: {e}"))?;
            let child_root_id = child
                .root_id()
                .map(|s| s.to_string())
                .or_else(|| child.nodes.first().map(|n| n.id.clone()));
            // id mapping
            let mut map: HashMap<String, String> = HashMap::new();
            let mut new_ids_used: HashSet<String> =
                out.nodes.iter().map(|n| n.id.clone()).collect();
            for cn in &child.nodes {
                let candidate = format!("{base_id}_{}", cn.id);
                let mut id = candidate.clone();
                let mut n = 2;
                while new_ids_used.contains(&id) {
                    id = format!("{candidate}_{n}");
                    n += 1;
                }
                new_ids_used.insert(id.clone());
                map.insert(cn.id.clone(), id);
            }
            let mut expanded = Vec::new();
            for cn in &child.nodes {
                let mut n = cn.clone();
                n.id = map.get(&cn.id).cloned().unwrap_or_else(|| cn.id.clone());
                n.parent = match &cn.parent {
                    Some(p) => map.get(p).cloned().or_else(|| Some(p.clone())),
                    None => Some(base_id.clone()),
                };
                if let Some(owner) = &cn.owner {
                    if owner != "." {
                        if let Some(mapped) = map.get(owner) {
                            n.owner = Some(mapped.clone());
                        } else {
                            n.owner = Some(".".to_string());
                        }
                    }
                }
                if Some(&cn.id) == child_root_id.as_ref() {
                    n.owner = None;
                }
                expanded.push(n);
            }
            // merge resources
            for ext in &child.ext_resources {
                if out
                    .ext_resources
                    .iter()
                    .any(|e| e.id == ext.id && e.path == ext.path)
                {
                    continue;
                }
                let mut ext = ext.clone();
                if out.ext_resources.iter().any(|e| e.id == ext.id) {
                    let new_id = format!("{base_id}_{}", ext.id);
                    if let Some(sub) = out.sub_resources.iter().find(|s| s.id == new_id) {
                        let _ = sub;
                    }
                    ext.id = new_id;
                }
                out.ext_resources.push(ext);
            }
            for sub in &child.sub_resources {
                if out.sub_resources.iter().any(|s| {
                    s.id == sub.id && s.type_ == sub.type_ && s.properties == sub.properties
                }) {
                    continue;
                }
                let mut sub = sub.clone();
                if out.sub_resources.iter().any(|s| s.id == sub.id) {
                    sub.id = format!("{base_id}_{}", sub.id);
                }
                out.sub_resources.push(sub);
            }
            if let Some(node) = out.nodes.iter_mut().find(|n| n.id == base_id) {
                node.instance = None;
            }
            out.nodes.extend(expanded);
        }
        // IDs remapeados podem mudar referências de parent/owner; valida.
        out.validate()?;
        Ok(out)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_text()?;
        write_atomic(path, &text)
    }

    /// JSON legado para compatibilidade/testes.
    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }
}

fn is_reserved_node_property(key: &str) -> bool {
    matches!(
        key,
        "transform"
            | "visible"
            | "mesh"
            | "material"
            | "script"
            | "primitive"
            | "camera"
            | "light"
            | "collision"
            | "body"
            | "node_paths"
            | "meta"
    )
}

fn infer_ext_type(field: &str, path: &str) -> &'static str {
    match field {
        "material" => return "Material",
        "script" => return "Script",
        "mesh" => return "Mesh",
        _ => {}
    }
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "tmat" | "trec" => "Material",
        "tcena" => "Scene",
        "tscript" | "gd" => "Script",
        "glb" | "gltf" | "tmodel" => "Mesh",
        "png" | "jpg" | "jpeg" | "webp" | "bmp" => "Texture",
        "timport" => "Import",
        _ => "Resource",
    }
}

fn ensure_ext(
    exts: &mut Vec<ExtResource>,
    ids_used: &mut HashSet<String>,
    type_: &str,
    rel: &str,
) -> String {
    if let Some(found) = exts.iter().find(|e| {
        e.path
            .as_deref()
            .map(|p| from_res_path(p) == from_res_path(rel))
            .unwrap_or(false)
    }) {
        return found.id.clone();
    }
    let prefix = match type_ {
        "Material" => "mat",
        "Mesh" => "mesh",
        "Script" => "script",
        "Scene" => "scene",
        "Texture" => "tex",
        _ => "res",
    };
    let mut n = 1usize;
    let id = loop {
        let candidate = format!("{prefix}_{n}");
        if !ids_used.contains(&candidate) {
            break candidate;
        }
        n += 1;
    };
    ids_used.insert(id.clone());
    exts.push(ExtResource::new(
        id.clone(),
        type_,
        Some(rel.to_string()),
        None,
    ));
    id
}

pub(crate) fn ext_to_section(ext: &ExtResource) -> Section {
    let mut sec = Section::new("ext_resource");
    sec.attrs
        .push(Property::new("type", Variant::String(ext.type_.clone())));
    if let Some(path) = &ext.path {
        sec.attrs
            .push(Property::new("path", Variant::String(to_res_path(path))));
    }
    sec.attrs
        .push(Property::new("id", Variant::String(ext.id.clone())));
    if let Some(uid) = &ext.uid {
        sec.attrs
            .push(Property::new("uid", Variant::String(uid.to_string())));
    }
    for (k, v) in &ext.properties {
        sec.properties.push(Property::new(k.clone(), v.clone()));
    }
    sec
}

pub(crate) fn sub_to_section(sub: &SubResource) -> Section {
    let mut sec = Section::new("sub_resource");
    sec.attrs
        .push(Property::new("type", Variant::String(sub.type_.clone())));
    sec.attrs
        .push(Property::new("id", Variant::String(sub.id.clone())));
    if let Some(path) = &sub.path {
        sec.attrs
            .push(Property::new("path", Variant::String(to_res_path(path))));
    }
    if let Some(uid) = &sub.uid {
        sec.attrs
            .push(Property::new("uid", Variant::String(uid.to_string())));
    }
    for (k, v) in &sub.properties {
        sec.properties.push(Property::new(k.clone(), v.clone()));
    }
    sec
}

fn parse_ext(sec: &Section) -> Result<ExtResource, String> {
    let id = sec
        .attr_str("id")
        .ok_or_else(|| "ext_resource sem atributo id".to_string())?
        .to_string();
    let type_ = sec.attr_str("type").unwrap_or("").to_string();
    if type_.trim().is_empty() {
        return Err(format!("ext_resource \"{id}\" sem atributo type"));
    }
    let path = match sec.attr_str("path") {
        Some(p) => Some(from_res_path(p)),
        None => sec.property_str("path").map(from_res_path),
    };
    let uid = match sec.attr_str("uid") {
        Some(s) if !s.trim().is_empty() => Some(Uid::parse(s)?),
        _ => None,
    };
    let mut properties = BTreeMap::new();
    for p in &sec.properties {
        if p.name != "path" && p.name != "uid" {
            properties.insert(p.name.clone(), p.value.clone());
        }
    }
    Ok(ExtResource {
        id,
        type_,
        path,
        uid,
        properties,
    })
}

fn parse_sub(sec: &Section) -> Result<SubResource, String> {
    let id = sec
        .attr_str("id")
        .ok_or_else(|| "sub_resource sem atributo id".to_string())?
        .to_string();
    let type_ = sec
        .attr_str("type")
        .ok_or_else(|| format!("sub_resource \"{id}\" sem atributo type"))?
        .to_string();
    let path = sec.attr_str("path").map(from_res_path);
    let uid = match sec.attr_str("uid") {
        Some(s) if !s.trim().is_empty() => Some(Uid::parse(s)?),
        _ => None,
    };
    let mut properties = BTreeMap::new();
    for p in &sec.properties {
        properties.insert(p.name.clone(), p.value.clone());
    }
    Ok(SubResource {
        id,
        type_,
        path,
        uid,
        properties,
    })
}

fn parse_node(sec: &Section, cena: &Cena) -> Result<Node, String> {
    let id = sec
        .attr_str("id")
        .ok_or_else(|| "nó sem atributo id".to_string())?
        .to_string();
    let name = sec.attr_str("name").unwrap_or(id.as_str()).to_string();
    let kind_str = sec
        .attr_str("type")
        .or_else(|| sec.attr_str("kind"))
        .ok_or_else(|| format!("nó \"{id}\" sem atributo type"))?;
    let kind = NodeKind::parse(kind_str).ok_or_else(|| {
        format!(
            "kind de nó inválido \"{kind_str}\" no nó \"{id}\" (válidos: node3d, mesh_instance, ... ou Node3D, MeshInstance3D, ...)"
        )
    })?;
    let parent = match sec.attr_str("parent") {
        Some(".") | Some("") | None => None,
        Some(p) => Some(p.to_string()),
    };
    let owner = sec.attr_str("owner").map(|s| s.to_string());
    let groups = match sec.attr("groups") {
        None => Vec::new(),
        Some(Variant::Array(items)) => {
            let mut out = Vec::new();
            for item in items {
                let Variant::String(s) = item else {
                    return Err(format!(
                        "groups do nó \"{id}\" espera strings, veio {}",
                        item.type_name()
                    ));
                };
                out.push(s.clone());
            }
            out
        }
        Some(Variant::PackedStringArray(items)) => items.clone(),
        Some(Variant::String(s)) => vec![s.clone()],
        Some(outro) => {
            return Err(format!(
                "groups do nó \"{id}\" inválido ({})",
                outro.type_name()
            ))
        }
    };
    let unique_name_in_owner = match sec.attr("unique_name_in_owner") {
        None => false,
        Some(Variant::Bool(b)) => *b,
        Some(outro) => {
            return Err(format!(
                "unique_name_in_owner do nó \"{id}\" deve ser bool, veio {}",
                outro.type_name()
            ))
        }
    };
    let instance = match sec.attr("instance") {
        None => None,
        Some(Variant::Nil) => None,
        Some(Variant::String(s)) | Some(Variant::NodePath(s)) => Some(if s.starts_with("uid://") {
            s.clone()
        } else {
            from_res_path(s)
        }),
        Some(Variant::ExtResource(ext_id)) => {
            let ext = cena.ext_resource(ext_id).ok_or_else(|| {
                format!("instance do nó \"{id}\" referencia ExtResource(\"{ext_id}\") inexistente")
            })?;
            let Some(p) = &ext.path else {
                return Err(format!(
                    "ExtResource(\"{ext_id}\") da instância de \"{id}\" sem path"
                ));
            };
            Some(from_res_path(p))
        }
        Some(outro) => {
            return Err(format!(
                "instance do nó \"{id}\" inválido ({})",
                outro.type_name()
            ))
        }
    };
    let mut node = Node::new(id.clone(), name, kind);
    node.parent = parent;
    node.owner = owner;
    node.groups = groups;
    node.unique_name_in_owner = unique_name_in_owner;
    node.instance = instance;

    let resolve_path = |v: &Variant, field: &str| -> Result<Option<String>, String> {
        match v {
            Variant::Nil => Ok(None),
            Variant::String(s) | Variant::NodePath(s) => Ok(Some(from_res_path(s))),
            Variant::ExtResource(ext_id) => {
                let ext = cena.ext_resource(ext_id).ok_or_else(|| {
                    format!(
                        "{field} do nó \"{id}\" referencia ExtResource(\"{ext_id}\") inexistente"
                    )
                })?;
                let Some(p) = &ext.path else {
                    return Err(format!(
                        "ExtResource(\"{ext_id}\") de {field} no nó \"{id}\" sem path"
                    ));
                };
                Ok(Some(from_res_path(p)))
            }
            Variant::SubResource(sub_id) => {
                if cena.sub_resource(sub_id).is_none() {
                    return Err(format!(
                        "{field} do nó \"{id}\" referencia SubResource(\"{sub_id}\") inexistente"
                    ));
                }
                Ok(Some(format!("sub://{sub_id}")))
            }
            outro => Err(format!(
                "{field} do nó \"{id}\" deve ser caminho/ExtResource/SubResource, veio {}",
                outro.type_name()
            )),
        }
    };

    for prop in &sec.properties {
        match prop.name.as_str() {
            "transform" => match &prop.value {
                Variant::Transform3D(t) => {
                    let (translation, rotation, scale) = t.to_trs();
                    node.transform = Transform {
                        translation,
                        rotation,
                        scale,
                    };
                }
                outro => {
                    return Err(format!(
                        "transform do nó \"{id}\" deve ser Transform3D, veio {}",
                        outro.type_name()
                    ))
                }
            },
            "visible" => match &prop.value {
                Variant::Bool(b) => node.visible = *b,
                outro => {
                    return Err(format!(
                        "visible do nó \"{id}\" deve ser bool, veio {}",
                        outro.type_name()
                    ))
                }
            },
            "mesh" => node.mesh = resolve_path(&prop.value, "mesh")?,
            "material" => node.material = resolve_path(&prop.value, "material")?,
            "script" => node.script = resolve_path(&prop.value, "script")?,
            "primitive" => {
                node.primitive = Some(primitive_from_variant(&prop.value, &id)?);
            }
            "camera" => {
                node.camera = Some(camera_from_variant(&prop.value, &id)?);
            }
            "light" => {
                node.light = Some(light_from_variant(&prop.value, &id)?);
            }
            "collision" => {
                node.collision = Some(collision_from_variant(&prop.value, &id)?);
            }
            "body" => {
                node.body = Some(body_from_variant(&prop.value, &id)?);
            }
            "node_paths" => match &prop.value {
                Variant::PackedStringArray(items) => node.node_paths = items.clone(),
                Variant::Array(items) => {
                    let mut out = Vec::new();
                    for item in items {
                        match item {
                            Variant::String(s) | Variant::NodePath(s) => out.push(s.clone()),
                            outro => {
                                return Err(format!(
                                    "node_paths do nó \"{id}\" espera strings, veio {}",
                                    outro.type_name()
                                ))
                            }
                        }
                    }
                    node.node_paths = out;
                }
                Variant::String(s) | Variant::NodePath(s) => node.node_paths = vec![s.clone()],
                Variant::Nil => node.node_paths.clear(),
                outro => {
                    return Err(format!(
                        "node_paths do nó \"{id}\" inválido ({})",
                        outro.type_name()
                    ))
                }
            },
            "meta" => node.meta = prop.value.to_json(),
            other => {
                node.extra_properties
                    .insert(other.to_string(), prop.value.clone());
            }
        }
    }
    Ok(node)
}

fn fv(x: f32) -> Variant {
    Variant::Float(super::variant::f64_from_f32(x))
}

fn dict(pairs: Vec<(&str, Variant)>) -> Variant {
    let mut map = BTreeMap::new();
    for (k, v) in pairs {
        map.insert(k.to_string(), v);
    }
    Variant::Dictionary(map)
}

fn get_f32(d: &BTreeMap<String, Variant>, key: &str, ctx: &str) -> Result<f32, String> {
    d.get(key)
        .ok_or_else(|| format!("{ctx}: campo {key:?} ausente"))
        .and_then(|v| {
            v.as_f32()
                .ok_or_else(|| format!("{ctx}: campo {key:?} deve ser numérico"))
        })
}

fn opt_f32(d: &BTreeMap<String, Variant>, key: &str, ctx: &str) -> Result<Option<f32>, String> {
    match d.get(key) {
        None | Some(Variant::Nil) => Ok(None),
        Some(v) => v
            .as_f32()
            .map(Some)
            .ok_or_else(|| format!("{ctx}: campo {key:?} deve ser numérico")),
    }
}

fn get_bool(d: &BTreeMap<String, Variant>, key: &str, default: bool) -> bool {
    d.get(key).and_then(Variant::as_bool).unwrap_or(default)
}

fn get_vec3(v: &Variant, ctx: &str) -> Result<[f32; 3], String> {
    match v {
        Variant::Vector3(a) => Ok(*a),
        Variant::Color(a) | Variant::Vector4(a) => Ok([a[0], a[1], a[2]]),
        Variant::Array(items) if items.len() >= 3 => {
            let mut out = [0.0f32; 3];
            for (i, item) in items.iter().take(3).enumerate() {
                out[i] = item
                    .as_f32()
                    .ok_or_else(|| format!("{ctx}: item {i} deve ser numérico"))?;
            }
            Ok(out)
        }
        outro => Err(format!(
            "{ctx}: espera Vector3/Color, veio {}",
            outro.type_name()
        )),
    }
}

fn get_vec2(v: &Variant, ctx: &str) -> Result<[f32; 2], String> {
    match v {
        Variant::Vector2(a) => Ok(*a),
        Variant::Array(items) if items.len() >= 2 => {
            let mut out = [0.0f32; 2];
            for (i, item) in items.iter().take(2).enumerate() {
                out[i] = item
                    .as_f32()
                    .ok_or_else(|| format!("{ctx}: item {i} deve ser numérico"))?;
            }
            Ok(out)
        }
        outro => Err(format!("{ctx}: espera Vector2, veio {}", outro.type_name())),
    }
}

fn expect_dict<'a>(v: &'a Variant, ctx: &str) -> Result<&'a BTreeMap<String, Variant>, String> {
    v.as_dict()
        .ok_or_else(|| format!("{ctx}: espera Dictionary, veio {}", v.type_name()))
}

fn primitive_to_variant(p: &PrimitiveDef) -> Variant {
    match p {
        PrimitiveDef::Box { size } => dict(vec![
            ("type", Variant::String("box".into())),
            ("size", Variant::Vector3(*size)),
        ]),
        PrimitiveDef::Sphere { radius } => dict(vec![
            ("type", Variant::String("sphere".into())),
            ("radius", fv(*radius)),
        ]),
        PrimitiveDef::Plane { size } => dict(vec![
            ("type", Variant::String("plane".into())),
            ("size", Variant::Vector2(*size)),
        ]),
        PrimitiveDef::Capsule { radius, height } => dict(vec![
            ("type", Variant::String("capsule".into())),
            ("radius", fv(*radius)),
            ("height", fv(*height)),
        ]),
    }
}

fn primitive_from_variant(v: &Variant, id: &str) -> Result<PrimitiveDef, String> {
    let ctx = format!("primitive do nó \"{id}\"");
    let d = expect_dict(v, &ctx)?;
    let tipo = d
        .get("type")
        .and_then(Variant::as_str)
        .ok_or_else(|| format!("{ctx}: campo \"type\" ausente"))?;
    match tipo {
        "box" | "BoxMesh" | "box_mesh" => {
            let size = match d.get("size") {
                Some(v) => get_vec3(v, &ctx)?,
                None => default_size3(),
            };
            Ok(PrimitiveDef::Box { size })
        }
        "sphere" | "SphereMesh" | "sphere_mesh" => Ok(PrimitiveDef::Sphere {
            radius: opt_f32(d, "radius", &ctx)?.unwrap_or_else(default_radius),
        }),
        "plane" | "PlaneMesh" | "plane_mesh" => {
            let size = match d.get("size") {
                Some(v) => get_vec2(v, &ctx)?,
                None => default_plane_size(),
            };
            Ok(PrimitiveDef::Plane { size })
        }
        "capsule" | "CapsuleMesh" | "capsule_mesh" => Ok(PrimitiveDef::Capsule {
            radius: opt_f32(d, "radius", &ctx)?.unwrap_or_else(default_radius),
            height: opt_f32(d, "height", &ctx)?.unwrap_or_else(default_capsule_height),
        }),
        outro => Err(format!("{ctx}: tipo desconhecido {outro:?}")),
    }
}

fn camera_to_variant(c: &CameraDef) -> Variant {
    dict(vec![
        ("active", Variant::Bool(c.active)),
        ("far", fv(c.far)),
        ("fov", fv(c.fov)),
        ("near", fv(c.near)),
        ("projection", Variant::String(c.projection.clone())),
        ("size", fv(c.size)),
    ])
}

fn camera_from_variant(v: &Variant, id: &str) -> Result<CameraDef, String> {
    let ctx = format!("camera do nó \"{id}\"");
    let d = expect_dict(v, &ctx)?;
    let mut c = CameraDef::default();
    if d.contains_key("fov") {
        c.fov = get_f32(d, "fov", &ctx)?;
    }
    if d.contains_key("near") {
        c.near = get_f32(d, "near", &ctx)?;
    }
    if d.contains_key("far") {
        c.far = get_f32(d, "far", &ctx)?;
    }
    if let Some(v) = d.get("active").or_else(|| d.get("current")) {
        c.active = v
            .as_bool()
            .ok_or_else(|| format!("{ctx}: active deve ser bool"))?;
    }
    if let Some(v) = d.get("projection") {
        c.projection = v
            .as_str()
            .ok_or_else(|| format!("{ctx}: projection deve ser string"))?
            .to_string();
    }
    if d.contains_key("size") {
        c.size = get_f32(d, "size", &ctx)?;
    }
    Ok(c)
}

fn light_to_variant(l: &LightDef) -> Variant {
    let mut pairs = vec![
        ("angle", fv(l.angle)),
        (
            "color",
            Variant::Color([l.color[0], l.color[1], l.color[2], 1.0]),
        ),
        ("energy", fv(l.energy)),
        ("range", fv(l.range)),
        ("shadow_enabled", Variant::Bool(l.shadow_enabled)),
    ];
    if let Some(a) = l.attenuation {
        pairs.push(("attenuation", fv(a)));
    }
    if let Some(a) = l.spot_angle_attenuation {
        pairs.push(("spot_angle_attenuation", fv(a)));
    }
    dict(pairs)
}

fn light_from_variant(v: &Variant, id: &str) -> Result<LightDef, String> {
    let ctx = format!("light do nó \"{id}\"");
    let d = expect_dict(v, &ctx)?;
    let mut l = LightDef::default();
    if let Some(v) = d.get("color") {
        l.color = get_vec3(v, &ctx)?;
    }
    if d.contains_key("energy") {
        l.energy = get_f32(d, "energy", &ctx)?;
    }
    if d.contains_key("range") {
        l.range = get_f32(d, "range", &ctx)?;
    }
    if d.contains_key("angle") {
        l.angle = get_f32(d, "angle", &ctx)?;
    } else if d.contains_key("spot_angle") {
        l.angle = get_f32(d, "spot_angle", &ctx)?;
    }
    l.shadow_enabled = get_bool(d, "shadow_enabled", false);
    l.attenuation = opt_f32(d, "attenuation", &ctx)?;
    l.spot_angle_attenuation = opt_f32(d, "spot_angle_attenuation", &ctx)?;
    Ok(l)
}

fn collision_to_variant(c: &CollisionDef) -> Variant {
    let mut pairs = vec![
        ("shape", Variant::String(c.shape.as_str().into())),
        ("trigger", Variant::Bool(c.trigger)),
    ];
    if let Some(s) = c.size {
        pairs.push(("size", Variant::Vector3(s)));
    }
    if let Some(r) = c.radius {
        pairs.push(("radius", fv(r)));
    }
    if let Some(h) = c.height {
        pairs.push(("height", fv(h)));
    }
    dict(pairs)
}

fn collision_from_variant(v: &Variant, id: &str) -> Result<CollisionDef, String> {
    let ctx = format!("collision do nó \"{id}\"");
    let d = expect_dict(v, &ctx)?;
    let mut c = CollisionDef::default();
    if let Some(v) = d.get("shape") {
        let s = v
            .as_str()
            .ok_or_else(|| format!("{ctx}: shape deve ser string"))?;
        c.shape = CollisionShape::parse(s).ok_or_else(|| format!("{ctx}: shape inválido {s:?}"))?;
    }
    if let Some(v) = d.get("size") {
        c.size = if v.is_nil() {
            None
        } else {
            Some(get_vec3(v, &ctx)?)
        };
    }
    c.radius = opt_f32(d, "radius", &ctx)?;
    c.height = opt_f32(d, "height", &ctx)?;
    c.trigger = get_bool(d, "trigger", false);
    Ok(c)
}

fn body_to_variant(b: &BodyDef) -> Variant {
    let mut pairs = vec![
        ("jump", fv(b.jump)),
        ("mass", fv(b.mass)),
        ("run", fv(b.run)),
        ("speed", fv(b.speed)),
    ];
    if let Some(g) = b.gravity {
        pairs.push(("gravity", fv(g)));
    }
    dict(pairs)
}

fn body_from_variant(v: &Variant, id: &str) -> Result<BodyDef, String> {
    let ctx = format!("body do nó \"{id}\"");
    let d = expect_dict(v, &ctx)?;
    let mut b = BodyDef::default();
    if d.contains_key("mass") {
        b.mass = get_f32(d, "mass", &ctx)?;
    }
    if d.contains_key("speed") {
        b.speed = get_f32(d, "speed", &ctx)?;
    }
    if d.contains_key("run") {
        b.run = get_f32(d, "run", &ctx)?;
    }
    if d.contains_key("jump") {
        b.jump = get_f32(d, "jump", &ctx)?;
    }
    b.gravity = opt_f32(d, "gravity", &ctx)?;
    Ok(b)
}

fn validate_node_blocks(n: &Node) -> Result<(), String> {
    let id = &n.id;
    if let Some(p) = &n.primitive {
        let ok = match p {
            PrimitiveDef::Box { size } => size.iter().all(|v| v.is_finite() && *v > 0.0),
            PrimitiveDef::Sphere { radius } => radius.is_finite() && *radius > 0.0,
            PrimitiveDef::Plane { size } => size.iter().all(|v| v.is_finite() && *v > 0.0),
            PrimitiveDef::Capsule { radius, height } => {
                radius.is_finite() && *radius > 0.0 && height.is_finite() && *height > 0.0
            }
        };
        if !ok {
            return Err(format!("primitive inválido no nó \"{id}\""));
        }
    }
    if let Some(c) = &n.camera {
        if !c.fov.is_finite() || c.fov <= 0.0 || c.fov >= 180.0 {
            return Err(format!("fov inválido no nó \"{id}\""));
        }
        if !c.near.is_finite() || !c.far.is_finite() || c.near <= 0.0 || c.far <= c.near {
            return Err(format!("near/far inválidos no nó \"{id}\""));
        }
        if !matches!(
            c.projection.as_str(),
            "perspective" | "orthogonal" | "frustum"
        ) {
            return Err(format!(
                "projection inválida no nó \"{id}\": {:?}",
                c.projection
            ));
        }
        if !c.size.is_finite() || c.size <= 0.0 {
            return Err(format!("size inválido no nó \"{id}\""));
        }
    }
    if let Some(l) = &n.light {
        if !l.color.iter().all(|v| v.is_finite())
            || !l.energy.is_finite()
            || !l.range.is_finite()
            || !l.angle.is_finite()
            || l.energy < 0.0
            || l.range <= 0.0
            || l.attenuation.is_some_and(|v| !v.is_finite())
            || l.spot_angle_attenuation.is_some_and(|v| !v.is_finite())
        {
            return Err(format!("luz inválida no nó \"{id}\""));
        }
    }
    if let Some(col) = &n.collision {
        let opcionais_ok = || {
            col.size
                .is_none_or(|s| s.iter().all(|v| v.is_finite() && *v > 0.0))
                && col.radius.is_none_or(|r| r.is_finite() && r > 0.0)
                && col.height.is_none_or(|h| h.is_finite() && h > 0.0)
        };
        let ok = match col.shape {
            CollisionShape::Box => col
                .size
                .unwrap_or([1.0, 1.0, 1.0])
                .iter()
                .all(|v| v.is_finite() && *v > 0.0),
            CollisionShape::Sphere => {
                col.radius.unwrap_or(0.5).is_finite() && col.radius.unwrap_or(0.5) > 0.0
            }
            CollisionShape::Capsule | CollisionShape::Cylinder => {
                let r = col.radius_value();
                let h = col.height_value();
                r.is_finite() && r > 0.0 && h.is_finite() && h > 0.0
            }
            CollisionShape::WorldBoundary
            | CollisionShape::ConvexPolygon
            | CollisionShape::ConcavePolygon
            | CollisionShape::Unknown => opcionais_ok(),
        };
        if !ok {
            return Err(format!("collision inválida no nó \"{id}\""));
        }
        if col
            .size
            .is_some_and(|s| s.iter().any(|v| !v.is_finite() || *v <= 0.0))
            || col.radius.is_some_and(|r| !r.is_finite() || r <= 0.0)
            || col.height.is_some_and(|h| !h.is_finite() || h <= 0.0)
        {
            return Err(format!("collision inválida no nó \"{id}\""));
        }
    }
    if let Some(b) = &n.body {
        if !b.mass.is_finite() || b.mass <= 0.0 {
            return Err(format!("massa inválida no nó \"{id}\""));
        }
        if !b.speed.is_finite() || b.speed < 0.0 || !b.run.is_finite() || b.run < 0.0 {
            return Err(format!("velocidade inválida no nó \"{id}\""));
        }
        if !b.jump.is_finite() || b.jump < 0.0 {
            return Err(format!("pulo inválido no nó \"{id}\""));
        }
        if b.gravity.is_some_and(|g| !g.is_finite()) {
            return Err(format!("gravidade inválida no nó \"{id}\""));
        }
    }
    for (name, path) in [
        ("mesh", &n.mesh),
        ("material", &n.material),
        ("script", &n.script),
    ] {
        if path.as_deref().is_some_and(|p| p.trim().is_empty()) {
            return Err(format!("{name} vazio no nó \"{id}\""));
        }
    }
    Ok(())
}

/// Lê uma cena do disco (atalho de módulo).
pub fn load(path: &Path) -> Result<Cena, String> {
    Cena::load(path)
}

/// Grava uma cena no disco.
pub fn save(cena: &Cena, path: &Path) -> Result<(), String> {
    cena.save(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cena_exemplo() -> Cena {
        let mut c = Cena::new("mundo");
        c.root = Some("mundo".into());
        c.meta = serde_json::json!({"origem": "teste"});
        c.ext_resources.push(ExtResource::new(
            "mat_parede",
            "Material",
            Some("materiais/parede.tmat".into()),
            Some(Uid::from_seed("material", "parede")),
        ));
        let mut sub = SubResource::new("Box_1", "BoxMesh");
        sub.set("size", Variant::Vector3([1.0, 1.0, 1.0]));
        c.sub_resources.push(sub);
        let mut mundo = Node::new("mundo", "Mundo", NodeKind::Node3d).with_groups(["level"]);
        mundo.unique_name_in_owner = true;
        let mut caixa = Node::new("caixa", "Caixa", NodeKind::MeshInstance).with_parent("mundo");
        caixa.material = Some("materiais/parede.tmat".into());
        caixa.owner = Some("mundo".into());
        caixa.primitive = Some(PrimitiveDef::Box {
            size: [1.0, 2.0, 3.0],
        });
        caixa.extra_properties.insert(
            "custom".into(),
            Variant::Dictionary(BTreeMap::from([("a".into(), Variant::Int(1))])),
        );
        c.nodes.push(mundo);
        c.nodes.push(caixa);
        c
    }

    #[test]
    fn texto_tcena_roundtrip_ext_sub_props_extras() {
        let cena = cena_exemplo();
        let text = cena.to_text().unwrap();
        assert!(text.starts_with("[tcena format=2 uid=\"uid://"));
        assert!(text.contains("[ext_resource type=\"Material\" path=\"res://materiais/parede.tmat\" id=\"mat_parede\""));
        assert!(text.contains("[sub_resource type=\"BoxMesh\" id=\"Box_1\"]"));
        assert!(text.contains("type=\"Node3D\"") || text.contains("type=\"MeshInstance3D\""));
        assert!(text.contains("material = ExtResource(\"mat_parede\")"));
        assert!(text.contains("custom = {\"a\": 1}"));
        let back = Cena::from_text(&text).unwrap();
        assert_eq!(back.name, cena.name);
        assert_eq!(back.uid, cena.uid);
        assert_eq!(back.root, cena.root);
        assert_eq!(back.meta, cena.meta);
        assert_eq!(back.nodes.len(), 2);
        assert_eq!(back.nodes[0].groups, vec!["level".to_string()]);
        assert!(back.nodes[0].unique_name_in_owner);
        assert_eq!(back.nodes[1].parent.as_deref(), Some("mundo"));
        assert_eq!(back.nodes[1].owner.as_deref(), Some("mundo"));
        assert_eq!(
            back.nodes[1].material.as_deref(),
            Some("materiais/parede.tmat")
        );
        assert_eq!(
            back.nodes[1].extra_properties,
            cena.nodes[1].extra_properties
        );
        assert_eq!(back.sub_resources, cena.sub_resources);
        assert!(back.ext_resources.iter().any(|e| e.id == "mat_parede"));
        assert_eq!(back.to_text().unwrap(), text);
    }

    #[test]
    fn node_kind_aceita_nomes_godot() {
        for (s, k) in [
            ("Node3D", NodeKind::Node3d),
            ("MeshInstance3D", NodeKind::MeshInstance),
            ("Camera3D", NodeKind::Camera),
            ("DirectionalLight3D", NodeKind::DirectionalLight),
            ("OmniLight3D", NodeKind::OmniLight),
            ("SpotLight3D", NodeKind::SpotLight),
            ("StaticBody3D", NodeKind::StaticBody),
            ("CharacterBody3D", NodeKind::CharacterBody),
            ("RigidBody3D", NodeKind::RigidBody),
            ("Area3D", NodeKind::Area),
            ("CollisionShape3D", NodeKind::CollisionShape),
            ("Environment", NodeKind::Environment),
            ("Marker3D", NodeKind::Marker),
            ("Script", NodeKind::Script),
            ("mesh_instance", NodeKind::MeshInstance),
        ] {
            assert_eq!(NodeKind::parse(s), Some(k), "{s}");
        }
        assert_eq!(NodeKind::MeshInstance.godot_name(), "MeshInstance3D");
    }

    #[test]
    fn tipos_dificil_ida_e_volta() {
        let mut c = Cena::new("tipos");
        let mut n = Node::new("n", "N", NodeKind::CharacterBody);
        n.camera = Some(CameraDef {
            fov: 63.5,
            near: 0.1,
            far: 500.0,
            active: false,
            projection: "orthogonal".into(),
            size: 4.5,
        });
        n.light = Some(LightDef {
            color: [1.0, 0.95, 0.8],
            energy: 1.2,
            range: 10.0,
            angle: 32.0,
            shadow_enabled: true,
            attenuation: Some(1.0),
            spot_angle_attenuation: Some(0.5),
        });
        n.collision = Some(CollisionDef {
            shape: CollisionShape::Cylinder,
            size: Some([1.0, 2.0, 3.0]),
            radius: Some(0.25),
            height: Some(1.5),
            trigger: true,
        });
        n.body = Some(BodyDef {
            mass: 2.0,
            speed: 6.0,
            run: 9.0,
            jump: 5.0,
            gravity: Some(3.2),
        });
        n.primitive = Some(PrimitiveDef::Capsule {
            radius: 0.3,
            height: 1.2,
        });
        n.node_paths = vec!["Pai/Filho".into()];
        c.nodes.push(n);
        let text = c.to_text().unwrap();
        let back = Cena::from_text(&text).unwrap();
        let a = &c.nodes[0];
        let b = &back.nodes[0];
        assert_eq!(a.camera, b.camera);
        assert_eq!(a.light, b.light);
        assert_eq!(a.collision, b.collision);
        assert_eq!(a.body, b.body);
        assert_eq!(a.primitive, b.primitive);
        assert_eq!(a.node_paths, b.node_paths);
    }

    #[test]
    fn tcena_de_cidade_e_recusada_com_erro_claro() {
        let film = r#"{"format":"techne.tcena","version":1,"name":"cidade","nodes":[]}"#;
        let err = Cena::from_json(film).unwrap_err();
        assert!(err.contains("cidade") && err.contains("tcidade"), "{err}");
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("cidade.tcena");
        std::fs::write(&p, film).unwrap();
        let err = Cena::load(&p).unwrap_err();
        assert!(err.contains("cidade") && err.contains("tcidade"), "{err}");
        assert!(err.contains("cidade.tcena"), "{err}");
    }

    #[test]
    fn instance_expande_subcena_e_sem_instance_e_clone() {
        let d = tempfile::tempdir().unwrap();
        let mut sub = Cena::new("sub");
        let mut rock = Node::new("pedra", "Pedra", NodeKind::MeshInstance);
        rock.primitive = Some(PrimitiveDef::Sphere { radius: 1.0 });
        sub.nodes.push(rock);
        sub.save(&d.path().join("sub.tcena")).unwrap();

        let mut main = Cena::new("main");
        main.nodes
            .push(Node::new("mundo", "Mundo", NodeKind::Node3d));
        let mut inst = Node::new("grupo", "Grupo", NodeKind::Node3d).with_parent("mundo");
        inst.instance = Some("sub.tcena".into());
        main.nodes.push(inst);
        let expanded = main.instantiate_in(d.path()).unwrap();
        assert_eq!(expanded.nodes.len(), 3);
        assert!(expanded.node("grupo").unwrap().instance.is_none());
        let child = expanded
            .nodes
            .iter()
            .find(|n| n.id == "grupo_pedra")
            .unwrap();
        assert_eq!(child.parent.as_deref(), Some("grupo"));
        expanded.validate().unwrap();
        // sem instância é clone válido
        let plain = Cena::new("plain");
        assert_eq!(plain.instantiate_in(d.path()).unwrap(), plain);
    }

    #[test]
    fn json_legado_e_formato_invalido() {
        let minimo = r#"{"format":"anima.cena","version":1,"name":"m","nodes":[{"id":"n0","name":"Main","kind":"node3d"}]}"#;
        let c = Cena::from_json(minimo).unwrap();
        assert_eq!(c.version, 2);
        assert_eq!(c.nodes[0].kind, NodeKind::Node3d);
        assert!(c.ext_resources.is_empty());
        assert!(Cena::from_json(r#"{"format":"outro","version":1,"nodes":[]}"#).is_err());
    }
}
