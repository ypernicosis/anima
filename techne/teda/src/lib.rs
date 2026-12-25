//! `.teda` — formato nativo do Techne EDA.
//!
//! Um `.teda` é um zip determinístico com JSON canônico (chaves ordenadas,
//! UTF-8, listas ordenadas por ID), coordenadas em nanômetros inteiros,
//! documentos tipados, originais de origem imutáveis (`source/`), nós
//! preservados (`preserved/`), histórico deduplicado por hash (`history/`) e
//! derivados (`derived/`). A compatibilidade KiCad é uma projeção: o `.teda`
//! é a fonte da verdade.
//!
//! Este crate é a fundação do formato: não depende de UI/GPU e pode ser usado
//! pelo engine, CLI, agente e testkit.

use semver::Version;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;

pub const FORMAT: &str = "anima.teda";
pub const VERSION: &str = "1.0.0";
pub const MIN_READER: &str = "1.0.0";
pub const MANIFEST_PATH: &str = "manifest.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TedaError {
    Io(String),
    Zip(String),
    Json(String),
    Format(String),
    Version(String),
    Integrity(String),
    Path(String),
}

impl std::fmt::Display for TedaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TedaError::Io(e) => write!(f, "teda io: {e}"),
            TedaError::Zip(e) => write!(f, "teda zip: {e}"),
            TedaError::Json(e) => write!(f, "teda json: {e}"),
            TedaError::Format(e) => write!(f, "teda formato: {e}"),
            TedaError::Version(e) => write!(f, "teda versão: {e}"),
            TedaError::Integrity(e) => write!(f, "teda integridade: {e}"),
            TedaError::Path(e) => write!(f, "teda caminho: {e}"),
        }
    }
}

impl std::error::Error for TedaError {}

pub type Result<T> = std::result::Result<T, TedaError>;

/// Unidade de comprimento do arquivo: nanômetros inteiros (1 mm = 1e6 nm).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Nm(pub i64);

impl Nm {
    pub const fn from_nm(v: i64) -> Self {
        Nm(v)
    }
    pub fn from_mm(mm: f64) -> Self {
        Nm((mm * 1_000_000.0).round() as i64)
    }
    pub fn to_mm(self) -> f64 {
        self.0 as f64 / 1_000_000.0
    }
    pub fn checked_add(self, o: Nm) -> Option<Nm> {
        self.0.checked_add(o.0).map(Nm)
    }
    pub fn checked_sub(self, o: Nm) -> Option<Nm> {
        self.0.checked_sub(o.0).map(Nm)
    }
}

/// Ângulo em unidades de 1e-4 grau (inteiro; 90° = 900_000).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Angle(pub i32);

impl Angle {
    pub fn from_deg(deg: f64) -> Self {
        Angle((deg * 10_000.0).round() as i32)
    }
    pub fn to_deg(self) -> f64 {
        self.0 as f64 / 10_000.0
    }
    pub fn normalized(self) -> Self {
        Angle(self.0.rem_euclid(360 * 10_000))
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let d = h.finalize();
    let mut s = String::with_capacity(64);
    for b in d {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// JSON canônico: chaves de objeto ordenadas lexicalmente, sem espaços
/// supérfluos, UTF-8, floats normalizados pelo `serde_json` (o formato usa
/// inteiros `Nm`/`Angle` para geometria; floats ficam restritos a campos
/// analógicos/derivados documentados).
pub fn canonical_json<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let v = serde_json::to_value(value).map_err(|e| TedaError::Json(e.to_string()))?;
    let mut out = String::new();
    write_canonical(&v, &mut out);
    Ok(out.into_bytes())
}

fn write_canonical(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => {
            out.push_str(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()))
        }
        Value::Array(a) => {
            out.push('[');
            for (i, item) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).unwrap_or_else(|_| "\"\"".into()));
                out.push(':');
                write_canonical(&m[k], out);
            }
            out.push('}');
        }
    }
}

fn safe_path(path: &str) -> Result<()> {
    if path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.ends_with('/')
        || path
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Err(TedaError::Path(format!(
            "caminho inválido no .teda: {path:?}"
        )));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    /// `document`, `source`, `preserved`, `history`, `derived`, `manifest`…
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub version: String,
    pub min_reader: String,
    pub generator: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub files: Vec<FileInfo>,
    /// Campos desconhecidos são preservados (forward compatibility).
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Manifest {
    pub fn new(generator: impl Into<String>) -> Self {
        Manifest {
            format: FORMAT.into(),
            version: VERSION.into(),
            min_reader: MIN_READER.into(),
            generator: generator.into(),
            capabilities: vec![
                "nm-integers".into(),
                "uuid-ids".into(),
                "canonical-json".into(),
                "history".into(),
            ],
            files: Vec::new(),
            extra: BTreeMap::new(),
        }
    }

    pub fn check_compatible(&self) -> Result<()> {
        if self.format != FORMAT {
            return Err(TedaError::Format(format!(
                "esperado formato {FORMAT}, veio {:?}",
                self.format
            )));
        }
        let v = Version::parse(&self.version)
            .map_err(|e| TedaError::Version(format!("versão inválida {:?}: {e}", self.version)))?;
        let min = Version::parse(&self.min_reader)
            .map_err(|e| TedaError::Version(format!("min_reader inválido: {e}")))?;
        let reader = Version::parse(VERSION).expect("VERSION válido");
        // major diferente: recusa; minor maior: aceita e preserva desconhecidos
        // (capacidades desconhecidas são listadas por quem chama).
        if v.major != reader.major && v.major > reader.major {
            return Err(TedaError::Version(format!(
                "arquivo {v} exige leitor mais novo (este leitor {reader})"
            )));
        }
        if min.major > reader.major || (min.major == reader.major && min.minor > reader.minor) {
            return Err(TedaError::Version(format!(
                "arquivo exige leitor mínimo {min}; este leitor é {reader}"
            )));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub label: String,
    #[serde(default)]
    pub author: String,
    /// Tempo lógico informado pelo chamador (sem relógio volátil no formato).
    #[serde(default)]
    pub time: String,
    /// Documentos (JSON) no momento do snapshot; fontes/preservados ficam em
    /// seus hashes de conteúdo e são referenciados por lean/source.
    #[serde(default)]
    pub documents: BTreeMap<String, Value>,
    #[serde(default)]
    pub source_hashes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct TedaProject {
    pub manifest: Manifest,
    /// Documentos JSON canônicos: `project.json`, `board.json`,
    /// `sheets/<uuid>.json`, `library/symbols/<lib>.json`,
    /// `library/footprints/<lib>.json`, `rules.json`, `assembly.json`,
    /// `simulation.json`, `plugins.lock`.
    pub documents: BTreeMap<String, Value>,
    /// Bytes imutáveis de origem (`source/...`), preservados (`preserved/...`),
    /// derivados (`derived/...`) e quaisquer extras desconhecidos.
    pub blobs: BTreeMap<String, Vec<u8>>,
    pub history: Vec<HistoryEntry>,
    /// Entradas desconhecidas que não são JSON/campos conhecidos.
    pub warnings: Vec<String>,
}

impl TedaProject {
    pub fn new(name: &str, generator: impl Into<String>) -> Self {
        let mut project = Map::new();
        project.insert("name".into(), Value::String(name.to_string()));
        project.insert("units".into(), Value::String("nm".into()));
        project.insert("angle_units".into(), Value::String("1e-4deg".into()));
        project.insert(
            "schema".into(),
            Value::String("techne.teda.project/1".into()),
        );
        project.insert("net_classes".into(), Value::Array(Vec::new()));
        project.insert("variants".into(), Value::Array(Vec::new()));
        project.insert("jobs".into(), Value::Array(Vec::new()));
        let mut docs = BTreeMap::new();
        docs.insert("project.json".into(), Value::Object(project));
        TedaProject {
            manifest: Manifest::new(generator),
            documents: docs,
            blobs: BTreeMap::new(),
            history: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn name(&self) -> &str {
        self.documents
            .get("project.json")
            .and_then(|v| v.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
    }

    pub fn put_json<T: Serialize>(&mut self, path: &str, value: T) -> Result<()> {
        safe_path(path)?;
        let v = serde_json::to_value(value).map_err(|e| TedaError::Json(e.to_string()))?;
        self.documents.insert(path.to_string(), v);
        Ok(())
    }

    pub fn doc<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>> {
        match self.documents.get(path) {
            Some(v) => Ok(Some(
                serde_json::from_value(v.clone()).map_err(|e| TedaError::Json(e.to_string()))?,
            )),
            None => Ok(None),
        }
    }

    pub fn remove_doc(&mut self, path: &str) -> Option<Value> {
        self.documents.remove(path)
    }

    pub fn has_doc(&self, path: &str) -> bool {
        self.documents.contains_key(path)
    }

    pub fn put_blob(&mut self, path: &str, bytes: Vec<u8>) -> Result<()> {
        safe_path(path)?;
        if path == MANIFEST_PATH || path.starts_with("history/") {
            return Err(TedaError::Path(format!("caminho reservado: {path}")));
        }
        self.blobs.insert(path.to_string(), bytes);
        Ok(())
    }

    pub fn blob(&self, path: &str) -> Option<&[u8]> {
        self.blobs.get(path).map(|v| v.as_slice())
    }

    /// Guarda um original imutável em `source/<nome>`; devolve o caminho
    /// relativo e o hash. Se já existir com conteúdo diferente, desambigua.
    pub fn add_source(&mut self, file_name: &str, bytes: Vec<u8>) -> Result<(String, String)> {
        let clean: String = file_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let clean = if clean.is_empty() || clean == "." || clean == ".." {
            "arquivo".to_string()
        } else {
            clean
        };
        let hash = sha256_hex(&bytes);
        let mut path = format!("source/{clean}");
        let mut n = 1;
        while let Some(existing) = self.blobs.get(&path) {
            if existing == &bytes {
                return Ok((path, hash));
            }
            path = format!("source/{n}-{clean}");
            n += 1;
        }
        self.blobs.insert(path.clone(), bytes);
        Ok((path, hash))
    }

    /// Guarda um original imutável preservando um caminho relativo (ex.:
    /// `footprints/proj.pretty/R_0603.kicad_mod`) sob `source/`. Devolve o
    /// caminho no `.teda` e o sha256; não sobrescreve conteúdo diferente.
    pub fn add_source_rel(&mut self, rel: &str, bytes: Vec<u8>) -> Result<(String, String)> {
        // Preserva o nome original (espaços, vírgulas, acentos) para que o
        // roundtrip de fontes seja byte-a-byte e com o mesmo caminho; apenas
        // neutraliza traversal/segmentos vazios/controle.
        let clean = rel
            .replace('\\', "/")
            .split('/')
            .filter(|p| !p.is_empty() && *p != "." && *p != "..")
            .map(|p| {
                p.chars()
                    .map(|c| if c.is_control() { '_' } else { c })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("/");
        if clean.is_empty() {
            return Err(TedaError::Path(format!("caminho relativo vazio: {rel:?}")));
        }
        let hash = sha256_hex(&bytes);
        let mut path = format!("source/{clean}");
        let mut n = 1;
        while let Some(existing) = self.blobs.get(&path) {
            if existing == &bytes {
                return Ok((path, hash));
            }
            path = format!("source/{n}-{clean}");
            n += 1;
        }
        safe_path(&path)?;
        self.blobs.insert(path.clone(), bytes);
        Ok((path, hash))
    }

    /// Cria uma revisão no histórico se o estado documental mudou; devolve o
    /// hash/content-addressed da revisão.
    pub fn commit_history(
        &mut self,
        label: &str,
        author: &str,
        logical_time: &str,
    ) -> Result<String> {
        let docs_canon: BTreeMap<String, Vec<u8>> = self
            .documents
            .iter()
            .map(|(k, v)| Ok((k.clone(), canonical_json(v)?)))
            .collect::<Result<_>>()?;
        let mut src_hashes: Vec<String> = self
            .blobs
            .iter()
            .filter(|(k, _)| k.starts_with("source/"))
            .map(|(_, v)| sha256_hex(v))
            .collect();
        src_hashes.sort();
        src_hashes.dedup();
        let mut h = Sha256::new();
        for (k, v) in &docs_canon {
            h.update(k.as_bytes());
            h.update([0]);
            h.update(v);
            h.update([0]);
        }
        for s in &src_hashes {
            h.update(s.as_bytes());
        }
        let hash = {
            let d = h.finalize();
            let mut s = String::with_capacity(64);
            for b in d {
                use std::fmt::Write as _;
                let _ = write!(s, "{b:02x}");
            }
            s
        };
        if let Some(last) = self.history.last() {
            if last.hash == hash {
                return Ok(hash);
            }
        }
        if self.history.iter().any(|e| e.hash == hash) {
            return Ok(hash);
        }
        let parent = self.history.last().map(|e| e.hash.clone());
        self.history.push(HistoryEntry {
            hash: hash.clone(),
            parent,
            label: label.to_string(),
            author: author.to_string(),
            time: logical_time.to_string(),
            documents: self.documents.clone(),
            source_hashes: src_hashes,
        });
        Ok(hash)
    }

    /// Restaura os documentos de uma revisão pelo hash (sem tocar nos blobs
    /// de origem); devolve true se encontrou.
    pub fn restore_history(&mut self, hash: &str) -> Option<&HistoryEntry> {
        let pos = self.history.iter().position(|e| e.hash == hash)?;
        let docs = self.history[pos].documents.clone();
        self.documents = docs;
        self.history.get(pos)
    }

    /// Serializa o `.teda` em bytes determinísticos (zip stored, sem relógio).
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (path, value) in &self.documents {
            safe_path(path)?;
            if path == MANIFEST_PATH || path.starts_with("history/") {
                return Err(TedaError::Path(format!(
                    "documento em caminho reservado: {path}"
                )));
            }
            files.insert(path.clone(), canonical_json(value)?);
        }
        for (path, bytes) in &self.blobs {
            safe_path(path)?;
            if path == MANIFEST_PATH || path.starts_with("history/") {
                return Err(TedaError::Path(format!(
                    "blob em caminho reservado: {path}"
                )));
            }
            files.insert(path.clone(), bytes.clone());
        }
        // histórico: índice + snapshots endereçados por hash
        let mut index = Vec::new();
        for e in &self.history {
            let snap_path = format!("history/{}.json", e.hash);
            let snap = canonical_json(e)?;
            files.insert(snap_path, snap);
            let mut meta = Map::new();
            meta.insert("hash".into(), Value::String(e.hash.clone()));
            if let Some(p) = &e.parent {
                meta.insert("parent".into(), Value::String(p.clone()));
            }
            meta.insert("label".into(), Value::String(e.label.clone()));
            meta.insert("author".into(), Value::String(e.author.clone()));
            meta.insert("time".into(), Value::String(e.time.clone()));
            meta.insert(
                "snapshot".into(),
                Value::String(format!("history/{}.json", e.hash)),
            );
            index.push(Value::Object(meta));
        }
        if !self.history.is_empty() {
            files.insert(
                "history/index.json".into(),
                canonical_json(&Value::Array(index))?,
            );
        }

        let mut manifest = self.manifest.clone();
        manifest.format = FORMAT.into();
        manifest.version = manifest.version.clone();
        manifest.min_reader = manifest.min_reader.clone();
        let mut infos: Vec<FileInfo> = files
            .iter()
            .map(|(path, bytes)| FileInfo {
                path: path.clone(),
                bytes: bytes.len() as u64,
                sha256: sha256_hex(bytes),
                kind: file_kind(path).into(),
            })
            .collect();
        infos.sort_by(|a, b| a.path.cmp(&b.path));
        manifest.files = infos;
        let manifest_bytes = canonical_json(&manifest)?;

        let mut all: Vec<(String, &[u8])> = files
            .iter()
            .map(|(p, b)| (p.clone(), b.as_slice()))
            .collect();
        all.push((MANIFEST_PATH.to_string(), manifest_bytes.as_slice()));
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let refs: Vec<(String, &[u8])> = all;
        Ok(techne_core::board::zip::write(&refs))
    }

    /// Lê um `.teda` verificando formato, versão, caminhos, manifesto e
    /// hashes; entradas desconhecidas são preservadas em `blobs`.
    pub fn from_bytes(bytes: &[u8]) -> Result<TedaProject> {
        let entries = techne_core::board::zip::read(bytes).map_err(TedaError::Zip)?;
        let mut map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (name, data) in entries {
            safe_path(&name)?;
            if map.insert(name.clone(), data).is_some() {
                return Err(TedaError::Integrity(format!("entrada duplicada: {name}")));
            }
        }
        let manifest_bytes = map
            .remove(MANIFEST_PATH)
            .ok_or_else(|| TedaError::Format("manifest.json ausente".into()))?;
        let manifest: Manifest =
            serde_json::from_slice(&manifest_bytes).map_err(|e| TedaError::Json(e.to_string()))?;
        manifest.check_compatible()?;
        let mut listed: BTreeMap<String, FileInfo> = BTreeMap::new();
        for f in &manifest.files {
            safe_path(&f.path)?;
            if f.path == MANIFEST_PATH {
                return Err(TedaError::Integrity("manifest não lista a si mesmo".into()));
            }
            if listed.insert(f.path.clone(), f.clone()).is_some() {
                return Err(TedaError::Integrity(format!(
                    "arquivo repetido no manifesto: {}",
                    f.path
                )));
            }
        }
        for (path, data) in &map {
            let Some(info) = listed.get(path) else {
                return Err(TedaError::Integrity(format!(
                    "entrada fora do manifesto: {path}"
                )));
            };
            if info.bytes != data.len() as u64 {
                return Err(TedaError::Integrity(format!(
                    "tamanho divergente em {path}: manifesto {} vs {}",
                    info.bytes,
                    data.len()
                )));
            }
            let h = sha256_hex(data);
            if h != info.sha256 {
                return Err(TedaError::Integrity(format!("sha256 divergente em {path}")));
            }
        }
        for path in listed.keys() {
            if !map.contains_key(path) {
                return Err(TedaError::Integrity(format!(
                    "arquivo do manifesto ausente no zip: {path}"
                )));
            }
        }
        let mut project = TedaProject {
            manifest,
            documents: BTreeMap::new(),
            blobs: BTreeMap::new(),
            history: Vec::new(),
            warnings: Vec::new(),
        };
        for (path, data) in map {
            if path.starts_with("history/") {
                continue;
            }
            if path.ends_with(".json")
                && !path.starts_with("source/")
                && !path.starts_with("preserved/")
                && !path.starts_with("derived/")
            {
                let v: Value = serde_json::from_slice(&data)
                    .map_err(|e| TedaError::Json(format!("{path}: {e}")))?;
                project.documents.insert(path, v);
            } else {
                project.blobs.insert(path, data);
            }
        }
        let mut hist_docs: Vec<HistoryEntry> = Vec::new();
        for (path, data) in techne_core::board::zip::read(bytes)
            .map_err(TedaError::Zip)?
            .into_iter()
            .filter(|(p, _)| {
                p.starts_with("history/") && p.ends_with(".json") && p != "history/index.json"
            })
        {
            let e: HistoryEntry = serde_json::from_slice(&data)
                .map_err(|e| TedaError::Json(format!("{path}: {e}")))?;
            if format!("history/{}.json", e.hash) != path {
                return Err(TedaError::Integrity(format!(
                    "snapshot de histórico em caminho errado: {path}"
                )));
            }
            hist_docs.push(e);
        }
        // ordena pela cadeia parent (mais antigo → mais novo), usando a ordem
        // do índice como desempate
        let index_order: Vec<String> = match project.blobs.get("history/index.json") {
            Some(b) => serde_json::from_slice::<Value>(b)
                .ok()
                .and_then(|v| v.as_array().cloned())
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e.get("hash").and_then(|h| h.as_str()).map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let mut ordered = Vec::new();
        let mut remaining = hist_docs;
        let mut want_parent: Option<String> = None;
        while !remaining.is_empty() {
            let idx = if want_parent.is_none() {
                remaining
                    .iter()
                    .position(|e| e.parent.is_none())
                    .unwrap_or(0)
            } else {
                remaining
                    .iter()
                    .position(|e| e.parent == want_parent)
                    .or_else(|| {
                        index_order
                            .iter()
                            .find_map(|h| remaining.iter().position(|e| &e.hash == h))
                    })
                    .unwrap_or(0)
            };
            let e = remaining.remove(idx);
            want_parent = Some(e.hash.clone());
            ordered.push(e);
        }
        project.history = ordered;
        project.blobs.remove("history/index.json");
        Ok(project)
    }

    pub fn save_atomic(&self, path: &Path) -> Result<()> {
        let bytes = self.to_bytes()?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| TedaError::Io(e.to_string()))?;
        }
        let tmp = path.with_extension("teda.tmp");
        {
            let mut f = fs::File::create(&tmp).map_err(|e| TedaError::Io(e.to_string()))?;
            f.write_all(&bytes)
                .map_err(|e| TedaError::Io(e.to_string()))?;
            f.sync_all().map_err(|e| TedaError::Io(e.to_string()))?;
        }
        fs::rename(&tmp, path).map_err(|e| TedaError::Io(e.to_string()))?;
        #[cfg(unix)]
        if let Some(dir) = path.parent() {
            if let Ok(f) = fs::File::open(dir) {
                let _ = f.sync_all();
            }
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<TedaProject> {
        let bytes = fs::read(path).map_err(|e| TedaError::Io(e.to_string()))?;
        TedaProject::from_bytes(&bytes)
    }
}

/// Diff resumido entre dois projetos `.teda` (documentos e blobs de origem).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocDiff {
    pub path: String,
    /// "added", "removed" ou "changed".
    pub status: String,
    /// Para JSON: chaves de topo alteradas/adicionadas/removidas; para blob: sha256.
    pub detail: Vec<String>,
}

pub fn diff_projects(a: &TedaProject, b: &TedaProject) -> Vec<DocDiff> {
    let mut paths: std::collections::BTreeSet<String> = a
        .documents
        .keys()
        .chain(b.documents.keys())
        .chain(a.blobs.keys())
        .chain(b.blobs.keys())
        .cloned()
        .collect();
    let mut out = Vec::new();
    for path in std::mem::take(&mut paths) {
        match (a.documents.get(&path), b.documents.get(&path)) {
            (Some(va), Some(vb)) => {
                if va != vb {
                    let mut detail = Vec::new();
                    if let (Some(ma), Some(mb)) = (va.as_object(), vb.as_object()) {
                        let mut keys: std::collections::BTreeSet<&String> = ma.keys().collect();
                        keys.extend(mb.keys());
                        for k in keys {
                            if ma.get(k) != mb.get(k) {
                                detail.push(k.clone());
                            }
                        }
                    } else {
                        detail.push("valor".into());
                    }
                    out.push(DocDiff {
                        path: path.clone(),
                        status: "changed".into(),
                        detail,
                    });
                }
            }
            (None, Some(_)) => out.push(DocDiff {
                path: path.clone(),
                status: "added".into(),
                detail: Vec::new(),
            }),
            (Some(_), None) => out.push(DocDiff {
                path: path.clone(),
                status: "removed".into(),
                detail: Vec::new(),
            }),
            (None, None) => {}
        }
        if let (Some(ba), Some(bb)) = (a.blobs.get(&path), b.blobs.get(&path)) {
            if ba != bb {
                out.push(DocDiff {
                    path: path.clone(),
                    status: "changed".into(),
                    detail: vec![format!("sha256 {} → {}", sha256_hex(ba), sha256_hex(bb))],
                });
            }
        } else if a.blobs.contains_key(&path) || b.blobs.contains_key(&path) {
            out.push(DocDiff {
                path: path.clone(),
                status: if b.blobs.contains_key(&path) {
                    "added"
                } else {
                    "removed"
                }
                .into(),
                detail: Vec::new(),
            });
        }
    }
    out
}

/// Versão humana do diff de documentos/blobs.
pub fn diff_text(a: &TedaProject, b: &TedaProject) -> String {
    let diffs = diff_projects(a, b);
    if diffs.is_empty() {
        return "sem diferenças documentais".into();
    }
    let mut s = String::new();
    for d in diffs {
        let _ = writeln!(s, "{}  {}  {}", d.status, d.path, d.detail.join(", "));
    }
    s
}

fn file_kind(path: &str) -> &'static str {
    if path.starts_with("source/") {
        "source"
    } else if path.starts_with("preserved/") {
        "preserved"
    } else if path.starts_with("history/") {
        "history"
    } else if path.starts_with("derived/") {
        "derived"
    } else if path.ends_with(".json") {
        "document"
    } else {
        "asset"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> TedaProject {
        let mut p = TedaProject::new("placa-demo", "techne-eda 0.1");
        p.put_json(
            "rules.json",
            serde_json::json!({"clearance_nm": 200_000, "net_classes": [{"name": "Default"}]}),
        )
        .unwrap();
        p.put_json(
            "board.json",
            serde_json::json!({
                "uuid": "b1",
                "layers": [{"id": 0, "name": "F.Cu"}],
                "tracks": [{"uuid":"t1","a":[Nm::from_mm(10.0), Nm::from_mm(20.0)],
                            "b":[Nm::from_mm(30.0), Nm::from_mm(20.0)], "width": Nm::from_mm(0.25)}]
            }),
        )
        .unwrap();
        p.put_json(
            "sheets/root.json",
            serde_json::json!({"uuid":"s1","symbols":[],"wires":[]}),
        )
        .unwrap();
        p.add_source(
            "origem.kicad_pcb",
            b"(kicad_pcb (version 20260206))".to_vec(),
        )
        .unwrap();
        p.put_blob("derived/report.md", b"ok\n".to_vec()).unwrap();
        p
    }

    #[test]
    fn unidades_inteiras_e_conversao() {
        assert_eq!(Nm::from_mm(1.234567).0, 1_234_567);
        assert!((Nm(1_234_567).to_mm() - 1.234567).abs() < 1e-9);
        assert_eq!(
            Nm::from_mm(10.0).checked_add(Nm::from_mm(5.0)),
            Some(Nm::from_mm(15.0))
        );
        assert_eq!(Angle::from_deg(-90.0).normalized().to_deg(), 270.0);
    }

    #[test]
    fn json_canonico_ordena_chaves_e_e_deterministico() {
        let a = serde_json::json!({"z": 1, "a": {"y": true, "b": [3, 2, 1]}, "m": "ç"});
        let b = serde_json::json!({"m": "ç", "a": {"b": [3, 2, 1], "y": true}, "z": 1});
        assert_eq!(canonical_json(&a).unwrap(), canonical_json(&b).unwrap());
        assert_eq!(
            String::from_utf8(canonical_json(&a).unwrap()).unwrap(),
            "{\"a\":{\"b\":[3,2,1],\"y\":true},\"m\":\"ç\",\"z\":1}"
        );
    }

    #[test]
    fn teda_roundtrip_deterministico_e_manifesto() {
        let p = demo();
        let bytes1 = p.to_bytes().unwrap();
        let bytes2 = p.to_bytes().unwrap();
        assert_eq!(bytes1, bytes2, "zip .teda é determinístico");
        let back = TedaProject::from_bytes(&bytes1).unwrap();
        assert_eq!(back.name(), "placa-demo");
        assert_eq!(back.documents, p.documents);
        assert_eq!(back.blob("derived/report.md"), Some(&b"ok\n"[..]));
        assert!(back.blob("source/origem.kicad_pcb").is_some());
        assert_eq!(back.manifest.files.len(), 6, "4 docs + source + derived");
        // manifest inclui sha256/bytes corretos e kinds
        let board_info = back
            .manifest
            .files
            .iter()
            .find(|f| f.path == "board.json")
            .unwrap();
        assert_eq!(board_info.kind, "document");
        assert_eq!(
            board_info.sha256,
            sha256_hex(&canonical_json(&back.documents["board.json"]).unwrap())
        );
        // fonte guarda bytes originais, inclusive não-UTF8
        let mut q = TedaProject::new("bin", "t");
        let raw = vec![0xff, 0x00, 0xfe, 0x80];
        let (path, hash) = q.add_source("estranho.bin", raw.clone()).unwrap();
        assert_eq!(q.blob(&path), Some(raw.as_slice()));
        assert_eq!(hash, sha256_hex(&raw));
        let got = TedaProject::from_bytes(&q.to_bytes().unwrap()).unwrap();
        assert_eq!(got.blob(&path), Some(raw.as_slice()));
    }

    #[test]
    fn teda_rejeita_adulteracao_caminho_e_versao() {
        let mut p = demo();
        let bytes = p.to_bytes().unwrap();
        // adulterar um byte do zip quebra o hash (varre uma janela até achar erro)
        let mut bad = bytes.clone();
        let idx = bad.len() / 2;
        bad[idx] ^= 0x01;
        assert!(TedaProject::from_bytes(&bad).is_err());

        // caminho com traversal é recusado
        assert!(p.put_json("../fora.json", serde_json::json!({})).is_err());
        assert!(p.put_blob("source/../x", vec![]).is_err());
        assert!(p.put_json("/abs.json", serde_json::json!({})).is_err());

        // versão major futura é recusada
        let mut m = Manifest::new("t");
        m.version = "2.0.0".into();
        assert!(m.check_compatible().is_err());
        m.version = "1.0.0".into();
        m.min_reader = "1.9.0".into();
        assert!(m.check_compatible().is_err());
        m.min_reader = "1.0.0".into();
        m.version = "1.5.0".into();
        assert!(m.check_compatible().is_ok());
        // campo desconhecido no manifesto sobrevive (via extra)
        m.extra.insert("futuro".into(), serde_json::json!({"x": 1}));
        let raw = canonical_json(&m).unwrap();
        let back: Manifest = serde_json::from_slice(&raw).unwrap();
        assert_eq!(back.extra.get("futuro"), Some(&serde_json::json!({"x": 1})));
    }

    #[test]
    fn teda_historico_dedup_e_restauracao() {
        let mut p = demo();
        let h1 = p
            .commit_history("inicial", "ana", "2026-12-25T10:00:00Z")
            .unwrap();
        // sem mudança → mesmo hash, sem duplicar
        let h2 = p
            .commit_history("qualquer", "bia", "2026-12-25T10:01:00Z")
            .unwrap();
        assert_eq!(h1, h2);
        assert_eq!(p.history.len(), 1);
        p.put_json("rules.json", serde_json::json!({"clearance_nm": 150_000}))
            .unwrap();
        let h3 = p
            .commit_history("reduz clearance", "bia", "2026-12-25T10:02:00Z")
            .unwrap();
        assert_ne!(h1, h3);
        assert_eq!(p.history.len(), 2);
        let back = TedaProject::from_bytes(&p.to_bytes().unwrap()).unwrap();
        assert_eq!(back.history.len(), 2);
        assert_eq!(back.history[0].hash, h1);
        assert_eq!(back.history[1].parent.as_deref(), Some(h1.as_str()));
        let mut back = back;
        assert_eq!(
            back.documents["rules.json"]["clearance_nm"],
            serde_json::json!(150_000)
        );
        back.restore_history(&h1).unwrap();
        assert_eq!(
            back.documents["rules.json"]["clearance_nm"],
            serde_json::json!(200_000)
        );
        assert!(back.restore_history("nao-existe").is_none());
    }

    #[test]
    fn diff_mostra_documentos_e_blobs_alterados() {
        let a = demo();
        let mut b = demo();
        assert!(diff_projects(&a, &b).is_empty());
        b.put_json(
            "rules.json",
            serde_json::json!({"clearance_nm": 150_000, "net_classes": []}),
        )
        .unwrap();
        b.put_json("extra.json", serde_json::json!({"x": 1}))
            .unwrap();
        b.put_blob("derived/report.md", b"mudou".to_vec()).unwrap();
        let d = diff_projects(&a, &b);
        let rules = d.iter().find(|x| x.path == "rules.json").unwrap();
        assert_eq!(rules.status, "changed");
        assert!(
            rules.detail.contains(&"clearance_nm".to_string()),
            "{rules:?}"
        );
        assert!(d
            .iter()
            .any(|x| x.path == "extra.json" && x.status == "added"));
        assert!(d
            .iter()
            .any(|x| x.path == "derived/report.md" && x.status == "changed"));
        assert!(diff_text(&a, &b).contains("changed  rules.json"));
    }

    #[test]
    fn origens_com_caminho_relativo_sao_preservadas_e_seguras() {
        let mut p = TedaProject::new("libs", "t");
        let (path, hash) = p
            .add_source_rel("footprints/proj.pretty/R_0603.kicad_mod", b"fp".to_vec())
            .unwrap();
        assert_eq!(path, "source/footprints/proj.pretty/R_0603.kicad_mod");
        assert_eq!(hash, sha256_hex(b"fp"));
        // mesmo conteúdo deduplica; conteúdo diferente desambigua
        let (p2, _) = p
            .add_source_rel("footprints/proj.pretty/R_0603.kicad_mod", b"fp".to_vec())
            .unwrap();
        assert_eq!(p2, path);
        let (p3, _) = p
            .add_source_rel("footprints/proj.pretty/R_0603.kicad_mod", b"outro".to_vec())
            .unwrap();
        assert_ne!(p3, path);
        // traversal é neutralizado
        let (p4, _) = p.add_source_rel("../../etc/passwd", b"x".to_vec()).unwrap();
        assert!(p4.starts_with("source/etc/passwd"), "{p4}");
        let back = TedaProject::from_bytes(&p.to_bytes().unwrap()).unwrap();
        assert_eq!(back.blob(&path), Some(&b"fp"[..]));
    }

    #[test]
    fn teda_salva_atomico_e_reabre_do_disco() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("proj").join("placa.teda");
        let mut p = demo();
        p.commit_history("inicial", "ana", "2026-12-25T10:00:00Z")
            .unwrap();
        p.save_atomic(&path).unwrap();
        assert!(path.is_file());
        assert!(!d.path().join("proj").join("placa.teda.tmp").exists());
        let back = TedaProject::load(&path).unwrap();
        assert_eq!(back.name(), "placa-demo");
        assert_eq!(back.history.len(), 1);
    }
}
