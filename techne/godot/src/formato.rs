//! Formatos nativos do Anima lidos/escritos pela ponte.
//!
//! O JSON é exatamente o contrato combinado com o motor:
//! - projeto `.tanima`: `format: "anima.projeto"`, `version: 1`
//! - cena `.tcena`: `format: "anima.cena"`, `version: 1`
//! - material `.tmat`: `format: "anima.material"`, `version: 1`
//!
//! Tudo que é específico do Godot (tipo original, propriedades brutas,
//! `ExtResource`/`SubResource`, conexões) fica em `meta.godot`.

use crate::projeto_godot::ProjetoGodot;
use crate::transform::QUATERNION_IDENTIDADE;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const FORMATO_PROJETO: &str = "anima.projeto";
pub const FORMATO_CENA: &str = "anima.cena";
pub const FORMATO_MATERIAL: &str = "anima.material";
pub const VERSAO: u32 = 1;

fn formato_projeto() -> String {
    FORMATO_PROJETO.to_string()
}

fn formato_cena() -> String {
    FORMATO_CENA.to_string()
}

fn formato_material() -> String {
    FORMATO_MATERIAL.to_string()
}

fn versao() -> u32 {
    VERSAO
}

fn assets_dir_padrao() -> String {
    "assets".to_string()
}

fn verdadeiro() -> bool {
    true
}

fn rotacao_identidade() -> [f32; 4] {
    QUATERNION_IDENTIDADE
}

fn escala_um() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn kind_padrao() -> String {
    "node3d".to_string()
}

// ---------------------------------------------------------------------------
// Projeto .tanima
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PhysicsAnima {
    pub gravity: f32,
}

impl Default for PhysicsAnima {
    fn default() -> Self {
        PhysicsAnima { gravity: 9.8 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ProjetoAnima {
    #[serde(default = "formato_projeto")]
    pub format: String,
    #[serde(default = "versao")]
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub main_scene: String,
    #[serde(default)]
    pub scenes: Vec<String>,
    #[serde(default = "assets_dir_padrao")]
    pub assets_dir: String,
    #[serde(default)]
    pub physics: PhysicsAnima,
    #[serde(default)]
    pub meta: Map<String, Value>,
}

impl Default for ProjetoAnima {
    fn default() -> Self {
        ProjetoAnima {
            format: FORMATO_PROJETO.to_string(),
            version: VERSAO,
            name: String::new(),
            main_scene: String::new(),
            scenes: Vec::new(),
            assets_dir: assets_dir_padrao(),
            physics: PhysicsAnima::default(),
            meta: Map::new(),
        }
    }
}

impl ProjetoAnima {
    pub fn novo(name: impl Into<String>, main_scene: impl Into<String>) -> Self {
        ProjetoAnima {
            name: name.into(),
            main_scene: main_scene.into(),
            ..ProjetoAnima::default()
        }
    }

    /// Confere `format`/`version`; erro claro se o arquivo não é um `.tanima` v1.
    pub fn validar(&self) -> Result<(), String> {
        if self.format != FORMATO_PROJETO {
            return Err(format!(
                "formato inesperado {:?} (esperava {FORMATO_PROJETO:?})",
                self.format
            ));
        }
        if self.version != VERSAO {
            return Err(format!(
                "versão {} não suportada (esperava {VERSAO})",
                self.version
            ));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Cena .tcena
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TransformAnima {
    #[serde(default)]
    pub translation: [f32; 3],
    #[serde(default = "rotacao_identidade")]
    pub rotation: [f32; 4],
    #[serde(default = "escala_um")]
    pub scale: [f32; 3],
}

impl Default for TransformAnima {
    fn default() -> Self {
        TransformAnima {
            translation: [0.0, 0.0, 0.0],
            rotation: QUATERNION_IDENTIDADE,
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl TransformAnima {
    pub fn identidade(&self) -> bool {
        self.translation == [0.0, 0.0, 0.0]
            && self.rotation == QUATERNION_IDENTIDADE
            && self.scale == [1.0, 1.0, 1.0]
    }
}

/// Malha primitiva embutida (`BoxMesh`, `SphereMesh`, ...), com as
/// propriedades brutas do Godot (ex.: `"size": "Vector3(1, 2, 3)"`).
///
/// Também aceita na desserialização a forma nativa do `motor` em `.tcena`
/// (`{"type": "box", "size": [x, y, z]}`, `plane`, `sphere`, `capsule`),
/// traduzindo-a para o tipo `*Mesh` e as propriedades de texto do Godot.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
pub struct PrimitiveAnima {
    #[serde(rename = "type", default)]
    pub tipo: String,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
}

impl<'de> Deserialize<'de> for PrimitiveAnima {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        use serde::de::Error as _;
        let valor = Value::deserialize(deserializer)?;
        let Some(obj) = valor.as_object() else {
            return Err(D::Error::custom("primitive deve ser um objeto JSON"));
        };
        let tipo = obj
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(props) = obj.get("properties").and_then(Value::as_object) {
            let mut properties = BTreeMap::new();
            for (k, v) in props {
                let raw = match v {
                    Value::String(s) => s.clone(),
                    outro => outro.to_string(),
                };
                properties.insert(k.clone(), raw);
            }
            return Ok(PrimitiveAnima { tipo, properties });
        }
        let formato_motor = |v: f32| crate::variant::formatar_f32(v);
        let tamanho = |chave: &str, n: usize, padrao: [f32; 3]| -> Result<Vec<f32>, String> {
            let Some(v) = obj.get(chave) else {
                return Ok(padrao[..n].to_vec());
            };
            let Some(a) = v.as_array() else {
                return Err(format!("\"{chave}\" deve ser uma lista de números"));
            };
            if a.len() < n {
                return Err(format!("\"{chave}\" precisa de {n} números"));
            }
            a[..n]
                .iter()
                .map(|x| {
                    x.as_f64()
                        .map(|f| f as f32)
                        .ok_or_else(|| format!("\"{chave}\" contém valor não numérico"))
                })
                .collect()
        };
        let escalar = |chave: &str, padrao: f32| -> Result<f32, String> {
            match obj.get(chave) {
                None => Ok(padrao),
                Some(v) => v
                    .as_f64()
                    .map(|f| f as f32)
                    .ok_or_else(|| format!("\"{chave}\" deve ser numérico")),
            }
        };
        let mut properties = BTreeMap::new();
        let tipo_godot = match tipo.as_str() {
            "box" => {
                let s = tamanho("size", 3, [1.0, 1.0, 1.0]).map_err(D::Error::custom)?;
                properties.insert(
                    "size".into(),
                    format!(
                        "Vector3({}, {}, {})",
                        formato_motor(s[0]),
                        formato_motor(s[1]),
                        formato_motor(s[2])
                    ),
                );
                "BoxMesh"
            }
            "plane" => {
                let s = tamanho("size", 2, [1.0, 1.0, 1.0]).map_err(D::Error::custom)?;
                properties.insert(
                    "size".into(),
                    format!("Vector2({}, {})", formato_motor(s[0]), formato_motor(s[1])),
                );
                "PlaneMesh"
            }
            "sphere" => {
                let r = escalar("radius", 0.5).map_err(D::Error::custom)?;
                properties.insert("radius".into(), formato_motor(r));
                properties.insert("height".into(), formato_motor(2.0 * r));
                "SphereMesh"
            }
            "capsule" => {
                let r = escalar("radius", 0.5).map_err(D::Error::custom)?;
                let h = escalar("height", 1.8).map_err(D::Error::custom)?;
                properties.insert("radius".into(), formato_motor(r));
                properties.insert("height".into(), formato_motor(h));
                "CapsuleMesh"
            }
            outro => outro,
        };
        Ok(PrimitiveAnima {
            tipo: tipo_godot.to_string(),
            properties,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CameraAnima {
    pub fov: f32,
    pub near: f32,
    pub far: f32,
    /// `current` no Godot; aceita `active` do `.tcena` do `motor`.
    #[serde(alias = "active")]
    pub current: bool,
    /// `"perspective"`, `"orthogonal"` ou `"frustum"`.
    pub projection: String,
    pub size: f32,
}

impl Default for CameraAnima {
    fn default() -> Self {
        CameraAnima {
            fov: 75.0,
            near: 0.05,
            far: 4000.0,
            current: false,
            projection: "perspective".to_string(),
            size: 1.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LightAnima {
    pub color: [f32; 3],
    pub energy: f32,
    pub shadow_enabled: bool,
    /// `omni_range`/`spot_range` (None em luz direcional).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<f32>,
    /// `omni_attenuation`/`spot_attenuation` (None em luz direcional).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attenuation: Option<f32>,
    /// `spot_angle` (só SpotLight3D); aceita `angle` do `.tcena` do `motor`.
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "angle")]
    pub spot_angle: Option<f32>,
    /// `spot_angle_attenuation` (só SpotLight3D).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spot_angle_attenuation: Option<f32>,
}

impl Default for LightAnima {
    fn default() -> Self {
        LightAnima {
            color: [1.0, 1.0, 1.0],
            energy: 1.0,
            shadow_enabled: false,
            range: None,
            attenuation: None,
            spot_angle: None,
            spot_angle_attenuation: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CollisionAnima {
    /// `"box"`, `"sphere"`, `"capsule"`, `"cylinder"`, `"world_boundary"`,
    /// `"convex_polygon"`, `"concave_polygon"` ou `"unknown"`.
    pub shape: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<f32>,
}

impl Default for CollisionAnima {
    fn default() -> Self {
        CollisionAnima {
            shape: "box".to_string(),
            size: None,
            radius: None,
            height: None,
            margin: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct BodyAnima {
    // RigidBody3D
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mass: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gravity_scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze_mode: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_rotation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linear_damp: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angular_damp: Option<f32>,
    // CharacterBody3D
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion_mode: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up_direction: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor_snap_length: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_slides: Option<i64>,
    // Area3D
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitoring: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitorable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gravity: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NoAnima {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "kind_padrao")]
    pub kind: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub transform: TransformAnima,
    #[serde(default = "verdadeiro")]
    pub visible: bool,
    #[serde(default)]
    pub mesh: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub primitive: Option<PrimitiveAnima>,
    #[serde(default)]
    pub script: Option<String>,
    #[serde(default)]
    pub camera: Option<CameraAnima>,
    #[serde(default)]
    pub light: Option<LightAnima>,
    #[serde(default)]
    pub collision: Option<CollisionAnima>,
    #[serde(default)]
    pub body: Option<BodyAnima>,
    #[serde(default)]
    pub meta: Map<String, Value>,
}

impl Default for NoAnima {
    fn default() -> Self {
        NoAnima {
            id: String::new(),
            name: String::new(),
            kind: kind_padrao(),
            parent: None,
            transform: TransformAnima::default(),
            visible: true,
            mesh: None,
            material: None,
            primitive: None,
            script: None,
            camera: None,
            light: None,
            collision: None,
            body: None,
            meta: Map::new(),
        }
    }
}

impl NoAnima {
    pub fn novo(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: impl Into<String>,
        parent: Option<String>,
    ) -> Self {
        NoAnima {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            parent,
            ..NoAnima::default()
        }
    }
}

/// Tipos de nó reconhecidos pela ponte.
pub const KINDS: &[&str] = &[
    "node3d",
    "mesh_instance",
    "camera",
    "directional_light",
    "omni_light",
    "spot_light",
    "static_body",
    "character_body",
    "rigid_body",
    "area",
    "collision_shape",
    "environment",
    "marker",
    "script",
];

/// Tipo Godot padrão de cada `kind` do Anima.
pub fn tipo_godot_do_kind(kind: &str) -> &'static str {
    match kind {
        "node3d" => "Node3D",
        "mesh_instance" => "MeshInstance3D",
        "camera" => "Camera3D",
        "directional_light" => "DirectionalLight3D",
        "omni_light" => "OmniLight3D",
        "spot_light" => "SpotLight3D",
        "static_body" => "StaticBody3D",
        "character_body" => "CharacterBody3D",
        "rigid_body" => "RigidBody3D",
        "area" => "Area3D",
        "collision_shape" => "CollisionShape3D",
        "environment" => "WorldEnvironment",
        "marker" => "Marker3D",
        "script" => "Node",
        _ => "Node3D",
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CenaAnima {
    #[serde(default = "formato_cena")]
    pub format: String,
    #[serde(default = "versao")]
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub nodes: Vec<NoAnima>,
    #[serde(default)]
    pub meta: Map<String, Value>,
}

impl Default for CenaAnima {
    fn default() -> Self {
        CenaAnima {
            format: FORMATO_CENA.to_string(),
            version: VERSAO,
            name: String::new(),
            nodes: Vec::new(),
            meta: Map::new(),
        }
    }
}

impl CenaAnima {
    pub fn nova(name: impl Into<String>) -> Self {
        CenaAnima {
            name: name.into(),
            ..CenaAnima::default()
        }
    }

    pub fn validar(&self) -> Result<(), String> {
        if self.format != FORMATO_CENA {
            return Err(format!(
                "formato inesperado {:?} (esperava {FORMATO_CENA:?})",
                self.format
            ));
        }
        if self.version != VERSAO {
            return Err(format!(
                "versão {} não suportada (esperava {VERSAO})",
                self.version
            ));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Material .tmat
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MaterialAnima {
    #[serde(default = "formato_material")]
    pub format: String,
    #[serde(default = "versao")]
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default = "albedo_branco")]
    pub albedo: [f32; 4],
    #[serde(default)]
    pub albedo_texture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_texture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness_texture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ao_texture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_texture: Option<String>,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "roughness_padrao")]
    pub roughness: f32,
    #[serde(default)]
    pub emission: [f32; 3],
    #[serde(default)]
    pub meta: Map<String, Value>,
}

fn albedo_branco() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

fn roughness_padrao() -> f32 {
    0.8
}

impl Default for MaterialAnima {
    fn default() -> Self {
        MaterialAnima {
            format: FORMATO_MATERIAL.to_string(),
            version: VERSAO,
            name: String::new(),
            albedo: albedo_branco(),
            albedo_texture: None,
            normal_texture: None,
            roughness_texture: None,
            ao_texture: None,
            height_texture: None,
            metallic: 0.0,
            roughness: roughness_padrao(),
            emission: [0.0, 0.0, 0.0],
            meta: Map::new(),
        }
    }
}

impl MaterialAnima {
    pub fn novo(name: impl Into<String>) -> Self {
        MaterialAnima {
            name: name.into(),
            ..MaterialAnima::default()
        }
    }

    pub fn validar(&self) -> Result<(), String> {
        if self.format != FORMATO_MATERIAL {
            return Err(format!(
                "formato inesperado {:?} (esperava {FORMATO_MATERIAL:?})",
                self.format
            ));
        }
        if self.version != VERSAO {
            return Err(format!(
                "versão {} não suportada (esperava {VERSAO})",
                self.version
            ));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Relatório
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Relatorio {
    pub cenas: usize,
    pub nos: usize,
    pub materiais: usize,
    pub assets_copiados: usize,
    pub recursos_opacos: usize,
    pub recursos_ignorados: usize,
    pub avisos: Vec<String>,
}

impl Relatorio {
    /// Texto curto para a CLI e para os testes.
    pub fn resumo(&self, operacao: &str) -> String {
        format!(
            "{operacao}: {} cena(s), {} nó(s), {} material(is), {} asset(s) copiado(s), {} recurso(s) opaco(s), {} ignorado(s)",
            self.cenas,
            self.nos,
            self.materiais,
            self.assets_copiados,
            self.recursos_opacos,
            self.recursos_ignorados
        )
    }
}

// ---------------------------------------------------------------------------
// meta.godot: dados para o roundtrip fiel
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CampoRaw {
    pub key: String,
    pub raw: String,
}

impl CampoRaw {
    pub fn novo(key: impl Into<String>, raw: impl Into<String>) -> Self {
        CampoRaw {
            key: key.into(),
            raw: raw.into(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AssetGodot {
    /// Caminho relativo dentro do projeto Anima (ex.: `assets/box.glb`).
    pub anima: String,
    /// Caminho original no Godot (ex.: `res://box.glb`).
    pub godot: String,
    /// `script`, `texture`, `model`, `audio`, `opaque_res`, `plugin`, ...
    pub tipo: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ExtResourceGodot {
    #[serde(rename = "type")]
    pub tipo: String,
    pub path: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<CampoRaw>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SubResourceGodot {
    #[serde(rename = "type")]
    pub tipo: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<CampoRaw>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<CampoRaw>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MetaProjetoGodot {
    #[serde(default)]
    pub projeto_godot: ProjetoGodot,
    #[serde(default)]
    pub assets: Vec<AssetGodot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recursos_opacos: Vec<String>,
    /// Pasta do projeto Godot original (caminho canônico), quando conhecida.
    /// Permite reabrir um `.tscn` reutilizando o projeto Anima já importado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origem: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MetaCenaGodot {
    #[serde(default)]
    pub path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub header_attrs: Vec<CampoRaw>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ext_resources: Vec<ExtResourceGodot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sub_resources: Vec<SubResourceGodot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_blocks: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preamble: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MaterialRefGodot {
    /// Propriedade do nó: `material_override` ou `surface_material_override/N`.
    pub property: String,
    /// Caminho do `.tmat` relativo ao projeto Anima.
    pub tmat: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MetaNoGodot {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub tipo: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub header_extra: Vec<CampoRaw>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<CampoRaw>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primitive_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<MaterialRefGodot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_material_property: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collision_sub_id: Option<String>,
    /// Tipo original do `[sub_resource]` de forma (`CapsuleShape3D`,
    /// `SeparationRayShape3D`, ...). Preserva formas que o Anima aproxima
    /// como `unknown` no roundtrip de exportação.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collision_shape_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_ext: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub godot_path: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MetaMaterialGodot {
    #[serde(default = "tipo_material_padrao")]
    pub resource_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_scene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub header_extra: Vec<CampoRaw>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ext_resources: Vec<ExtResourceGodot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<CampoRaw>,
}

fn tipo_material_padrao() -> String {
    "StandardMaterial3D".to_string()
}

/// Extrai `meta.godot` de um mapa `meta`; ausente ou inválido vira default.
pub fn meta_godot<T: for<'de> Deserialize<'de> + Default>(meta: &Map<String, Value>) -> T {
    meta.get("godot")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

/// Guarda um valor serializável em `meta["godot"]`.
pub fn definir_meta_godot<T: Serialize>(meta: &mut Map<String, Value>, valor: &T) {
    if let Ok(v) = serde_json::to_value(valor) {
        meta.insert("godot".to_string(), v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projeto_json_tem_a_forma_exigida() {
        let mut p = ProjetoAnima::novo("Jogo", "cenas/main.tcena");
        p.scenes.push("cenas/main.tcena".into());
        let texto = serde_json::to_string(&p).unwrap();
        let v: Value = serde_json::from_str(&texto).unwrap();
        let mut chaves: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        chaves.sort_unstable();
        assert_eq!(
            chaves,
            [
                "assets_dir",
                "format",
                "main_scene",
                "meta",
                "name",
                "physics",
                "scenes",
                "version"
            ]
        );
        assert_eq!(v["format"], "anima.projeto");
        assert_eq!(v["version"], 1);
        assert_eq!(v["assets_dir"], "assets");
        assert_eq!(v["physics"]["gravity"], 9.8);
        assert_eq!(v["meta"], serde_json::json!({}));
        let texto = serde_json::to_string(&p).unwrap();
        let p2: ProjetoAnima = serde_json::from_str(&texto).unwrap();
        assert_eq!(p2, p);
        assert!(p2.validar().is_ok());
    }

    #[test]
    fn cena_json_tem_todos_os_campos_do_no() {
        let mut c = CenaAnima::nova("main");
        let no = NoAnima::novo("n0", "Raiz", "node3d", None);
        c.nodes.push(no);
        let v = serde_json::to_value(&c).unwrap();
        let no = &v["nodes"][0];
        let mut chaves: Vec<&str> = no.as_object().unwrap().keys().map(String::as_str).collect();
        chaves.sort_unstable();
        assert_eq!(
            chaves,
            [
                "body",
                "camera",
                "collision",
                "id",
                "kind",
                "light",
                "material",
                "mesh",
                "meta",
                "name",
                "parent",
                "primitive",
                "script",
                "transform",
                "visible"
            ]
        );
        assert_eq!(
            no["transform"]["rotation"],
            serde_json::json!([0.0, 0.0, 0.0, 1.0])
        );
        assert_eq!(no["transform"]["scale"], serde_json::json!([1.0, 1.0, 1.0]));
        assert_eq!(no["visible"], true);
        assert_eq!(no["parent"], Value::Null);
        assert_eq!(no["mesh"], Value::Null);
    }

    #[test]
    fn material_json_tem_a_forma_exigida() {
        let m = MaterialAnima::novo("aço");
        let texto = serde_json::to_string(&m).unwrap();
        let v: Value = serde_json::from_str(&texto).unwrap();
        let mut chaves: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        chaves.sort_unstable();
        assert_eq!(
            chaves,
            [
                "albedo",
                "albedo_texture",
                "emission",
                "format",
                "meta",
                "metallic",
                "name",
                "roughness",
                "version"
            ]
        );
        assert_eq!(v["format"], "anima.material");
        assert_eq!(v["albedo"], serde_json::json!([1.0, 1.0, 1.0, 1.0]));
        assert_eq!(v["albedo_texture"], Value::Null);
        assert_eq!(v["metallic"], 0.0);
        assert_eq!(v["roughness"], 0.8);
        assert_eq!(v["emission"], serde_json::json!([0.0, 0.0, 0.0]));
    }

    #[test]
    fn material_com_mapas_pbr_faz_roundtrip() {
        let mut m = MaterialAnima::novo("pedra");
        m.albedo_texture = Some("assets/texturas/pedra.png".into());
        m.normal_texture = Some("assets/texturas/pedra_normal.png".into());
        m.roughness_texture = Some("assets/texturas/pedra_roughness.png".into());
        m.ao_texture = Some("assets/texturas/pedra_ao.png".into());
        m.height_texture = Some("assets/texturas/pedra_height.png".into());
        let texto = serde_json::to_string(&m).unwrap();
        let lido: MaterialAnima = serde_json::from_str(&texto).unwrap();
        assert_eq!(lido, m);

        let minimo = r#"{"format":"anima.material","version":1,"name":"m"}"#;
        let sem_mapas: MaterialAnima = serde_json::from_str(minimo).unwrap();
        assert!(sem_mapas.normal_texture.is_none());
        let v: Value = serde_json::to_value(&sem_mapas).unwrap();
        let obj = v.as_object().unwrap();
        assert!(!obj.contains_key("normal_texture"));
        assert!(!obj.contains_key("height_texture"));
    }

    #[test]
    fn meta_godot_ida_e_volta() {
        let mut meta = Map::new();
        let mm = MetaNoGodot {
            tipo: Some("Control".into()),
            properties: vec![CampoRaw::novo("custom", "42")],
            ..MetaNoGodot::default()
        };
        definir_meta_godot(&mut meta, &mm);
        let lido: MetaNoGodot = meta_godot(&meta);
        assert_eq!(lido, mm);
        let vazio: MetaNoGodot = meta_godot(&Map::new());
        assert_eq!(vazio, MetaNoGodot::default());
    }

    #[test]
    fn primitive_do_motor_vira_mesh_godot_e_formato_da_ponte_continua() {
        let plano: PrimitiveAnima =
            serde_json::from_value(serde_json::json!({"type": "plane", "size": [40.0, 40.0]}))
                .unwrap();
        assert_eq!(plano.tipo, "PlaneMesh");
        assert_eq!(
            plano.properties.get("size").map(String::as_str),
            Some("Vector2(40.0, 40.0)")
        );
        let caixa: PrimitiveAnima = serde_json::from_value(serde_json::json!({
            "type": "box", "size": [2.0, 3.0, 4.0]
        }))
        .unwrap();
        assert_eq!(caixa.tipo, "BoxMesh");
        assert_eq!(caixa.properties["size"], "Vector3(2.0, 3.0, 4.0)");
        let esfera: PrimitiveAnima =
            serde_json::from_value(serde_json::json!({"type": "sphere", "radius": 1.5})).unwrap();
        assert_eq!(esfera.tipo, "SphereMesh");
        assert_eq!(esfera.properties["radius"], "1.5");
        assert_eq!(esfera.properties["height"], "3.0");
        let capsula: PrimitiveAnima = serde_json::from_value(
            serde_json::json!({"type": "capsule", "radius": 0.5, "height": 1.8}),
        )
        .unwrap();
        assert_eq!(capsula.tipo, "CapsuleMesh");
        assert_eq!(capsula.properties["height"], "1.8");
        let ponte: PrimitiveAnima = serde_json::from_value(serde_json::json!({
            "type": "BoxMesh", "properties": {"size": "Vector3(10, 0.2, 10)"}
        }))
        .unwrap();
        assert_eq!(ponte.tipo, "BoxMesh");
        assert_eq!(ponte.properties["size"], "Vector3(10, 0.2, 10)");
    }

    #[test]
    fn camera_aceita_active_do_motor() {
        let cam: CameraAnima = serde_json::from_value(serde_json::json!({
            "fov": 60.0, "near": 0.2, "far": 800.0, "active": true
        }))
        .unwrap();
        assert_eq!(cam.fov, 60.0);
        assert_eq!(cam.near, 0.2);
        assert_eq!(cam.far, 800.0);
        assert!(cam.current);
        assert_eq!(cam.projection, "perspective");
    }
}
