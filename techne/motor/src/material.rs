//! Material nativo da engine 3D (`.tmat`, `format: "anima.material"`).
//!
//! `.tmat` é o alias legado/histórico de Material: arquivos JSON antigos
//! (`format:"anima.material"`, version 1) continuam abrindo, mas ao salvar o
//! material é gravado como texto tipado `.trec` (`[trec ... type="Material"]`)
//! — inclusive quando o caminho mantém a extensão `.tmat`. O formato texto
//! novo usa `Color` para albedo, `Vector3` para emissão e `ExtResource` para
//! as texturas ligadas em `ext_resources`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

use super::doc::write_atomic;
use super::project::safe_relative;
use super::resource::{from_res_path, to_res_path, ExtResource, ResourceDoc};
use super::uid::Uid;
use super::variant::Variant;

pub const FORMAT: &str = "anima.material";
pub const VERSION: u32 = 1;

fn default_format() -> String {
    FORMAT.to_string()
}
fn default_version() -> u32 {
    VERSION
}
fn default_material_uid() -> Uid {
    Uid::from_seed("material", "material")
}
fn default_albedo() -> [f32; 4] {
    [0.8, 0.8, 0.8, 1.0]
}
fn default_roughness() -> f32 {
    0.8
}
fn default_emission() -> [f32; 3] {
    [0.0, 0.0, 0.0]
}
fn default_meta() -> Value {
    serde_json::json!({})
}

/// Material PBR simples: cor base, textura opcional, metalicidade, rugosidade e emissão.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_material_uid")]
    pub uid: Uid,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_albedo")]
    pub albedo: [f32; 4],
    #[serde(default)]
    pub albedo_texture: Option<String>,
    /// Mapa normal (OpenGL, verde para cima), opcional.
    #[serde(default)]
    pub normal_texture: Option<String>,
    /// Mapa de rugosidade em tons de cinza, opcional.
    #[serde(default)]
    pub roughness_texture: Option<String>,
    /// Mapa de oclusão ambiente em tons de cinza, opcional.
    #[serde(default)]
    pub ao_texture: Option<String>,
    /// Mapa de altura em tons de cinza, opcional.
    #[serde(default)]
    pub height_texture: Option<String>,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default = "default_emission")]
    pub emission: [f32; 3],
    #[serde(default = "default_meta")]
    pub meta: Value,
}

impl Default for Material {
    fn default() -> Self {
        Material {
            format: default_format(),
            version: default_version(),
            uid: default_material_uid(),
            name: String::new(),
            albedo: default_albedo(),
            albedo_texture: None,
            normal_texture: None,
            roughness_texture: None,
            ao_texture: None,
            height_texture: None,
            metallic: 0.0,
            roughness: default_roughness(),
            emission: default_emission(),
            meta: default_meta(),
        }
    }
}

impl Material {
    pub fn new(name: impl Into<String>, albedo: [f32; 4]) -> Material {
        let name = name.into();
        let uid = Uid::from_seed("material", &name);
        Material {
            name,
            uid,
            albedo,
            ..Material::default()
        }
    }

    /// Caminhos de todas as texturas ligadas ao material (albedo + mapas).
    pub fn texture_paths(&self) -> Vec<&str> {
        [
            self.albedo_texture.as_deref(),
            self.normal_texture.as_deref(),
            self.roughness_texture.as_deref(),
            self.ao_texture.as_deref(),
            self.height_texture.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn normalize(&mut self) {
        if self.format.is_empty() {
            self.format = FORMAT.to_string();
        }
        if self.version == 0 {
            self.version = VERSION;
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!(
                "formato inválido: esperado \"{FORMAT}\", veio \"{}\"",
                self.format
            ));
        }
        if self.version != VERSION {
            return Err(format!(
                "versão de material não suportada: {} (esperado {VERSION})",
                self.version
            ));
        }
        self.uid.validate()?;
        if !self.albedo.iter().all(|v| v.is_finite()) {
            return Err(format!("albedo inválido no material \"{}\"", self.name));
        }
        if !self.emission.iter().all(|v| v.is_finite()) {
            return Err(format!("emission inválido no material \"{}\"", self.name));
        }
        if !self.metallic.is_finite() || !self.roughness.is_finite() {
            return Err(format!(
                "metallic/roughness inválidos no material \"{}\"",
                self.name
            ));
        }
        let maps = [
            ("albedo_texture", self.albedo_texture.as_deref()),
            ("normal_texture", self.normal_texture.as_deref()),
            ("roughness_texture", self.roughness_texture.as_deref()),
            ("ao_texture", self.ao_texture.as_deref()),
            ("height_texture", self.height_texture.as_deref()),
        ];
        for (field, tex) in maps {
            if let Some(tex) = tex {
                if safe_relative(tex).is_none() {
                    return Err(format!(
                        "{field} inválido no material \"{}\" (use caminho relativo seguro): {tex:?}",
                        self.name
                    ));
                }
            }
        }
        Ok(())
    }

    /// Converte o material para o recurso tipado `.trec` (tipo `Material`).
    pub fn to_resource_doc(&self) -> ResourceDoc {
        let mut props = BTreeMap::new();
        props.insert("name".into(), Variant::String(self.name.clone()));
        props.insert("albedo".into(), Variant::Color(self.albedo));
        props.insert(
            "metallic".into(),
            Variant::Float(super::variant::f64_from_f32(self.metallic)),
        );
        props.insert(
            "roughness".into(),
            Variant::Float(super::variant::f64_from_f32(self.roughness)),
        );
        props.insert("emission".into(), Variant::Vector3(self.emission));
        if self.meta != default_meta() {
            props.insert("meta".into(), Variant::from_json(&self.meta));
        }
        let mut ext_resources = Vec::new();
        let textures = [
            ("albedo_texture", self.albedo_texture.as_deref()),
            ("normal_texture", self.normal_texture.as_deref()),
            ("roughness_texture", self.roughness_texture.as_deref()),
            ("ao_texture", self.ao_texture.as_deref()),
            ("height_texture", self.height_texture.as_deref()),
        ];
        for (i, (key, tex)) in textures.into_iter().enumerate() {
            let Some(tex) = tex else { continue };
            let rel = from_res_path(tex);
            let id = format!("tex_{}", i + 1);
            let uid = Uid::from_seed("texture", &rel);
            ext_resources.push(ExtResource::new(
                id.clone(),
                "Texture",
                Some(rel),
                Some(uid),
            ));
            props.insert(key.to_string(), Variant::ExtResource(id));
        }
        ResourceDoc {
            uid: self.uid.clone(),
            type_: "Material".to_string(),
            properties: props,
            ext_resources,
            ..ResourceDoc::default()
        }
    }

    /// Reconstrói o material a partir de um `ResourceDoc` de tipo `Material`.
    pub fn from_resource_doc(doc: &ResourceDoc) -> Result<Material, String> {
        if doc.type_ != "Material"
            && doc.type_ != "StandardMaterial3D"
            && doc.type_ != "ORMMaterial3D"
        {
            return Err(format!("recurso não é um Material (type={:?})", doc.type_));
        }
        let mut mat = Material {
            uid: doc.uid.clone(),
            ..Material::default()
        };
        if let Some(v) = doc.get("name") {
            mat.name = expect_string(v, "name")?;
        }
        if let Some(v) = doc.get("albedo").or_else(|| doc.get("albedo_color")) {
            mat.albedo = expect_color4(v, "albedo")?;
        }
        if let Some(v) = doc.get("metallic") {
            mat.metallic = expect_f32(v, "metallic")?;
        }
        if let Some(v) = doc.get("roughness") {
            mat.roughness = expect_f32(v, "roughness")?;
        }
        if let Some(v) = doc.get("emission").or_else(|| doc.get("emission_color")) {
            mat.emission = expect_vec3(v, "emission")?;
        }
        if let Some(v) = doc.get("meta") {
            mat.meta = v.to_json();
        }
        let resolve_tex = |key: &str, doc: &ResourceDoc| -> Result<Option<String>, String> {
            let Some(v) = doc.get(key) else {
                return Ok(None);
            };
            match v {
                Variant::Nil => Ok(None),
                Variant::String(s) | Variant::NodePath(s) => {
                    let rel = from_res_path(s);
                    if safe_relative(&rel).is_none() {
                        return Err(format!("{key} inválido no material: {s:?}"));
                    }
                    Ok(Some(rel))
                }
                Variant::ExtResource(id) => {
                    let ext = doc.ext_resource(id).ok_or_else(|| {
                        format!("{key} referencia ExtResource(\"{id}\") inexistente")
                    })?;
                    let Some(path) = &ext.path else {
                        return Err(format!("ExtResource(\"{id}\") de {key} sem path"));
                    };
                    let rel = from_res_path(path);
                    if safe_relative(&rel).is_none() {
                        return Err(format!("{key} inválido no material: {path:?}"));
                    }
                    Ok(Some(rel))
                }
                Variant::SubResource(id) => {
                    let sub = doc.sub_resource(id).ok_or_else(|| {
                        format!("{key} referencia SubResource(\"{id}\") inexistente")
                    })?;
                    match &sub.path {
                        Some(p) => Ok(Some(from_res_path(p))),
                        None => Err(format!(
                            "SubResource(\"{id}\") de {key} não aponta para um arquivo"
                        )),
                    }
                }
                outro => Err(format!(
                    "{key} deve ser caminho/ExtResource, veio {}",
                    outro.type_name()
                )),
            }
        };
        mat.albedo_texture = resolve_tex("albedo_texture", doc)?;
        mat.normal_texture = resolve_tex("normal_texture", doc)?;
        mat.roughness_texture = resolve_tex("roughness_texture", doc)?;
        mat.ao_texture = resolve_tex("ao_texture", doc)?;
        mat.height_texture = resolve_tex("height_texture", doc)?;
        mat.normalize();
        mat.validate()?;
        Ok(mat)
    }

    /// Serializa no formato texto tipado (`.trec`).
    pub fn to_text(&self) -> Result<String, String> {
        self.validate()?;
        self.to_resource_doc().to_text()
    }

    /// Lê tanto o JSON legado (`anima.material`) quanto texto `.trec`/`.tmat`.
    pub fn from_text(text: &str) -> Result<Material, String> {
        let trimmed = text.trim_start();
        if trimmed.starts_with('{') {
            return Material::from_json(text);
        }
        let doc = ResourceDoc::from_text(text)?;
        Material::from_resource_doc(&doc)
    }

    pub fn load(path: &Path) -> Result<Material, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler o material {}: {e}", path.display()))?;
        let trimmed = text.trim_start();
        let mut m = if trimmed.starts_with('{') {
            let value: Value = serde_json::from_str(&text)
                .map_err(|e| format!("material inválido em {}: {e}", path.display()))?;
            let mut m: Material = serde_json::from_value(value.clone())
                .map_err(|e| format!("material inválido em {}: {e}", path.display()))?;
            if value.get("uid").is_none() {
                m.uid = Uid::from_seed("material", &path.to_string_lossy());
            }
            m
        } else if trimmed.starts_with("[trec") || trimmed.starts_with("[tmat") {
            let doc = ResourceDoc::from_text(&text)
                .map_err(|e| format!("material inválido em {}: {e}", path.display()))?;
            Material::from_resource_doc(&doc)
                .map_err(|e| format!("material inválido em {}: {e}", path.display()))?
        } else {
            return Err(format!(
                "material inválido em {}: esperado JSON legado ou [trec ...]",
                path.display()
            ));
        };
        m.normalize();
        m.validate()?;
        Ok(m)
    }

    pub fn from_json(text: &str) -> Result<Material, String> {
        let value: Value =
            serde_json::from_str(text).map_err(|e| format!("material inválido: {e}"))?;
        let mut m: Material =
            serde_json::from_value(value.clone()).map_err(|e| format!("material inválido: {e}"))?;
        if value.get("uid").is_none() {
            m.uid = Uid::from_seed("material", &m.name);
        }
        m.normalize();
        m.validate()?;
        Ok(m)
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// Grava texto tipado atomicamente (mesmo com extensão `.tmat`).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_text()?;
        write_atomic(path, &text)
    }
}

fn expect_string(v: &Variant, field: &str) -> Result<String, String> {
    match v {
        Variant::String(s) | Variant::NodePath(s) => Ok(s.clone()),
        outro => Err(format!(
            "{field} deve ser String, veio {}",
            outro.type_name()
        )),
    }
}

fn expect_f32(v: &Variant, field: &str) -> Result<f32, String> {
    v.as_f64()
        .map(|f| f as f32)
        .ok_or_else(|| format!("{field} deve ser numérico, veio {}", v.type_name()))
}

fn expect_vec3(v: &Variant, field: &str) -> Result<[f32; 3], String> {
    match v {
        Variant::Vector3(a) => Ok(*a),
        Variant::Color(a) | Variant::Vector4(a) => Ok([a[0], a[1], a[2]]),
        Variant::Array(items) if items.len() >= 3 => {
            let mut out = [0.0f32; 3];
            for (i, item) in items.iter().take(3).enumerate() {
                out[i] = item
                    .as_f32()
                    .ok_or_else(|| format!("{field}[{i}] deve ser numérico"))?;
            }
            Ok(out)
        }
        outro => Err(format!(
            "{field} deve ser Vector3/Color, veio {}",
            outro.type_name()
        )),
    }
}

fn expect_color4(v: &Variant, field: &str) -> Result<[f32; 4], String> {
    match v {
        Variant::Color(a) | Variant::Vector4(a) => Ok(*a),
        Variant::Vector3(a) => Ok([a[0], a[1], a[2], 1.0]),
        Variant::Array(items) if items.len() >= 3 => {
            let mut out = [0.0f32, 0.0, 0.0, 1.0];
            for (i, item) in items.iter().take(4).enumerate() {
                out[i] = item
                    .as_f32()
                    .ok_or_else(|| format!("{field}[{i}] deve ser numérico"))?;
            }
            Ok(out)
        }
        outro => Err(format!(
            "{field} deve ser Color, veio {}",
            outro.type_name()
        )),
    }
}

pub fn load(path: &Path) -> Result<Material, String> {
    Material::load(path)
}

pub fn save(material: &Material, path: &Path) -> Result<(), String> {
    material.save(path)
}

/// Helper público para quem precisa do caminho `res://` de textura.
pub fn texture_res_path(path: &str) -> String {
    to_res_path(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_para_trec_e_volta() {
        let mut mat = Material::new("parede", [0.2, 0.3, 0.8, 1.0]);
        mat.albedo_texture = Some("texturas/ladrilho.png".into());
        mat.normal_texture = Some("texturas/ladrilho_normal.png".into());
        mat.metallic = 0.25;
        mat.roughness = 0.6;
        mat.emission = [0.01, 0.02, 0.03];
        mat.meta = serde_json::json!({"shader": "godot"});
        let text = mat.to_text().unwrap();
        assert!(text.starts_with("[trec format=1 uid=\"uid://"));
        assert!(text.contains("type=\"Material\""));
        assert!(text.contains("albedo = Color(0.2, 0.3, 0.8, 1.0)"));
        assert!(text.contains("albedo_texture = ExtResource(\"tex_1\")"));
        assert!(
            text.contains("[ext_resource type=\"Texture\" path=\"res://texturas/ladrilho.png\"")
        );
        let back = Material::from_text(&text).unwrap();
        assert_eq!(back, mat);
        let doc = ResourceDoc::from_text(&text).unwrap();
        assert_eq!(Material::from_resource_doc(&doc).unwrap(), mat);
    }

    #[test]
    fn json_legado_abre_e_migra_para_texto() {
        let legado =
            r#"{"format":"anima.material","version":1,"name":"m","albedo":[0.1,0.2,0.3,1.0]}"#;
        let m = Material::from_json(legado).unwrap();
        assert_eq!(m.albedo, [0.1, 0.2, 0.3, 1.0]);
        assert!(Uid::is_valid(m.uid.as_str()));
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("m.tmat");
        m.save(&path).unwrap();
        let txt = std::fs::read_to_string(&path).unwrap();
        assert!(txt.starts_with("[trec "), "{txt}");
        assert_eq!(Material::load(&path).unwrap(), m);
        assert!(Material::from_json(r#"{"format":"x","version":1,"name":"m"}"#).is_err());
    }

    #[test]
    fn recurso_de_outro_tipo_e_rejeitado_com_clareza() {
        let mut doc = ResourceDoc::new("Environment");
        doc.set("name", Variant::String("ceu".into()));
        let err = Material::from_resource_doc(&doc).unwrap_err();
        assert!(err.contains("não é um Material"), "{err}");
    }
}
