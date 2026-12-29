//! Material nativo da engine 3D (`.tmat`, `format: "anima.material"`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

use super::project::safe_relative;

pub const FORMAT: &str = "anima.material";
pub const VERSION: u32 = 1;

fn default_format() -> String {
    FORMAT.to_string()
}
fn default_version() -> u32 {
    VERSION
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
        Material {
            name: name.into(),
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

    pub fn load(path: &Path) -> Result<Material, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler o material {}: {e}", path.display()))?;
        let mut m: Material = serde_json::from_str(&text)
            .map_err(|e| format!("material inválido em {}: {e}", path.display()))?;
        m.normalize();
        m.validate()?;
        Ok(m)
    }

    pub fn from_json(text: &str) -> Result<Material, String> {
        let mut m: Material =
            serde_json::from_str(text).map_err(|e| format!("material inválido: {e}"))?;
        m.normalize();
        m.validate()?;
        Ok(m)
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

pub fn load(path: &Path) -> Result<Material, String> {
    Material::load(path)
}

pub fn save(material: &Material, path: &Path) -> Result<(), String> {
    material.save(path)
}
