//! Projeto nativo da engine 3D (`.tanima`), análogo ao `project.godot`.
//!
//! O formato novo é texto em seções (versão 2, ver [`Project::to_text`]):
//!
//! ```text
//! [tanima format=2 uid="uid://..."]
//! [application]
//! config/name="Meu Jogo"
//! run/main_scene="res://cenas/main.tcena"
//! config/scenes=PackedStringArray("res://cenas/main.tcena")
//! config/assets_dir="assets"
//! [autoload]
//! Player="*res://scripts/player.tscript"
//! [input]
//! pular={"deadzone": 0.5, "events": []}
//! [layer_names]
//! 3d_physics/layer_1="mundo"
//! [rendering]
//! ...
//! [physics]
//! 3d/default_gravity=9.8
//! [meta]
//! data={}
//! ```
//!
//! `Project::load` aceita o JSON legado (`format:"anima.projeto"`, version 1),
//! migra para version 2 e preserva `meta` e campos. `from_json` legado continua
//! funcionando; `to_json_pretty` mantém a serialização JSON para
//! compatibilidade. `save` grava sempre texto novo de forma atômica.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::doc::{write_atomic, Document, Property, Section};
use super::resource::{from_res_path, to_res_path, validate_variant};
use super::uid::Uid;
use super::variant::{f64_from_f32, Variant};

pub const FORMAT: &str = "anima.projeto";
/// Versão nova em texto (o JSON legado usa 1 e é aceito/migrado).
pub const VERSION: u32 = 2;
pub const LEGACY_VERSION: u32 = 1;
pub const DEFAULT_MAIN_SCENE: &str = "cenas/main.tcena";
pub const DEFAULT_ASSETS_DIR: &str = "assets";

fn default_format() -> String {
    FORMAT.to_string()
}
fn default_version() -> u32 {
    VERSION
}
fn default_project_uid() -> Uid {
    Uid::from_seed("projeto", "projeto|cenas/main.tcena")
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
    /// Identidade estável do projeto (preservada ao renomear/mover o arquivo).
    #[serde(default = "default_project_uid")]
    pub uid: Uid,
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
    /// Configurações extras/desconhecidas com caminho completo
    /// (`application/config/features`, `custom/chave`, ...).
    #[serde(default)]
    pub settings: BTreeMap<String, Variant>,
    /// Autoloads: `"Player" -> "*res://scripts/player.tscript"`.
    #[serde(default)]
    pub autoloads: BTreeMap<String, String>,
    #[serde(default)]
    pub input_map: BTreeMap<String, Variant>,
    #[serde(default)]
    pub layer_names: BTreeMap<String, Variant>,
    #[serde(default)]
    pub rendering: BTreeMap<String, Variant>,
    /// Seções desconhecidas preservadas para roundtrip.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_sections: Vec<Section>,
}

impl Default for Project {
    fn default() -> Self {
        let mut project = Project {
            format: default_format(),
            version: default_version(),
            uid: default_project_uid(),
            name: default_name(),
            main_scene: default_main_scene(),
            scenes: default_scenes(),
            assets_dir: default_assets_dir(),
            physics: PhysicsConfig::default(),
            meta: default_meta(),
            settings: BTreeMap::new(),
            autoloads: BTreeMap::new(),
            input_map: BTreeMap::new(),
            layer_names: BTreeMap::new(),
            rendering: BTreeMap::new(),
            extra_sections: Vec::new(),
        };
        project.normalize();
        project
    }
}

impl Project {
    /// Projeto novo com nome e cena principal padrão.
    pub fn new(name: impl Into<String>) -> Project {
        let name = name.into();
        let main_scene = default_main_scene();
        let uid = Uid::from_seed("projeto", &format!("{name}|{main_scene}"));
        Project {
            name,
            main_scene,
            uid,
            ..Project::default()
        }
    }

    /// Preenche defaults que dependem de outros campos e migra versão 1 → 2.
    pub fn normalize(&mut self) {
        if self.format.is_empty() {
            self.format = FORMAT.to_string();
        }
        if self.version == 0 || self.version == LEGACY_VERSION {
            self.version = VERSION;
        }
        if self.name.is_empty() {
            self.name = default_name();
        }
        if self.main_scene.is_empty() {
            self.main_scene = default_main_scene();
        }
        self.main_scene = from_res_path(&self.main_scene);
        if self.assets_dir.is_empty() {
            self.assets_dir = default_assets_dir();
        }
        self.assets_dir = from_res_path(&self.assets_dir);
        for s in &mut self.scenes {
            *s = from_res_path(s);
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
        if self.version != VERSION && self.version != LEGACY_VERSION {
            return Err(format!(
                "versão de projeto não suportada: {} (esperado {VERSION}, legado {LEGACY_VERSION})",
                self.version
            ));
        }
        self.uid.validate()?;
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
        for (name, target) in &self.autoloads {
            if name.trim().is_empty() {
                return Err("autoload com nome vazio".into());
            }
            let raw = target.strip_prefix('*').unwrap_or(target);
            let rel = from_res_path(raw);
            if safe_relative(&rel).is_none() {
                return Err(format!(
                    "autoload \"{name}\" com caminho inválido: {target:?}"
                ));
            }
        }
        for (path, v) in self
            .settings
            .iter()
            .chain(self.input_map.iter())
            .chain(self.layer_names.iter())
            .chain(self.rendering.iter())
        {
            validate_variant(v).map_err(|e| format!("configuração {path:?} inválida: {e}"))?;
        }
        Ok(())
    }

    /// Lê um `.tanima` do disco: JSON legado (migrado) ou texto novo.
    pub fn load(path: &Path) -> Result<Project, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler o projeto {}: {e}", path.display()))?;
        let trimmed = text.trim_start();
        let mut p = if trimmed.starts_with('{') {
            let value: Value = serde_json::from_str(&text)
                .map_err(|e| format!("projeto inválido em {}: {e}", path.display()))?;
            let fmt = value.get("format").and_then(Value::as_str).unwrap_or("");
            if fmt == "techne.tcena" || fmt == "techne.tcidade" || fmt == "techne.tfilme" {
                return Err(format!(
                    "{} é um projeto de cidade/cenário (.tcidade), não um projeto de jogo (.tanima)",
                    path.display()
                ));
            }
            let mut p: Project = serde_json::from_value(value.clone())
                .map_err(|e| format!("projeto inválido em {}: {e}", path.display()))?;
            if value.get("uid").is_none() {
                p.uid = Uid::from_seed("projeto", &path.to_string_lossy());
            }
            p
        } else if trimmed.starts_with("[tanima") {
            Project::from_text(&text)
                .map_err(|e| format!("projeto inválido em {}: {e}", path.display()))?
        } else if trimmed.starts_with("[tcena") {
            return Err(format!(
                "{} é uma cena (.tcena), não um projeto (.tanima)",
                path.display()
            ));
        } else if trimmed.starts_with('[') {
            let kind = trimmed
                .trim_start_matches('[')
                .split(|c: char| c.is_whitespace() || c == ']')
                .next()
                .unwrap_or("");
            return Err(format!(
                "{} é um arquivo [{}], não um projeto [tanima]",
                path.display(),
                kind
            ));
        } else {
            return Err(format!(
                "projeto inválido em {}: conteúdo não reconhecido (esperado JSON legado ou [tanima ...])",
                path.display()
            ));
        };
        p.normalize();
        p.validate()?;
        Ok(p)
    }

    /// Lê o JSON legado (`format:"anima.projeto"`, version 1 ou 2).
    pub fn from_json(text: &str) -> Result<Project, String> {
        let value: Value =
            serde_json::from_str(text).map_err(|e| format!("projeto inválido: {e}"))?;
        let mut p: Project =
            serde_json::from_value(value.clone()).map_err(|e| format!("projeto inválido: {e}"))?;
        if value.get("uid").is_none() {
            p.uid = Uid::from_seed("projeto", &format!("{}|{}", p.name, p.main_scene));
        }
        p.normalize();
        p.validate()?;
        Ok(p)
    }

    /// Lê o formato texto novo (`[tanima ...]`).
    pub fn from_text(text: &str) -> Result<Project, String> {
        let doc = Document::parse(text).map_err(|e| format!("projeto inválido: {e}"))?;
        let Some(first) = doc.sections.first() else {
            return Err("projeto vazio".into());
        };
        if first.kind != "tanima" {
            return Err(format!(
                "formato de projeto inválido: esperado [tanima ...], veio [{} ...]",
                first.kind
            ));
        }
        let mut p = Project {
            uid: Uid::from_seed("projeto", "sem-uid"),
            ..Project::default()
        };
        p.scenes.clear();
        p.format = FORMAT.to_string();
        p.version = VERSION;
        if let Some(fmt) = first.attr("format") {
            match fmt {
                Variant::Int(i) => p.version = u32::try_from(*i).unwrap_or(0),
                Variant::String(s) if s == FORMAT => p.format = s.clone(),
                Variant::String(s) if s == "2" => p.version = 2,
                Variant::String(s) if s == "1" => p.version = LEGACY_VERSION,
                outro => {
                    return Err(format!(
                        "atributo format inválido no cabeçalho [tanima]: {}",
                        outro.type_name()
                    ))
                }
            }
        }
        if let Some(ver) = first.attr_i64("version") {
            p.version = u32::try_from(ver).unwrap_or(0);
        }
        let mut uid_attr = None;
        if let Some(uid) = first.attr_str("uid") {
            uid_attr = Some(Uid::parse(uid)?);
        }
        p.uid = uid_attr
            .clone()
            .unwrap_or_else(|| Uid::from_seed("projeto", &format!("{}|{}", p.name, p.main_scene)));

        for sec in doc.sections.iter().skip(1) {
            match sec.kind.as_str() {
                "application" => {
                    for prop in &sec.properties {
                        match prop.name.as_str() {
                            "config/name" => {
                                let Variant::String(s) = &prop.value else {
                                    return Err(format!(
                                        "application/config/name deve ser String, veio {}",
                                        prop.value.type_name()
                                    ));
                                };
                                p.name = s.clone();
                            }
                            "run/main_scene" => {
                                let Variant::String(s) = &prop.value else {
                                    return Err(format!(
                                        "application/run/main_scene deve ser String, veio {}",
                                        prop.value.type_name()
                                    ));
                                };
                                p.main_scene = from_res_path(s);
                            }
                            "config/scenes" => {
                                p.scenes =
                                    variant_string_list(&prop.value, "application/config/scenes")?;
                            }
                            "config/assets_dir" => {
                                let Variant::String(s) = &prop.value else {
                                    return Err(format!(
                                        "application/config/assets_dir deve ser String, veio {}",
                                        prop.value.type_name()
                                    ));
                                };
                                p.assets_dir = from_res_path(s);
                            }
                            other => {
                                p.settings
                                    .insert(format!("application/{other}"), prop.value.clone());
                            }
                        }
                    }
                }
                "autoload" => {
                    for prop in &sec.properties {
                        let Variant::String(s) = &prop.value else {
                            return Err(format!(
                                "autoload/{0} deve ser String, veio {1}",
                                prop.name,
                                prop.value.type_name()
                            ));
                        };
                        p.autoloads.insert(prop.name.clone(), s.clone());
                    }
                }
                "input" => {
                    for prop in &sec.properties {
                        p.input_map.insert(prop.name.clone(), prop.value.clone());
                    }
                }
                "layer_names" => {
                    for prop in &sec.properties {
                        p.layer_names.insert(prop.name.clone(), prop.value.clone());
                    }
                }
                "rendering" => {
                    for prop in &sec.properties {
                        p.rendering.insert(prop.name.clone(), prop.value.clone());
                    }
                }
                "physics" => {
                    for prop in &sec.properties {
                        if prop.name == "3d/default_gravity" {
                            let Some(g) = prop.value.as_f64() else {
                                return Err(format!(
                                    "physics/3d/default_gravity deve ser numérico, veio {}",
                                    prop.value.type_name()
                                ));
                            };
                            if !g.is_finite() {
                                return Err("physics/3d/default_gravity não finito".into());
                            }
                            p.physics.gravity = g as f32;
                        } else {
                            p.settings
                                .insert(format!("physics/{}", prop.name), prop.value.clone());
                        }
                    }
                }
                "meta" => {
                    if let Some(data) = sec.property("data") {
                        p.meta = data.to_json();
                    } else if !sec.properties.is_empty() {
                        let mut map = serde_json::Map::new();
                        for prop in &sec.properties {
                            map.insert(prop.name.clone(), prop.value.to_json());
                        }
                        p.meta = Value::Object(map);
                    } else {
                        p.meta = default_meta();
                    }
                }
                "settings" => {
                    for prop in &sec.properties {
                        p.settings.insert(prop.name.clone(), prop.value.clone());
                    }
                }
                _ => p.extra_sections.push(sec.clone()),
            }
        }
        // Se uid não veio no cabeçalho, deriva do nome/cena já conhecidos.
        if uid_attr.is_none() {
            p.uid = Uid::from_seed("projeto", &format!("{}|{}", p.name, p.main_scene));
        }
        p.normalize();
        p.validate()?;
        Ok(p)
    }

    /// Serializa no formato texto novo (`.tanima`).
    pub fn to_text(&self) -> Result<String, String> {
        let mut clean = self.clone();
        clean.normalize();
        clean.validate()?;
        let mut doc = Document::default();
        let main = Section::with_attrs(
            "tanima",
            vec![
                Property::new("format", Variant::Int(i64::from(clean.version))),
                Property::new("uid", Variant::String(clean.uid.to_string())),
            ],
        );
        doc.sections.push(main);

        let mut app = Section::new("application");
        app.properties.push(Property::new(
            "config/name",
            Variant::String(clean.name.clone()),
        ));
        app.properties.push(Property::new(
            "run/main_scene",
            Variant::String(to_res_path(&clean.main_scene)),
        ));
        app.properties.push(Property::new(
            "config/scenes",
            Variant::PackedStringArray(clean.scenes.iter().map(|s| to_res_path(s)).collect()),
        ));
        app.properties.push(Property::new(
            "config/assets_dir",
            Variant::String(clean.assets_dir.clone()),
        ));
        doc.sections.push(app);

        if !clean.autoloads.is_empty() {
            let mut sec = Section::new("autoload");
            for (k, v) in &clean.autoloads {
                sec.properties
                    .push(Property::new(k.clone(), Variant::String(v.clone())));
            }
            doc.sections.push(sec);
        }
        if !clean.input_map.is_empty() {
            let mut sec = Section::new("input");
            for (k, v) in &clean.input_map {
                sec.properties.push(Property::new(k.clone(), v.clone()));
            }
            doc.sections.push(sec);
        }
        if !clean.layer_names.is_empty() {
            let mut sec = Section::new("layer_names");
            for (k, v) in &clean.layer_names {
                sec.properties.push(Property::new(k.clone(), v.clone()));
            }
            doc.sections.push(sec);
        }
        if !clean.rendering.is_empty() {
            let mut sec = Section::new("rendering");
            for (k, v) in &clean.rendering {
                sec.properties.push(Property::new(k.clone(), v.clone()));
            }
            doc.sections.push(sec);
        }

        let mut physics = Section::new("physics");
        physics.properties.push(Property::new(
            "3d/default_gravity",
            Variant::Float(f64_from_f32(clean.physics.gravity)),
        ));

        // Settings conhecidos/desconhecidos: os que pertencem a application/
        // physics/rendering/layer_names/input vão para a seção correspondente;
        // os demais vão para [settings] preservando o caminho completo.
        let mut extra_app = Vec::new();
        let mut extra_physics = Vec::new();
        let mut extra_rendering = Vec::new();
        let mut extra_layer = Vec::new();
        let mut extra_input = Vec::new();
        let mut standalone = BTreeMap::new();
        for (path, value) in &clean.settings {
            if let Some(rest) = path.strip_prefix("application/") {
                if !matches!(
                    rest,
                    "config/name" | "run/main_scene" | "config/scenes" | "config/assets_dir"
                ) {
                    extra_app.push(Property::new(rest.to_string(), value.clone()));
                }
            } else if let Some(rest) = path.strip_prefix("physics/") {
                if rest != "3d/default_gravity" {
                    extra_physics.push(Property::new(rest.to_string(), value.clone()));
                }
            } else if let Some(rest) = path.strip_prefix("rendering/") {
                if !clean.rendering.contains_key(rest) {
                    extra_rendering.push(Property::new(rest.to_string(), value.clone()));
                }
            } else if let Some(rest) = path.strip_prefix("layer_names/") {
                if !clean.layer_names.contains_key(rest) {
                    extra_layer.push(Property::new(rest.to_string(), value.clone()));
                }
            } else if let Some(rest) = path.strip_prefix("input/") {
                if !clean.input_map.contains_key(rest) {
                    extra_input.push(Property::new(rest.to_string(), value.clone()));
                }
            } else {
                standalone.insert(path.clone(), value.clone());
            }
        }
        if !extra_app.is_empty() {
            // insere depois das propriedades conhecidas da aplicação
            if let Some(s) = doc.sections.iter_mut().find(|s| s.kind == "application") {
                s.properties.extend(extra_app);
            }
        }
        if !extra_input.is_empty() {
            if let Some(s) = doc.sections.iter_mut().find(|s| s.kind == "input") {
                s.properties.extend(extra_input);
            } else {
                let mut sec = Section::new("input");
                sec.properties.extend(extra_input);
                doc.sections.push(sec);
            }
        }
        if !extra_layer.is_empty() {
            if let Some(s) = doc.sections.iter_mut().find(|s| s.kind == "layer_names") {
                s.properties.extend(extra_layer);
            } else {
                let mut sec = Section::new("layer_names");
                sec.properties.extend(extra_layer);
                doc.sections.push(sec);
            }
        }
        if !extra_rendering.is_empty() {
            if let Some(s) = doc.sections.iter_mut().find(|s| s.kind == "rendering") {
                s.properties.extend(extra_rendering);
            } else {
                let mut sec = Section::new("rendering");
                sec.properties.extend(extra_rendering);
                doc.sections.push(sec);
            }
        }
        physics.properties.extend(extra_physics);
        doc.sections.push(physics);

        let mut meta = Section::new("meta");
        meta.properties
            .push(Property::new("data", Variant::from_json(&clean.meta)));
        doc.sections.push(meta);

        if !standalone.is_empty() {
            let mut sec = Section::new("settings");
            for (k, v) in standalone {
                sec.properties.push(Property::new(k, v));
            }
            doc.sections.push(sec);
        }
        for extra in &clean.extra_sections {
            doc.sections.push(extra.clone());
        }
        Ok(doc.format())
    }

    /// Serializa o projeto com indentação (JSON legado/compatibilidade).
    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// Grava o `.tanima` no formato texto novo, atomicamente.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_text()?;
        write_atomic(path, &text)
    }

    /// Lê uma configuração por caminho (`application/config/name`,
    /// `physics/3d/default_gravity`, `autoload/Player`, `input/pular`, ...).
    pub fn get_setting(&self, path: &str) -> Option<Variant> {
        match path {
            "application/config/name" => Some(Variant::String(self.name.clone())),
            "application/run/main_scene" => Some(Variant::String(self.main_scene.clone())),
            "application/config/scenes" => Some(Variant::PackedStringArray(self.scenes.clone())),
            "application/config/assets_dir" => Some(Variant::String(self.assets_dir.clone())),
            "physics/3d/default_gravity" => {
                Some(Variant::Float(f64_from_f32(self.physics.gravity)))
            }
            _ => {
                if let Some(name) = path.strip_prefix("autoload/") {
                    return self.autoloads.get(name).cloned().map(Variant::String);
                }
                if let Some(name) = path.strip_prefix("input/") {
                    return self.input_map.get(name).cloned();
                }
                if let Some(name) = path.strip_prefix("layer_names/") {
                    return self.layer_names.get(name).cloned();
                }
                if let Some(name) = path.strip_prefix("rendering/") {
                    return self.rendering.get(name).cloned();
                }
                self.settings.get(path).cloned()
            }
        }
    }

    /// Define uma configuração por caminho, mantendo os campos sincronizados.
    /// Valores inválidos para campos conhecidos retornam `Err` sem modificar o
    /// projeto.
    pub fn set_setting(&mut self, path: &str, value: Variant) -> Result<(), String> {
        if path.trim().is_empty() {
            return Err("caminho de configuração vazio".into());
        }
        match path {
            "application/config/name" => {
                let Variant::String(s) = value else {
                    return Err(format!(
                        "application/config/name espera String, veio {}",
                        value.type_name()
                    ));
                };
                if s.trim().is_empty() {
                    return Err("application/config/name não pode ser vazio".into());
                }
                self.name = s;
                Ok(())
            }
            "application/run/main_scene" => {
                let Variant::String(s) = value else {
                    return Err(format!(
                        "application/run/main_scene espera String, veio {}",
                        value.type_name()
                    ));
                };
                let rel = from_res_path(&s);
                if safe_relative(&rel).is_none() {
                    return Err(format!(
                        "application/run/main_scene inválido (use caminho relativo seguro): {s:?}"
                    ));
                }
                self.main_scene = rel;
                if !self.scenes.contains(&self.main_scene) {
                    self.scenes.insert(0, self.main_scene.clone());
                }
                Ok(())
            }
            "application/config/scenes" => {
                let mut list =
                    variant_string_list(&value, "application/config/scenes").map_err(|e| {
                        e.replace("application/config/scenes", "application/config/scenes")
                    })?;
                for s in &mut list {
                    *s = from_res_path(s);
                    if safe_relative(s).is_none() {
                        return Err(format!(
                            "application/config/scenes contém caminho inválido: {s:?}"
                        ));
                    }
                }
                if list.is_empty() {
                    return Err("application/config/scenes não pode ser vazio".into());
                }
                if !list.contains(&self.main_scene) {
                    list.insert(0, self.main_scene.clone());
                }
                self.scenes = list;
                Ok(())
            }
            "application/config/assets_dir" => {
                let Variant::String(s) = value else {
                    return Err(format!(
                        "application/config/assets_dir espera String, veio {}",
                        value.type_name()
                    ));
                };
                let rel = from_res_path(&s);
                if safe_relative(&rel).is_none() {
                    return Err(format!("application/config/assets_dir inválido: {s:?}"));
                }
                self.assets_dir = rel;
                Ok(())
            }
            "physics/3d/default_gravity" => {
                let Some(g) = value.as_f64() else {
                    return Err(format!(
                        "physics/3d/default_gravity espera número, veio {}",
                        value.type_name()
                    ));
                };
                if !g.is_finite() || !(g as f32).is_finite() {
                    return Err("physics/3d/default_gravity deve ser finito".into());
                }
                self.physics.gravity = g as f32;
                Ok(())
            }
            _ => {
                if let Some(name) = path.strip_prefix("autoload/") {
                    if name.trim().is_empty() {
                        return Err("autoload sem nome".into());
                    }
                    let Variant::String(s) = &value else {
                        return Err(format!(
                            "autoload/{name} espera String, veio {}",
                            value.type_name()
                        ));
                    };
                    let raw = s.strip_prefix('*').unwrap_or(s);
                    let rel = from_res_path(raw);
                    if safe_relative(&rel).is_none() {
                        return Err(format!("autoload/{name} com caminho inválido: {s:?}"));
                    }
                    self.autoloads.insert(name.to_string(), s.clone());
                    return Ok(());
                }
                if let Some(name) = path.strip_prefix("input/") {
                    validate_variant(&value)?;
                    self.input_map.insert(name.to_string(), value);
                    return Ok(());
                }
                if let Some(name) = path.strip_prefix("layer_names/") {
                    validate_variant(&value)?;
                    self.layer_names.insert(name.to_string(), value);
                    return Ok(());
                }
                if let Some(name) = path.strip_prefix("rendering/") {
                    validate_variant(&value)?;
                    self.rendering.insert(name.to_string(), value);
                    return Ok(());
                }
                validate_variant(&value)?;
                if path == "application/config/features" {
                    self.settings.insert(path.to_string(), value);
                    return Ok(());
                }
                self.settings.insert(path.to_string(), value);
                Ok(())
            }
        }
    }

    /// Resolve um caminho relativo do projeto (raiz ou `assets_dir`).
    pub fn resolve(&self, root: &Path, rel: &str) -> Option<PathBuf> {
        resolve_existing(root, &self.assets_dir, rel)
    }
}

fn variant_string_list(value: &Variant, field: &str) -> Result<Vec<String>, String> {
    match value {
        Variant::PackedStringArray(items) => Ok(items.clone()),
        Variant::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Variant::String(s) | Variant::NodePath(s) => out.push(s.clone()),
                    outro => {
                        return Err(format!(
                            "{field} espera lista de strings, veio {}",
                            outro.type_name()
                        ))
                    }
                }
            }
            Ok(out)
        }
        outro => Err(format!(
            "{field} espera PackedStringArray, veio {}",
            outro.type_name()
        )),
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
/// Aceita o prefixo `res://` e o remove.
pub fn safe_relative(rel: &str) -> Option<PathBuf> {
    let norm = rel.strip_prefix("res://").unwrap_or(rel).replace('\\', "/");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texto_roundtrip_e_secoes_desconhecidas() {
        let mut p = Project::new("Meu Jogo");
        p.scenes = vec!["cenas/main.tcena".into(), "cenas/extra.tcena".into()];
        p.meta = serde_json::json!({"autor": "teste", "n": 1});
        p.set_setting(
            "application/config/features",
            Variant::PackedStringArray(vec!["4.3".into()]),
        )
        .unwrap();
        p.set_setting(
            "autoload/Player",
            Variant::String("*res://scripts/player.tscript".into()),
        )
        .unwrap();
        p.set_setting(
            "input/pular",
            Variant::Dictionary(BTreeMap::from([("deadzone".into(), Variant::Float(0.5))])),
        )
        .unwrap();
        p.set_setting(
            "layer_names/3d_physics/layer_1",
            Variant::String("mundo".into()),
        )
        .unwrap();
        p.set_setting(
            "rendering/renderer/rendering_method",
            Variant::String("mobile".into()),
        )
        .unwrap();
        p.set_setting("custom/chave", Variant::Int(7)).unwrap();
        assert_eq!(p.physics.gravity, 9.8);
        assert_eq!(
            p.get_setting("application/config/name"),
            Some(Variant::String("Meu Jogo".into()))
        );
        assert_eq!(
            p.get_setting("physics/3d/default_gravity"),
            Some(Variant::Float(9.8))
        );
        assert_eq!(p.get_setting("custom/chave"), Some(Variant::Int(7)));

        let text = p.to_text().unwrap();
        assert!(text.starts_with("[tanima format=2 uid=\"uid://"));
        assert!(text.contains("[autoload]\nPlayer = \"*res://scripts/player.tscript\""));
        assert!(text.contains("3d/default_gravity = 9.8"));
        assert!(text.contains("[layer_names]"));
        let back = Project::from_text(&text).unwrap();
        assert_eq!(back, p);
        assert_eq!(back.to_text().unwrap(), text);
    }

    #[test]
    fn json_legado_migra_e_preserva_meta() {
        let legado = r#"{"format":"anima.projeto","version":1,"name":"x","main_scene":"cenas/outra.tcena","meta":{"origem":"godot"}}"#;
        let p = Project::from_json(legado).unwrap();
        assert_eq!(p.version, 2);
        assert_eq!(p.name, "x");
        assert_eq!(p.main_scene, "cenas/outra.tcena");
        assert_eq!(p.scenes, vec!["cenas/outra.tcena".to_string()]);
        assert_eq!(p.meta, serde_json::json!({"origem": "godot"}));
        assert!(Uid::is_valid(p.uid.as_str()));
        assert!(Project::from_json(r#"{"format":"x","version":1}"#).is_err());
        assert!(Project::from_json(r#"{"format":"anima.projeto","version":99}"#).is_err());
    }

    #[test]
    fn set_setting_invalido_nao_corrompe() {
        let mut p = Project::new("x");
        let before = p.clone();
        assert!(p
            .set_setting("application/config/name", Variant::Int(1))
            .is_err());
        assert!(p
            .set_setting(
                "application/run/main_scene",
                Variant::String("../fora.tcena".into())
            )
            .is_err());
        assert!(p
            .set_setting("physics/3d/default_gravity", Variant::String("x".into()))
            .is_err());
        assert!(p
            .set_setting(
                "autoload/X",
                Variant::String("*res://../fora.tscript".into())
            )
            .is_err());
        assert_eq!(p, before);
        assert!(p
            .set_setting(
                "application/run/main_scene",
                Variant::String("res://cenas/x.tcena".into())
            )
            .is_ok());
        assert_eq!(p.main_scene, "cenas/x.tcena");
        assert!(p.scenes.contains(&"cenas/x.tcena".to_string()));
        assert!(p
            .set_setting("physics/3d/default_gravity", Variant::Float(3.5))
            .is_ok());
        assert_eq!(p.physics.gravity, 3.5);
    }

    #[test]
    fn erro_claro_para_tcena_no_lugar_de_tanima() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("cena.tanima");
        std::fs::write(&path, "[tcena format=2 uid=\"uid://x\"]\n").unwrap();
        let err = Project::load(&path).unwrap_err();
        assert!(err.contains("cena"), "{err}");
    }

    #[test]
    fn secoes_desconhecidas_ida_e_volta() {
        let text = "[tanima format=2 uid=\"uid://abc\"]\n[application]\nconfig/name=\"A\"\n[extra_coisa foo=1]\nbar = Vector3(1, 2, 3)\n";
        let p = Project::from_text(text).unwrap();
        assert_eq!(p.extra_sections.len(), 1);
        let out = p.to_text().unwrap();
        assert!(out.contains("[extra_coisa foo=1]"));
        let back = Project::from_text(&out).unwrap();
        assert_eq!(back, p);
    }
}
