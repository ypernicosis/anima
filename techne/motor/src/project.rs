//! Projeto nativo da engine 3D (`.tanima`).
//!
//! O projeto é a raiz do jogo: aponta para a cena principal, lista as cenas,
//! define a pasta de assets e a gravidade do mundo. O arquivo é JSON com
//! `format: "anima.projeto"` e `version: 1`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "anima.projeto";
pub const VERSION: u32 = 1;
pub const DEFAULT_MAIN_SCENE: &str = "cenas/main.tcena";
pub const DEFAULT_ASSETS_DIR: &str = "assets";

fn default_format() -> String {
    FORMAT.to_string()
}
fn default_version() -> u32 {
    VERSION
}
fn default_name() -> String {
    "projeto".to_string()
}
fn default_main_scene() -> String {
    DEFAULT_MAIN_SCENE.to_string()
}
fn default_scenes() -> Vec<String> {
    Vec::new()
}
fn default_assets_dir() -> String {
    DEFAULT_ASSETS_DIR.to_string()
}
fn default_meta() -> Value {
    serde_json::json!({})
}
fn default_gravity() -> f32 {
    9.8
}

/// Parâmetros de física do projeto. `gravity` é a aceleração para baixo em m/s².
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsConfig {
    #[serde(default = "default_gravity")]
    pub gravity: f32,
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        PhysicsConfig {
            gravity: default_gravity(),
        }
    }
}

/// Documento `.tanima`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_name")]
    pub name: String,
    #[serde(default = "default_main_scene")]
    pub main_scene: String,
    #[serde(default = "default_scenes")]
    pub scenes: Vec<String>,
    #[serde(default = "default_assets_dir")]
    pub assets_dir: String,
    #[serde(default)]
    pub physics: PhysicsConfig,
    #[serde(default = "default_meta")]
    pub meta: Value,
}

impl Default for Project {
    fn default() -> Self {
        let mut project = Project {
            format: default_format(),
            version: default_version(),
            name: default_name(),
            main_scene: default_main_scene(),
            scenes: default_scenes(),
            assets_dir: default_assets_dir(),
            physics: PhysicsConfig::default(),
            meta: default_meta(),
        };
        project.normalize();
        project
    }
}

impl Project {
    /// Projeto novo com nome e cena principal padrão.
    pub fn new(name: impl Into<String>) -> Project {
        Project {
            name: name.into(),
            ..Project::default()
        }
    }

    /// Preenche defaults que dependem de outros campos.
    pub fn normalize(&mut self) {
        if self.format.is_empty() {
            self.format = FORMAT.to_string();
        }
        if self.version == 0 {
            self.version = VERSION;
        }
        if self.name.is_empty() {
            self.name = default_name();
        }
        if self.main_scene.is_empty() {
            self.main_scene = default_main_scene();
        }
        if self.assets_dir.is_empty() {
            self.assets_dir = default_assets_dir();
        }
        if self.scenes.is_empty() {
            self.scenes.push(self.main_scene.clone());
        } else if !self.scenes.contains(&self.main_scene) {
            self.scenes.insert(0, self.main_scene.clone());
        }
    }

    /// Validação básica do documento.
    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!(
                "formato inválido: esperado \"{FORMAT}\", veio \"{}\"",
                self.format
            ));
        }
        if self.version != VERSION {
            return Err(format!(
                "versão de projeto não suportada: {} (esperado {VERSION})",
                self.version
            ));
        }
        if self.name.trim().is_empty() {
            return Err("nome do projeto vazio".into());
        }
        if self.main_scene.trim().is_empty() {
            return Err("main_scene vazio".into());
        }
        if self.scenes.is_empty() {
            return Err("o projeto não lista nenhuma cena".into());
        }
        if !self.scenes.contains(&self.main_scene) {
            return Err(format!(
                "main_scene \"{}\" não está em scenes",
                self.main_scene
            ));
        }
        if safe_relative(&self.main_scene).is_none() {
            return Err(format!(
                "main_scene inválido (use caminho relativo seguro): {:?}",
                self.main_scene
            ));
        }
        for (i, s) in self.scenes.iter().enumerate() {
            if safe_relative(s).is_none() {
                return Err(format!(
                    "cena #{i} inválida (use caminho relativo seguro): {s:?}"
                ));
            }
        }
        if safe_relative(&self.assets_dir).is_none() {
            return Err(format!(
                "assets_dir inválido (use caminho relativo seguro): {:?}",
                self.assets_dir
            ));
        }
        if !self.physics.gravity.is_finite() {
            return Err("gravidade inválida (não finita)".into());
        }
        Ok(())
    }

    /// Lê um `.tanima` do disco, aplicando defaults e validando.
    pub fn load(path: &Path) -> Result<Project, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler o projeto {}: {e}", path.display()))?;
        let mut p: Project = serde_json::from_str(&text)
            .map_err(|e| format!("projeto inválido em {}: {e}", path.display()))?;
        p.normalize();
        p.validate()?;
        Ok(p)
    }

    pub fn from_json(text: &str) -> Result<Project, String> {
        let mut p: Project =
            serde_json::from_str(text).map_err(|e| format!("projeto inválido: {e}"))?;
        p.normalize();
        p.validate()?;
        Ok(p)
    }

    /// Serializa o projeto com indentação.
    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// Grava o `.tanima` criando a pasta de destino se preciso.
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

    /// Resolve um caminho relativo do projeto (raiz ou `assets_dir`).
    pub fn resolve(&self, root: &Path, rel: &str) -> Option<PathBuf> {
        resolve_existing(root, &self.assets_dir, rel)
    }
}

/// Lê um projeto do disco (atalho de módulo).
pub fn load(path: &Path) -> Result<Project, String> {
    Project::load(path)
}

/// Grava um projeto no disco.
pub fn save(project: &Project, path: &Path) -> Result<(), String> {
    project.save(path)
}

/// Procura `rel` na raiz do projeto e depois em `assets_dir`, confinado
/// canonicamente à raiz (rejeita caminhos absolutos, `..` e symlinks que
/// escapem). Devolve `None` se nada existir ou se o alvo sair da raiz.
pub fn resolve_existing(root: &Path, assets_dir: &str, rel: &str) -> Option<PathBuf> {
    let rel = safe_relative(rel)?;
    if rel.as_os_str().is_empty() {
        return None;
    }
    let root = if root.as_os_str().is_empty() {
        Path::new(".")
    } else {
        root
    };
    let root_canon = std::fs::canonicalize(root).ok()?;
    let direct = root_canon.join(&rel);
    if let Some(found) = canonical_file_within(&root_canon, &direct) {
        return Some(found);
    }
    if !assets_dir.trim().is_empty() {
        if let Some(assets_rel) = safe_relative(assets_dir) {
            let in_assets = root_canon.join(assets_rel).join(&rel);
            if let Some(found) = canonical_file_within(&root_canon, &in_assets) {
                return Some(found);
            }
        }
    }
    None
}

fn canonical_file_within(root_canon: &Path, candidate: &Path) -> Option<PathBuf> {
    let canon = std::fs::canonicalize(candidate).ok()?;
    if canon.starts_with(root_canon) && canon.is_file() {
        Some(canon)
    } else {
        None
    }
}

/// Caminho relativo seguro para um bundle (sem `..`, sem raiz absoluta).
pub fn safe_relative(rel: &str) -> Option<PathBuf> {
    let norm = rel.replace('\\', "/");
    let p = Path::new(&norm);
    if p.is_absolute() || norm.is_empty() {
        return None;
    }
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            std::path::Component::Normal(c) => out.push(c),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}
