//! Recursos tipados (`.trec`), referências externas/embutidas e o
//! `ResourceLoader`/`ResourceSaver` com cache e índice de UID.
//!
//! Formato texto `.trec`:
//!
//! ```text
//! [trec format=1 uid="uid://..." type="Material"]
//! name = "parede"
//! albedo = Color(0.2, 0.3, 0.8, 1.0)
//! [ext_resource type="Texture" path="res://texturas/ladrilho.png" id="tex_1"]
//! albedo_texture = ExtResource("tex_1")
//! [sub_resource type="BoxMesh" id="Box_1"]
//! size = Vector3(1, 1, 1)
//! ```
//!
//! `.tmat` é alias legado de Material: aceita JSON antigo
//! (`format:"anima.material"`) e texto tipado; ao salvar, grava texto tipado
//! mesmo mantendo a extensão `.tmat`.
//!
//! O `ResourceLoader` resolve por caminho (`load`) ou por UID
//! (`load_by_uid`, varrendo o projeto quando necessário), preserva o UID ao
//! mover/renomear (`rename_path`) e aceita fallback por caminho quando o UID
//! falta (`resolve_uid_or_path`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::doc::{write_atomic, Document, Property, Section};
use super::project::safe_relative;
use super::uid::Uid;
use super::variant::Variant;

pub const FORMAT: &str = "anima.resource";
pub const VERSION: u32 = 1;
pub const MATERIAL_TYPE: &str = "Material";

fn default_format() -> String {
    FORMAT.to_string()
}
fn default_version() -> u32 {
    VERSION
}
fn default_resource_uid() -> Uid {
    Uid::from_seed("resource", "resource")
}
fn default_type() -> String {
    "Resource".to_string()
}

/// Converte um caminho relativo (`materiais/parede.tmat`) em `res://...`.
pub fn to_res_path(rel: &str) -> String {
    if rel.starts_with("res://") {
        rel.to_string()
    } else {
        format!("res://{}", rel.replace('\\', "/"))
    }
}

/// Converte `res://...` em caminho relativo sem prefixo e com `/`.
pub fn from_res_path(s: &str) -> String {
    s.strip_prefix("res://").unwrap_or(s).replace('\\', "/")
}

/// Recurso externo referenciado por id em um cena/recurso.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtResource {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default)]
    pub type_: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub uid: Option<Uid>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, Variant>,
}

impl ExtResource {
    pub fn new(
        id: impl Into<String>,
        type_: impl Into<String>,
        path: Option<String>,
        uid: Option<Uid>,
    ) -> ExtResource {
        ExtResource {
            id: id.into(),
            type_: type_.into(),
            path: path.map(|p| from_res_path(&p)),
            uid,
            properties: BTreeMap::new(),
        }
    }

    /// Caminho relativo normalizado (sem `res://`).
    pub fn relative_path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// Caminho no formato `res://...` quando houver.
    pub fn res_path(&self) -> Option<String> {
        self.path.as_deref().map(to_res_path)
    }
}

/// Sub-recurso embutido (malha, material, ambiente...) referenciado por id.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct SubResource {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default)]
    pub type_: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub uid: Option<Uid>,
    #[serde(default)]
    pub properties: BTreeMap<String, Variant>,
}

impl SubResource {
    pub fn new(id: impl Into<String>, type_: impl Into<String>) -> SubResource {
        SubResource {
            id: id.into(),
            type_: type_.into(),
            path: None,
            uid: None,
            properties: BTreeMap::new(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Variant> {
        self.properties.get(key)
    }

    pub fn set(&mut self, key: impl Into<String>, value: Variant) {
        self.properties.insert(key.into(), value);
    }
}

/// Documento genérico de recurso (`.trec`, também usado para `.tmat`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResourceDoc {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_resource_uid")]
    pub uid: Uid,
    #[serde(rename = "type", default = "default_type")]
    pub type_: String,
    #[serde(default)]
    pub properties: BTreeMap<String, Variant>,
    #[serde(default)]
    pub ext_resources: Vec<ExtResource>,
    #[serde(default)]
    pub sub_resources: Vec<SubResource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_sections: Vec<Section>,
}

impl Default for ResourceDoc {
    fn default() -> Self {
        ResourceDoc {
            format: default_format(),
            version: default_version(),
            uid: default_resource_uid(),
            type_: default_type(),
            properties: BTreeMap::new(),
            ext_resources: Vec::new(),
            sub_resources: Vec::new(),
            extra_sections: Vec::new(),
        }
    }
}

impl ResourceDoc {
    pub fn new(type_: impl Into<String>) -> ResourceDoc {
        let type_ = type_.into();
        let uid = Uid::generate("resource", &type_);
        ResourceDoc {
            uid,
            type_,
            ..ResourceDoc::default()
        }
    }

    pub fn with_uid(mut self, uid: Uid) -> ResourceDoc {
        self.uid = uid;
        self
    }

    pub fn get(&self, key: &str) -> Option<&Variant> {
        self.properties.get(key)
    }

    pub fn set(&mut self, key: impl Into<String>, value: Variant) -> Option<Variant> {
        self.properties.insert(key.into(), value)
    }

    pub fn remove(&mut self, key: &str) -> Option<Variant> {
        self.properties.remove(key)
    }

    pub fn ext_resource(&self, id: &str) -> Option<&ExtResource> {
        self.ext_resources.iter().find(|r| r.id == id)
    }

    pub fn sub_resource(&self, id: &str) -> Option<&SubResource> {
        self.sub_resources.iter().find(|r| r.id == id)
    }

    pub fn normalize(&mut self) {
        if self.format.is_empty() {
            self.format = FORMAT.to_string();
        }
        if self.version == 0 {
            self.version = VERSION;
        }
        if self.type_.trim().is_empty() {
            self.type_ = default_type();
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
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!(
                "formato de recurso inválido: esperado \"{FORMAT}\", veio \"{}\"",
                self.format
            ));
        }
        if self.version != VERSION && self.version != 0 {
            return Err(format!(
                "versão de recurso não suportada: {} (esperado {VERSION})",
                self.version
            ));
        }
        self.uid.validate()?;
        if self.type_.trim().is_empty() {
            return Err("recurso sem type".into());
        }
        validate_variant(&Variant::Dictionary(self.properties.clone()))?;
        let mut ids = std::collections::HashSet::new();
        for ext in &self.ext_resources {
            if ext.id.trim().is_empty() {
                return Err("ext_resource sem id".into());
            }
            if !ids.insert(ext.id.as_str()) {
                return Err(format!("id de ext_resource duplicado: \"{}\"", ext.id));
            }
            if ext.type_.trim().is_empty() {
                return Err(format!("ext_resource \"{}\" sem type", ext.id));
            }
            if let Some(path) = &ext.path {
                if safe_relative(path).is_none() {
                    return Err(format!(
                        "caminho inseguro no ext_resource \"{}\": {path:?}",
                        ext.id
                    ));
                }
            }
        }
        for sub in &self.sub_resources {
            if sub.id.trim().is_empty() {
                return Err("sub_resource sem id".into());
            }
            if !ids.insert(sub.id.as_str()) {
                return Err(format!("id de sub_resource duplicado: \"{}\"", sub.id));
            }
            if sub.type_.trim().is_empty() {
                return Err(format!("sub_resource \"{}\" sem type", sub.id));
            }
            validate_variant(&Variant::Dictionary(sub.properties.clone()))?;
        }
        Ok(())
    }

    pub fn from_text(text: &str) -> Result<ResourceDoc, String> {
        let doc = Document::parse(text).map_err(|e| format!("recurso inválido: {e}"))?;
        let Some(main) = doc.sections.first() else {
            return Err("recurso vazio".into());
        };
        if main.kind != "trec" && main.kind != "tmat" {
            return Err(format!(
                "formato de recurso inválido: esperado [trec ...], veio [{} ...]",
                main.kind
            ));
        }
        let mut out = ResourceDoc::default();
        if let Some(fmt) = main.attr("format") {
            match fmt {
                Variant::Int(i) => out.version = u32::try_from(*i).unwrap_or(0),
                Variant::String(s) if s == FORMAT => out.format = s.clone(),
                Variant::String(s) => {
                    return Err(format!("formato de recurso inválido no cabeçalho: {s:?}"))
                }
                outro => {
                    return Err(format!(
                        "atributo format inválido no recurso: {}",
                        outro.type_name()
                    ))
                }
            }
        } else if let Some(v) = main.attr_i64("version") {
            out.version = u32::try_from(v).unwrap_or(0);
        }
        out.type_ = match main.attr_str("type") {
            Some(t) if !t.trim().is_empty() => t.to_string(),
            _ if main.kind == "tmat" => MATERIAL_TYPE.to_string(),
            _ => return Err("recurso sem atributo type no cabeçalho".into()),
        };
        out.uid = match main.attr_str("uid") {
            Some(uid) if !uid.trim().is_empty() => Uid::parse(uid)?,
            _ => Uid::from_seed("resource", &format!("{}|{}", main.kind, out.type_)),
        };
        for prop in &main.properties {
            out.properties.insert(prop.name.clone(), prop.value.clone());
        }
        for sec in doc.sections.iter().skip(1) {
            match sec.kind.as_str() {
                "ext_resource" => out.ext_resources.push(parse_ext_resource(sec)?),
                "sub_resource" => out.sub_resources.push(parse_sub_resource(sec)?),
                _ => out.extra_sections.push(sec.clone()),
            }
        }
        out.normalize();
        out.validate()?;
        Ok(out)
    }

    pub fn to_text(&self) -> Result<String, String> {
        self.clone().normalize();
        self.validate()?;
        let mut doc = Document::default();
        let mut main = Section::with_attrs(
            "trec",
            vec![
                Property::new("format", Variant::Int(i64::from(self.version))),
                Property::new("uid", Variant::String(self.uid.to_string())),
                Property::new("type", Variant::String(self.type_.clone())),
            ],
        );
        for (k, v) in &self.properties {
            main.properties.push(Property::new(k.clone(), v.clone()));
        }
        doc.sections.push(main);
        for ext in &self.ext_resources {
            doc.sections.push(ext_to_section(ext));
        }
        for sub in &self.sub_resources {
            doc.sections.push(sub_to_section(sub));
        }
        for extra in &self.extra_sections {
            doc.sections.push(extra.clone());
        }
        Ok(doc.format())
    }

    pub fn load(path: &Path) -> Result<ResourceDoc, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler o recurso {}: {e}", path.display()))?;
        let trimmed = text.trim_start();
        let mut doc = if trimmed.starts_with('{') {
            let value: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| format!("recurso inválido em {}: {e}", path.display()))?;
            if value.get("format").and_then(|v| v.as_str()) == Some(super::material::FORMAT) {
                let mat = super::material::Material::from_json(&text)?;
                let mut d = mat.to_resource_doc();
                if value.get("uid").is_none() {
                    d.uid = Uid::from_seed("material", &path.to_string_lossy());
                }
                d
            } else {
                let mut d: ResourceDoc = serde_json::from_str(&text)
                    .map_err(|e| format!("recurso inválido em {}: {e}", path.display()))?;
                if value.get("uid").is_none() {
                    d.uid = Uid::from_seed("resource", &path.to_string_lossy());
                }
                d.normalize();
                d
            }
        } else if trimmed.starts_with("[trec") || trimmed.starts_with("[tmat") {
            ResourceDoc::from_text(&text)
                .map_err(|e| format!("recurso inválido em {}: {e}", path.display()))?
        } else {
            return Err(format!(
                "recurso inválido em {}: esperado [trec ...] ou JSON legado",
                path.display()
            ));
        };
        doc.normalize();
        doc.validate()?;
        Ok(doc)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_text()?;
        write_atomic(path, &text)
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn from_json(text: &str) -> Result<ResourceDoc, String> {
        let mut doc: ResourceDoc =
            serde_json::from_str(text).map_err(|e| format!("recurso inválido: {e}"))?;
        doc.normalize();
        doc.validate()?;
        Ok(doc)
    }
}

fn parse_ext_resource(sec: &Section) -> Result<ExtResource, String> {
    let id = sec
        .attr_str("id")
        .ok_or_else(|| "ext_resource sem atributo id".to_string())?
        .to_string();
    let type_ = sec.attr_str("type").unwrap_or("").to_string();
    let path = sec
        .attr_str("path")
        .map(from_res_path)
        .or_else(|| sec.property_str("path").map(from_res_path));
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

fn parse_sub_resource(sec: &Section) -> Result<SubResource, String> {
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

pub(crate) fn validate_variant(v: &Variant) -> Result<(), String> {
    match v {
        Variant::Float(f) if !f.is_finite() => Err("valor float não finito".into()),
        Variant::Vector2(a) if !a.iter().all(|x| x.is_finite()) => Err("Vector2 não finito".into()),
        Variant::Vector3(a) if !a.iter().all(|x| x.is_finite()) => Err("Vector3 não finito".into()),
        Variant::Vector4(a) | Variant::Color(a) | Variant::Quaternion(a)
            if !a.iter().all(|x| x.is_finite()) =>
        {
            Err("vetor/cor não finito".into())
        }
        Variant::Transform3D(t) => {
            for row in t.basis {
                if !row.iter().all(|x| x.is_finite()) {
                    return Err("Transform3D não finito".into());
                }
            }
            if !t.origin.iter().all(|x| x.is_finite()) {
                return Err("Transform3D não finito".into());
            }
            Ok(())
        }
        Variant::Array(items) => {
            for item in items {
                validate_variant(item)?;
            }
            Ok(())
        }
        Variant::Dictionary(map) => {
            for v in map.values() {
                validate_variant(v)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Converte uma cena carregada em `ResourceDoc` (tipo `Scene`) para o cache
/// unificado do `ResourceLoader`.
pub fn resource_doc_from_scene(cena: &super::cena::Cena) -> ResourceDoc {
    let mut props = BTreeMap::new();
    props.insert("name".into(), Variant::String(cena.name.clone()));
    props.insert("nodes".into(), Variant::Int(cena.nodes.len() as i64));
    if let Some(root) = &cena.root {
        props.insert("root".into(), Variant::String(root.clone()));
    }
    ResourceDoc {
        format: FORMAT.to_string(),
        version: VERSION,
        uid: cena.uid.clone(),
        type_: "Scene".to_string(),
        properties: props,
        ext_resources: cena.ext_resources.clone(),
        sub_resources: cena.sub_resources.clone(),
        extra_sections: cena.extra_sections.clone(),
    }
}

/// Converte um script em `ResourceDoc` (tipo `Script`).
pub fn resource_doc_from_script(script: &super::script::ScriptDoc) -> ResourceDoc {
    script.to_resource_doc()
}

/// Converte um sidecar de importação em `ResourceDoc` (tipo `Import`).
pub fn resource_doc_from_import(import: &super::import::ImportSidecar) -> ResourceDoc {
    import.to_resource_doc()
}

/// Carrega qualquer arquivo de recurso conhecido do motor como `ResourceDoc`.
pub fn load_resource_document(path: &Path) -> Result<ResourceDoc, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "tcena" => {
            let cena = super::cena::Cena::load(path)?;
            Ok(resource_doc_from_scene(&cena))
        }
        "tscript" => {
            let script = super::script::ScriptDoc::load(path)?;
            Ok(resource_doc_from_script(&script))
        }
        "timport" => {
            let import = super::import::ImportSidecar::load(path)?;
            Ok(resource_doc_from_import(&import))
        }
        "trec" | "tmat" => ResourceDoc::load(path),
        _ => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("não consegui ler o recurso {}: {e}", path.display()))?;
            let trimmed = text.trim_start();
            if trimmed.starts_with("[trec") || trimmed.starts_with("[tmat") {
                ResourceDoc::from_text(&text)
                    .map_err(|e| format!("recurso inválido em {}: {e}", path.display()))
            } else if trimmed.starts_with('{') {
                ResourceDoc::load(path)
            } else {
                Err(format!(
                    "recurso não suportado em {} (extensão .{ext})",
                    path.display()
                ))
            }
        }
    }
}

/// Extrai o UID de um texto de recurso/cena/script/import (cabeçalho de seção
/// ou JSON legado) sem carregar o arquivo inteiro.
pub fn extract_uid_from_text(text: &str) -> Option<Uid> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') {
        let value: serde_json::Value = serde_json::from_str(trimmed).ok()?;
        let uid = value.get("uid")?.as_str()?;
        return Uid::parse(uid).ok();
    }
    for line in trimmed.lines() {
        let t = line.trim_start();
        if t.starts_with('[') {
            if let Some(uid) = extract_uid_attr(t) {
                if let Ok(u) = Uid::parse(&uid) {
                    return Some(u);
                }
            }
        }
    }
    None
}

fn extract_uid_attr(header: &str) -> Option<String> {
    let idx = header.find("uid=")?;
    let rest = &header[idx + 4..];
    let mut chars = rest.chars();
    match chars.next()? {
        '"' => {
            let mut out = String::new();
            let mut esc = false;
            for c in chars {
                if esc {
                    out.push(c);
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    return Some(out);
                } else {
                    out.push(c);
                }
            }
            None
        }
        '\'' => {
            let end = chars.take_while(|c| *c != '\'').collect();
            Some(end)
        }
        _ => {
            let end: String = rest
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != ']')
                .collect();
            (!end.is_empty()).then_some(end)
        }
    }
}

/// Cache + índice de UID de recursos do projeto.
pub struct ResourceLoader {
    root: PathBuf,
    cache: HashMap<PathBuf, Arc<ResourceDoc>>,
    uid_index: HashMap<Uid, PathBuf>,
}

impl ResourceLoader {
    pub fn new(root: PathBuf) -> ResourceLoader {
        ResourceLoader {
            root,
            cache: HashMap::new(),
            uid_index: HashMap::new(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn resolve_path(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            let candidate = self.root.join(path);
            if candidate.exists() || !path.exists() {
                candidate
            } else {
                path.to_path_buf()
            }
        }
    }

    fn key_of(path: &Path) -> PathBuf {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    }

    fn resolve_relative_path(&self, rel: &str) -> Result<PathBuf, String> {
        let raw = from_res_path(rel);
        let p = Path::new(&raw);
        if p.is_absolute() {
            return p
                .canonicalize()
                .map_err(|e| format!("recurso não encontrado {}: {e}", p.display()));
        }
        let safe =
            safe_relative(&raw).ok_or_else(|| format!("caminho de recurso inválido: {rel:?}"))?;
        let candidate = self.root.join(&safe);
        if candidate.is_file() {
            return candidate
                .canonicalize()
                .map_err(|e| format!("não consegui resolver {}: {e}", candidate.display()));
        }
        // fallback: talvez o caminho já inclua o assets_dir ou seja relativo ao cwd
        if Path::new(&raw).is_file() {
            return Path::new(&raw)
                .canonicalize()
                .map_err(|e| format!("não consegui resolver {}: {e}", raw));
        }
        Err(format!(
            "recurso não encontrado: {rel} (raiz {})",
            self.root.display()
        ))
    }

    /// Carrega e memoiza um arquivo de recurso (`.trec`, `.tmat`, `.tcena`,
    /// `.tscript`, `.timport`).
    pub fn load(&mut self, path: &Path) -> Result<Arc<ResourceDoc>, String> {
        let resolved = self.resolve_path(path);
        if !resolved.is_file() {
            return Err(format!("recurso não encontrado: {}", resolved.display()));
        }
        let key = Self::key_of(&resolved);
        if let Some(hit) = self.cache.get(&key) {
            return Ok(hit.clone());
        }
        let doc = load_resource_document(&resolved)?;
        let arc = Arc::new(doc);
        self.cache.insert(key.clone(), arc.clone());
        self.uid_index.insert(arc.uid.clone(), key);
        Ok(arc)
    }

    /// Carrega por UID: primeiro cache/índice, depois varre a raiz do projeto.
    pub fn load_by_uid(&mut self, uid: &str) -> Result<(PathBuf, Arc<ResourceDoc>), String> {
        let parsed = Uid::parse(uid)?;
        let cached = self
            .cache
            .iter()
            .find(|(_, d)| d.uid == parsed)
            .map(|(p, d)| (p.clone(), d.clone()));
        if let Some((path, doc)) = cached {
            // Se o arquivo foi movido fora do loader (fs::rename), o cache
            // antigo não vale mais: invalida e procura de novo na raiz.
            if path.is_file() {
                return Ok((path, doc));
            }
            self.cache.remove(&path);
        }
        if let Some(path) = self.uid_index.get(&parsed).cloned() {
            if path.is_file() {
                if let Ok(doc) = self.load(&path) {
                    if doc.uid == parsed {
                        return Ok((Self::key_of(&path), doc));
                    }
                }
            }
            self.uid_index.remove(&parsed);
        }
        // Sempre revarre quando não achou no cache/índice (cobre arquivo
        // renomeado manualmente depois de uma indexação antiga).
        self.uid_index.remove(&parsed);
        self.scan_index()?;
        let Some(path) = self.uid_index.get(&parsed).cloned() else {
            return Err(format!(
                "recurso com UID \"{parsed}\" não encontrado em {}",
                self.root.display()
            ));
        };
        let doc = self.load(&path)?;
        if doc.uid != parsed {
            return Err(format!(
                "índice de UID desatualizado para \"{parsed}\" ({})",
                path.display()
            ));
        }
        Ok((Self::key_of(&path), doc))
    }

    /// Resolve por UID com fallback para caminho (ex.: referência antiga sem UID).
    pub fn resolve_uid_or_path(
        &mut self,
        uid: Option<&str>,
        path: Option<&str>,
    ) -> Result<(PathBuf, Arc<ResourceDoc>), String> {
        let uid = uid.filter(|s| !s.trim().is_empty());
        let path = path.filter(|s| !s.trim().is_empty());
        let mut uid_err = None;
        if let Some(uid) = uid {
            match self.load_by_uid(uid) {
                Ok(found) => return Ok(found),
                Err(e) => uid_err = Some(e),
            }
        }
        if let Some(path) = path {
            let resolved = self.resolve_relative_path(path)?;
            let doc = self.load(&resolved)?;
            return Ok((Self::key_of(&resolved), doc));
        }
        Err(uid_err.unwrap_or_else(|| "referência sem UID e sem caminho".into()))
    }

    fn scan_index(&mut self) -> Result<(), String> {
        if !self.root.exists() {
            return Ok(());
        }
        let root = self.root.clone();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if path.is_dir() {
                    if name.starts_with('.') || name == "target" || name == "node_modules" {
                        continue;
                    }
                    stack.push(path);
                } else if path.is_file() {
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if !matches!(
                        ext.as_str(),
                        "trec" | "tmat" | "tcena" | "tscript" | "timport"
                    ) {
                        continue;
                    }
                    let Ok(text) = std::fs::read_to_string(&path) else {
                        continue;
                    };
                    if let Some(uid) = extract_uid_from_text(&text) {
                        let key = Self::key_of(&path);
                        self.uid_index.entry(uid).or_insert(key);
                    }
                }
            }
        }
        Ok(())
    }

    /// Move/renomeia um arquivo preservando o UID interno e atualizando cache/índice.
    pub fn rename_path(&mut self, old: &Path, new: &Path) -> Result<(), String> {
        let old_abs = self.resolve_path(old);
        if let Some(dir) = new.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
        }
        let new_abs = if new.is_absolute() {
            new.to_path_buf()
        } else {
            self.root.join(new)
        };
        let old_key = Self::key_of(&old_abs);
        let header_uid = std::fs::read_to_string(&old_abs)
            .ok()
            .and_then(|t| extract_uid_from_text(&t));
        std::fs::rename(&old_abs, &new_abs).map_err(|e| {
            format!(
                "não consegui mover {} -> {}: {e}",
                old_abs.display(),
                new_abs.display()
            )
        })?;
        let new_key = Self::key_of(&new_abs);
        if let Some(doc) = self.cache.remove(&old_key) {
            self.cache.insert(new_key.clone(), doc);
        }
        for p in self.uid_index.values_mut() {
            if *p == old_key {
                *p = new_key.clone();
            }
        }
        if let Some(uid) = header_uid {
            self.uid_index.insert(uid, new_key);
        }
        Ok(())
    }

    /// Salva um recurso atomicamente e atualiza cache e índice de UID.
    pub fn save(&mut self, doc: &ResourceDoc, path: &Path) -> Result<Arc<ResourceDoc>, String> {
        let target = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        let text = doc.to_text()?;
        write_atomic(&target, &text)?;
        let key = Self::key_of(&target);
        let arc = Arc::new(doc.clone());
        self.cache.insert(key.clone(), arc.clone());
        self.uid_index.insert(doc.uid.clone(), key);
        Ok(arc)
    }

    pub fn save_document(
        &mut self,
        doc: &ResourceDoc,
        path: &Path,
    ) -> Result<Arc<ResourceDoc>, String> {
        self.save(doc, path)
    }

    pub fn invalidate(&mut self, path: &Path) {
        let resolved = self.resolve_path(path);
        let key = Self::key_of(&resolved);
        self.cache.remove(&key);
        self.uid_index.retain(|_, p| *p != key);
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        self.uid_index.clear();
    }
}

/// Gravador de recursos: `save(doc, path)` atômico; com um `ResourceLoader`
/// também atualiza cache/UID e pode gravar `Material` convertendo para `.trec`.
pub struct ResourceSaver;

impl Default for ResourceSaver {
    fn default() -> Self {
        ResourceSaver
    }
}

impl ResourceSaver {
    pub fn new() -> ResourceSaver {
        ResourceSaver
    }

    pub fn save(doc: &ResourceDoc, path: &Path) -> Result<(), String> {
        let text = doc.to_text()?;
        write_atomic(path, &text)
    }

    pub fn save_with_loader(
        loader: &mut ResourceLoader,
        doc: &ResourceDoc,
        path: &Path,
    ) -> Result<Arc<ResourceDoc>, String> {
        loader.save(doc, path)
    }

    pub fn save_material(material: &super::material::Material, path: &Path) -> Result<(), String> {
        material.to_resource_doc().save(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trec_roundtrip_com_ext_e_sub_recursos() {
        let mut doc = ResourceDoc::new("Material");
        doc.set("name", Variant::String("parede".into()));
        doc.set("albedo", Variant::Color([0.2, 0.3, 0.8, 1.0]));
        doc.ext_resources.push(ExtResource::new(
            "tex_1",
            "Texture",
            Some("texturas/parede.png".into()),
            Some(Uid::from_seed("texture", "texturas/parede.png")),
        ));
        doc.set("albedo_texture", Variant::ExtResource("tex_1".into()));
        let mut sub = SubResource::new("Box_1", "BoxMesh");
        sub.set("size", Variant::Vector3([1.0, 2.0, 3.0]));
        doc.sub_resources.push(sub);
        let text = doc.to_text().unwrap();
        assert!(text.starts_with("[trec format=1 uid=\"uid://"));
        assert!(text.contains("[ext_resource type=\"Texture\" path=\"res://texturas/parede.png\""));
        assert!(text.contains("[sub_resource type=\"BoxMesh\" id=\"Box_1\"]"));
        let back = ResourceDoc::from_text(&text).unwrap();
        assert_eq!(back, doc);
        assert_eq!(back.to_text().unwrap(), text);
    }

    #[test]
    fn loader_cache_hit_uid_apos_renomear_fallback_e_erros() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir_all(root.join("materiais")).unwrap();
        let mut doc = ResourceDoc::new("Environment");
        doc.set("name", Variant::String("ceu".into()));
        let uid = doc.uid.clone();
        let old = root.join("materiais/ceu.trec");
        doc.save(&old).unwrap();
        let mut loader = ResourceLoader::new(root.to_path_buf());
        let a = loader.load(&old).unwrap();
        let b = loader.load(&old).unwrap();
        assert!(Arc::ptr_eq(&a, &b), "segunda carga deve vir do cache");
        assert_eq!(a.uid, uid);

        let (found_path, found) = loader.load_by_uid(uid.as_str()).unwrap();
        assert_eq!(found, a);
        assert_eq!(found_path, std::fs::canonicalize(&old).unwrap());

        let new = root.join("materiais/renomeado.trec");
        loader.rename_path(&old, &new).unwrap();
        assert!(!old.exists() && new.is_file());
        assert!(loader.load(&old).is_err());
        // cache/índice preservam o UID no novo caminho
        let (p2, doc2) = loader.load_by_uid(uid.as_str()).unwrap();
        assert_eq!(p2, std::fs::canonicalize(&new).unwrap());
        assert_eq!(doc2.uid, uid);
        assert_eq!(doc2.get("name"), Some(&Variant::String("ceu".into())));

        // clear força varredura da raiz e ainda encontra pelo UID
        loader.clear();
        let (p3, doc3) = loader.load_by_uid(uid.as_str()).unwrap();
        assert_eq!(p3, std::fs::canonicalize(&new).unwrap());
        assert_eq!(doc3.uid, uid);

        // mover manualmente (fs::rename) também é resolvido ao reescanear
        let newer = root.join("materiais/mais_novo.trec");
        std::fs::rename(&new, &newer).unwrap();
        let (p4, doc4) = loader.load_by_uid(uid.as_str()).unwrap();
        assert_eq!(p4, std::fs::canonicalize(&newer).unwrap());
        assert_eq!(doc4.uid, uid);

        // fallback por caminho quando o UID está ausente/errado
        let (_, via_path) = loader
            .resolve_uid_or_path(Some("uid://inexistente"), Some("materiais/mais_novo.trec"))
            .unwrap();
        assert_eq!(via_path.uid, uid);
        let (_, via_res) = loader
            .resolve_uid_or_path(None, Some("res://materiais/mais_novo.trec"))
            .unwrap();
        assert_eq!(via_res.uid, uid);
        assert!(loader
            .resolve_uid_or_path(None, Some("materiais/nao_existe.trec"))
            .is_err());

        // arquivo corrompido/ausente não dá panic
        let ruim = root.join("ruim.trec");
        std::fs::write(
            &ruim,
            "[trec format=1 uid=\"uid://x\" type=\"X\"]\nfoo = @\n",
        )
        .unwrap();
        assert!(loader.load(&ruim).is_err());
        assert!(loader.load(&root.join("ausente.trec")).is_err());
        assert!(loader.load_by_uid("nao-e-uid").is_err());
        assert!(loader.load_by_uid("uid://naoexiste").is_err());

        // ResourceSaver + loader atualizam cache/UID
        let mut doc2 = ResourceDoc::new("Material");
        doc2.set("name", Variant::String("m".into()));
        let saver_path = root.join("materiais/m.trec");
        let saved = ResourceSaver::save_with_loader(&mut loader, &doc2, &saver_path).unwrap();
        assert_eq!(saved.uid, doc2.uid);
        let hit = loader.load(&saver_path).unwrap();
        assert!(Arc::ptr_eq(&saved, &hit));
        ResourceSaver::save(&doc2, &root.join("materiais/m2.trec")).unwrap();
        assert!(root.join("materiais/m2.trec").is_file());
    }

    #[test]
    fn trec_erros_e_campos_desconhecidos() {
        assert!(ResourceDoc::from_text("[tcena]\n").is_err());
        assert!(ResourceDoc::from_text("[trec format=1 type=\"X\" uid=\"ruim\"]\n").is_err());
        let text =
            "[trec format=1 uid=\"uid://abc\" type=\"Custom\"]\nfoo = 1\n[extra_secao]\nbar = 2\n";
        let doc = ResourceDoc::from_text(text).unwrap();
        assert_eq!(doc.get("foo"), Some(&Variant::Int(1)));
        assert_eq!(doc.extra_sections.len(), 1);
        assert!(doc.to_text().unwrap().contains("[extra_secao]"));
    }
}
