//! Sidecar de importação (`.timport`), análogo ao `.import` do Godot.
//!
//! Registra a origem (`source`), o importador, as opções, o destino (`dest`),
//! um hash determinístico (FNV-1a 64 duplo sobre caminho + opções + conteúdo
//! do arquivo quando existe) e `needs_reimport`. O formato texto é:
//!
//! ```text
//! [timport format=1 uid="uid://..."]
//! source = "assets/texturas/grama.png"
//! importer = "Texture"
//! dest = "importados/grama.tres"
//! hash = "..."
//! needs_reimport = false
//! options = {"compress": true}
//! ```

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

use super::doc::{write_atomic, Document, Property, Section};
use super::project::safe_relative;
use super::resource::{from_res_path, ResourceDoc};
use super::uid::Uid;
use super::variant::Variant;

pub const FORMAT: &str = "anima.import";
pub const VERSION: u32 = 1;

fn default_import_uid() -> Uid {
    Uid::from_seed("import", "import")
}

/// Sidecar `.timport`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImportSidecar {
    #[serde(default = "default_import_uid")]
    pub uid: Uid,
    pub source: String,
    pub importer: String,
    #[serde(default)]
    pub options: BTreeMap<String, Variant>,
    #[serde(default)]
    pub dest: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub needs_reimport: bool,
}

impl ImportSidecar {
    /// Cria um sidecar novo para uma origem, calculando o hash determinístico
    /// (inclui o conteúdo do arquivo se `source` existir no diretório atual).
    pub fn for_source(
        source: impl Into<String>,
        importer: impl Into<String>,
        dest: impl Into<String>,
        options: BTreeMap<String, Variant>,
    ) -> ImportSidecar {
        let source = source.into();
        let file = std::fs::read(&source).ok();
        let hash = compute_hash(&source, &options, file.as_deref());
        ImportSidecar {
            uid: Uid::generate("import", &source),
            source,
            importer: importer.into(),
            options,
            dest: dest.into(),
            hash,
            needs_reimport: false,
        }
    }

    /// Como `for_source`, mas resolve `source` relativo a `root`.
    pub fn for_source_at(
        root: &Path,
        source: impl Into<String>,
        importer: impl Into<String>,
        dest: impl Into<String>,
        options: BTreeMap<String, Variant>,
    ) -> ImportSidecar {
        let source = source.into();
        let path = resolve_source_path(root, &source);
        let file = std::fs::read(path).ok();
        let hash = compute_hash(&source, &options, file.as_deref());
        ImportSidecar {
            uid: Uid::generate("import", &source),
            source,
            importer: importer.into(),
            options,
            dest: dest.into(),
            hash,
            needs_reimport: false,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        self.uid.validate()?;
        if self.source.trim().is_empty() {
            return Err("import sem source".into());
        }
        if self.importer.trim().is_empty() {
            return Err("import sem importer".into());
        }
        if !self.dest.trim().is_empty() && safe_relative(&self.dest).is_none() {
            return Err(format!("dest inválido no import: {:?}", self.dest));
        }
        super::resource::validate_variant(&Variant::Dictionary(self.options.clone()))?;
        Ok(())
    }

    /// Hash atual da origem no diretório atual.
    pub fn current_hash(&self) -> String {
        let path = resolve_source_path(Path::new("."), &self.source);
        let file = std::fs::read(path).ok();
        compute_hash(&self.source, &self.options, file.as_deref())
    }

    /// Hash atual da origem relativo a `root`.
    pub fn current_hash_at(&self, root: &Path) -> String {
        let path = resolve_source_path(root, &self.source);
        let file = std::fs::read(path).ok();
        compute_hash(&self.source, &self.options, file.as_deref())
    }

    /// Recalcula o hash no diretório atual; marca `needs_reimport` se mudou.
    pub fn check_reimport(&mut self) -> bool {
        self.check_reimport_at(Path::new("."))
    }

    /// Recalcula o hash relativo a `root`; marca `needs_reimport` se mudou.
    pub fn check_reimport_at(&mut self, root: &Path) -> bool {
        let atual = self.current_hash_at(root);
        if atual != self.hash {
            self.needs_reimport = true;
        }
        self.needs_reimport
    }

    pub fn from_text(text: &str) -> Result<ImportSidecar, String> {
        let doc = Document::parse(text).map_err(|e| format!("import inválido: {e}"))?;
        let Some(main) = doc.sections.first() else {
            return Err("import vazio".into());
        };
        if main.kind != "timport" {
            return Err(format!(
                "formato de import inválido: esperado [timport ...], veio [{} ...]",
                main.kind
            ));
        }
        if let Some(fmt) = main.attr("format") {
            match fmt {
                Variant::Int(1) => {}
                Variant::Int(i) => return Err(format!("versão de import não suportada: {i}")),
                Variant::String(s) if s == "1" => {}
                outro => {
                    return Err(format!(
                        "atributo format inválido no import ({})",
                        outro.type_name()
                    ))
                }
            }
        }
        let mut source = None;
        let mut importer = None;
        let mut dest = String::new();
        let mut hash = String::new();
        let mut needs_reimport = false;
        let mut options = BTreeMap::new();
        for prop in &main.properties {
            match prop.name.as_str() {
                "source" => {
                    source = Some(expect_str(&prop.value, "source")?);
                }
                "importer" => {
                    importer = Some(expect_str(&prop.value, "importer")?);
                }
                "dest" => dest = expect_str(&prop.value, "dest")?,
                "hash" => hash = expect_str(&prop.value, "hash")?,
                "needs_reimport" => {
                    needs_reimport = prop
                        .value
                        .as_bool()
                        .ok_or_else(|| "needs_reimport deve ser bool".to_string())?;
                }
                "options" => {
                    let d = prop
                        .value
                        .as_dict()
                        .ok_or_else(|| "options deve ser Dictionary".to_string())?;
                    options = d.clone();
                }
                other => {
                    return Err(format!("propriedade desconhecida no import: {other:?}"));
                }
            }
        }
        for sec in doc.sections.iter().skip(1) {
            if sec.kind == "options" {
                for p in &sec.properties {
                    options.insert(p.name.clone(), p.value.clone());
                }
            } else {
                return Err(format!("seção desconhecida no import: [{}]", sec.kind));
            }
        }
        let source = source.ok_or_else(|| "import sem propriedade source".to_string())?;
        let importer = importer.ok_or_else(|| "import sem propriedade importer".to_string())?;
        let mut side = ImportSidecar {
            uid: match main.attr_str("uid") {
                Some(u) if !u.trim().is_empty() => Uid::parse(u)?,
                _ => Uid::generate("import", &source),
            },
            source,
            importer,
            options,
            dest,
            hash,
            needs_reimport,
        };
        if side.hash.trim().is_empty() {
            side.hash = compute_hash(&side.source, &side.options, None);
        }
        side.validate()?;
        Ok(side)
    }

    pub fn to_text(&self) -> Result<String, String> {
        self.validate()?;
        let mut doc = Document::default();
        let mut main = Section::with_attrs(
            "timport",
            vec![
                Property::new("format", Variant::Int(i64::from(VERSION))),
                Property::new("uid", Variant::String(self.uid.to_string())),
            ],
        );
        main.properties.push(Property::new(
            "source",
            Variant::String(self.source.clone()),
        ));
        main.properties.push(Property::new(
            "importer",
            Variant::String(self.importer.clone()),
        ));
        main.properties
            .push(Property::new("dest", Variant::String(self.dest.clone())));
        main.properties
            .push(Property::new("hash", Variant::String(self.hash.clone())));
        main.properties.push(Property::new(
            "needs_reimport",
            Variant::Bool(self.needs_reimport),
        ));
        main.properties.push(Property::new(
            "options",
            Variant::Dictionary(self.options.clone()),
        ));
        doc.sections.push(main);
        Ok(doc.format())
    }

    pub fn load(path: &Path) -> Result<ImportSidecar, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler o import {}: {e}", path.display()))?;
        let trimmed = text.trim_start();
        if trimmed.starts_with('{') {
            let mut s: ImportSidecar = serde_json::from_str(&text)
                .map_err(|e| format!("import inválido em {}: {e}", path.display()))?;
            if !text.contains("\"uid\"") {
                s.uid = Uid::generate("import", &s.source);
            }
            if s.hash.trim().is_empty() {
                s.hash = compute_hash(&s.source, &s.options, None);
            }
            s.validate()?;
            return Ok(s);
        }
        if !trimmed.starts_with("[timport") {
            return Err(format!(
                "import inválido em {}: esperado [timport ...]",
                path.display()
            ));
        }
        ImportSidecar::from_text(&text)
            .map_err(|e| format!("import inválido em {}: {e}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_text()?;
        write_atomic(path, &text)
    }

    /// Interoperabilidade com `ResourceDoc` (tipo `Import`).
    pub fn to_resource_doc(&self) -> ResourceDoc {
        let mut doc = ResourceDoc {
            uid: self.uid.clone(),
            type_: "Import".to_string(),
            ..ResourceDoc::default()
        };
        doc.set("source", Variant::String(self.source.clone()));
        doc.set("importer", Variant::String(self.importer.clone()));
        doc.set("dest", Variant::String(self.dest.clone()));
        doc.set("hash", Variant::String(self.hash.clone()));
        doc.set("needs_reimport", Variant::Bool(self.needs_reimport));
        doc.set("options", Variant::Dictionary(self.options.clone()));
        doc
    }

    pub fn from_resource_doc(doc: &ResourceDoc) -> Result<ImportSidecar, String> {
        if doc.type_ != "Import" {
            return Err(format!("recurso não é um Import (type={:?})", doc.type_));
        }
        let source = doc
            .get("source")
            .and_then(Variant::as_str)
            .ok_or_else(|| "ResourceDoc Import sem source".to_string())?
            .to_string();
        let importer = doc
            .get("importer")
            .and_then(Variant::as_str)
            .ok_or_else(|| "ResourceDoc Import sem importer".to_string())?
            .to_string();
        let dest = doc
            .get("dest")
            .and_then(Variant::as_str)
            .unwrap_or("")
            .to_string();
        let hash = doc
            .get("hash")
            .and_then(Variant::as_str)
            .unwrap_or("")
            .to_string();
        let options = doc
            .get("options")
            .and_then(Variant::as_dict)
            .cloned()
            .unwrap_or_default();
        let side = ImportSidecar {
            uid: doc.uid.clone(),
            source,
            importer,
            options,
            dest,
            hash,
            needs_reimport: doc
                .get("needs_reimport")
                .and_then(Variant::as_bool)
                .unwrap_or(false),
        };
        side.validate()?;
        Ok(side)
    }
}

fn expect_str(v: &Variant, field: &str) -> Result<String, String> {
    match v {
        Variant::String(s) => Ok(s.clone()),
        outro => Err(format!(
            "{field} deve ser String, veio {}",
            outro.type_name()
        )),
    }
}

fn resolve_source_path(root: &Path, source: &str) -> std::path::PathBuf {
    let rel = from_res_path(source);
    let p = Path::new(&rel);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    }
}

/// Hash determinístico FNV-1a 64 bits duplo sobre source + options + bytes.
pub fn compute_hash(
    source: &str,
    options: &BTreeMap<String, Variant>,
    file: Option<&[u8]>,
) -> String {
    let mut data = Vec::new();
    data.extend_from_slice(b"source\0");
    data.extend_from_slice(source.as_bytes());
    data.extend_from_slice(b"\0options\0");
    data.extend_from_slice(Variant::Dictionary(options.clone()).format().as_bytes());
    data.extend_from_slice(b"\0file\0");
    match file {
        Some(bytes) => {
            data.push(1);
            data.extend_from_slice(bytes);
        }
        None => data.push(0),
    }
    let a = fnv1a(&data, 0xcbf2_9ce4_8422_2325);
    let b = fnv1a(&data, 0x9e37_79b9_7f4a_7c15);
    format!("{a:016x}{b:016x}")
}

fn fnv1a(bytes: &[u8], seed: u64) -> u64 {
    let mut h = seed;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_e_uid() {
        let mut opts = BTreeMap::new();
        opts.insert("compress".into(), Variant::Bool(true));
        opts.insert("escala".into(), Variant::Float(0.5));
        let side = ImportSidecar::for_source(
            "assets/texturas/grama.png",
            "Texture",
            "importados/grama.tres",
            opts.clone(),
        );
        assert!(Uid::is_valid(side.uid.as_str()));
        assert_eq!(side.needs_reimport, false);
        assert!(side.uid.as_str().starts_with("uid://"));
        let text = side.to_text().unwrap();
        assert!(text.starts_with("[timport format=1 uid=\"uid://"));
        assert!(text.contains("source = \"assets/texturas/grama.png\""));
        assert!(text.contains("options = {\"compress\": true, \"escala\": 0.5}"));
        let back = ImportSidecar::from_text(&text).unwrap();
        assert_eq!(back, side);
        assert_eq!(back.to_text().unwrap(), text);
        // determinismo
        let side2 = ImportSidecar::for_source(
            "assets/texturas/grama.png",
            "Texture",
            "importados/grama.tres",
            opts,
        );
        assert_eq!(side2, side);
    }

    #[test]
    fn deteccao_de_mudanca_de_hash_e_arquivo() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::write(root.join("src.png"), b"versao-1").unwrap();
        let mut opts = BTreeMap::new();
        opts.insert("mipmaps".into(), Variant::Bool(true));
        let mut side =
            ImportSidecar::for_source_at(root, "src.png", "Texture", "out.png", opts.clone());
        assert!(!side.check_reimport_at(root));
        std::fs::write(root.join("src.png"), b"versao-2").unwrap();
        assert!(side.check_reimport_at(root));
        assert!(side.needs_reimport);

        // mudar opções/hash também acusa
        let mut side_ok =
            ImportSidecar::for_source_at(root, "src.png", "Texture", "out.png", opts.clone());
        assert!(!side_ok.check_reimport_at(root));
        side_ok
            .options
            .insert("mipmaps".into(), Variant::Bool(false));
        assert!(side_ok.check_reimport_at(root));
    }

    #[test]
    fn load_save_atomico_e_erros_sem_panico() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("x.timport");
        let side = ImportSidecar::for_source("a.png", "Texture", "a.tres", BTreeMap::new());
        side.save(&path).unwrap();
        assert_eq!(ImportSidecar::load(&path).unwrap(), side);
        assert!(ImportSidecar::load(&d.path().join("nao_existe.timport")).is_err());
        let ruim = d.path().join("ruim.timport");
        std::fs::write(&ruim, "[timport format=1 uid=\"uid://x\"\nsource = @\n").unwrap();
        assert!(ImportSidecar::load(&ruim).is_err());
    }

    #[test]
    fn resource_doc_interop() {
        let mut side = ImportSidecar::for_source("a.png", "Texture", "a.tres", BTreeMap::new());
        side.needs_reimport = true;
        let doc = side.to_resource_doc();
        assert_eq!(doc.type_, "Import");
        assert_eq!(ImportSidecar::from_resource_doc(&doc).unwrap(), side);
        let mut mat = ResourceDoc::new("Material");
        assert!(ImportSidecar::from_resource_doc(&mat).is_err());
        mat.type_ = "Import".into();
        assert!(ImportSidecar::from_resource_doc(&mat).is_err());
    }
}
