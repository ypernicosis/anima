//! Cenas nativas da engine 3D (`.tcena`, `format: "anima.cena"`).
//!
//! Uma cena é uma lista plana de nós com hierarquia por `parent`, no espírito
//! do Godot: `node3d`, `mesh_instance`, `camera`, luzes, corpos físicos,
//! `area`, `collision_shape`, `environment`, `marker` e `script`. Cada nó traz
//! só os blocos que usa; os demais ficam `null`. `meta` é JSON livre para
//! preservar dados de origem (por exemplo, o que veio do Godot).

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::project::safe_relative;
use crate::math::{v3, M4};

pub const FORMAT: &str = "anima.cena";
pub const VERSION: u32 = 1;

fn default_format() -> String {
    FORMAT.to_string()
}
fn default_version() -> u32 {
    VERSION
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

    pub fn parse(s: &str) -> Option<NodeKind> {
        NodeKind::ALL.iter().copied().find(|k| k.as_str() == s)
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

impl Serialize for NodeKind {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for NodeKind {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        NodeKind::parse(&s).ok_or_else(|| {
            D::Error::custom(format!(
                "kind de nó inválido \"{s}\" (válidos: node3d, mesh_instance, camera, directional_light, \
                 omni_light, spot_light, static_body, character_body, rigid_body, area, collision_shape, \
                 environment, marker, script)"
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
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PrimitiveDef {
    Box { size: [f32; 3] },
    Sphere { radius: f32 },
    Plane { size: [f32; 2] },
    Capsule { radius: f32, height: f32 },
}

impl<'de> Deserialize<'de> for PrimitiveDef {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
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
///
/// Os nomes em JSON (`snake_case`) coincidem com os da ponte Godot:
/// `box`, `sphere`, `capsule`, `cylinder`, `world_boundary`,
/// `convex_polygon`, `concave_polygon` e `unknown`. Na física própria do
/// motor, `cylinder` é aproximada por cápsula e as formas restantes por uma
/// caixa; o tipo original do sub-recurso Godot fica em `meta.godot`.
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
    /// Tamanho da caixa (default `[1, 1, 1]`).
    pub fn box_size(&self) -> [f32; 3] {
        self.size.unwrap_or([1.0, 1.0, 1.0])
    }

    /// Raio de esfera/cápsula (default `0.5`).
    pub fn radius_value(&self) -> f32 {
        self.radius.unwrap_or(0.5)
    }

    /// Altura total da cápsula (default `1.8`).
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

/// Um nó da cena. Os campos anuláveis são `null` quando não se aplicam.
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
}

/// Documento `.tcena` (`anima.cena`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cena {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default = "default_meta")]
    pub meta: Value,
}

impl Default for Cena {
    fn default() -> Self {
        Cena {
            format: default_format(),
            version: default_version(),
            name: String::new(),
            nodes: Vec::new(),
            meta: default_meta(),
        }
    }
}

impl Cena {
    /// Cena vazia com nome.
    pub fn new(name: impl Into<String>) -> Cena {
        Cena {
            name: name.into(),
            ..Cena::default()
        }
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    /// Valida ids, hierarquia, kinds e parâmetros numéricos.
    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!(
                "formato inválido: esperado \"{FORMAT}\", veio \"{}\"",
                self.format
            ));
        }
        if self.version != VERSION {
            return Err(format!(
                "versão de cena não suportada: {} (esperado {VERSION})",
                self.version
            ));
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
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
                    if safe_relative(rel).is_none() {
                        return Err(format!(
                            "caminho {campo} inseguro no nó \"{}\" (use relativo seguro): {rel:?}",
                            n.id
                        ));
                    }
                }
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

    /// Lê e valida uma cena do disco.
    pub fn load(path: &Path) -> Result<Cena, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler a cena {}: {e}", path.display()))?;
        let cena: Cena = serde_json::from_str(&text)
            .map_err(|e| format!("cena inválida em {}: {e}", path.display()))?;
        cena.validate()?;
        Ok(cena)
    }

    pub fn from_json(text: &str) -> Result<Cena, String> {
        let cena: Cena = serde_json::from_str(text).map_err(|e| format!("cena inválida: {e}"))?;
        cena.validate()?;
        Ok(cena)
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
        }
        let text = self.to_json_pretty()?;
        std::fs::write(path, text)
            .map_err(|e| format!("não consegui gravar {}: {e}", path.display()))
    }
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
