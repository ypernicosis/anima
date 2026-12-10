//! The native techne file: a zip with a manifest, JSON content, an optional
//! preview and embedded assets. Every studio has a kind and a recommended
//! extension, but all of them share the same container and version.
//!
//! `content.json` is the studio's own model (text, cinema comp, mesh, PCB…);
//! `assets/` carries images, audio, video, fonts or textures so a file can
//! travel alone. Import/export adapters live in `interop.rs`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "techne/1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Text,
    Book,
    Image,
    Storyboard,
    Audio,
    Cinema,
    Model,
    Schematic,
    Pcb,
    Work,
}

impl Kind {
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Text => "ttext",
            Kind::Book => "tbook",
            Kind::Image => "timage",
            Kind::Storyboard => "tboard",
            Kind::Audio => "taudio",
            Kind::Cinema => "tcinema",
            Kind::Model => "tmodel",
            Kind::Schematic => "tsch",
            Kind::Pcb => "tpcb",
            Kind::Work => "twork",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Kind> {
        Some(match ext.to_lowercase().as_str() {
            "ttext" => Kind::Text,
            "tbook" => Kind::Book,
            "timage" => Kind::Image,
            "tboard" => Kind::Storyboard,
            "taudio" => Kind::Audio,
            "tcinema" => Kind::Cinema,
            "tmodel" => Kind::Model,
            "tsch" => Kind::Schematic,
            "tpcb" => Kind::Pcb,
            "twork" => Kind::Work,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Text => "texto",
            Kind::Book => "livro",
            Kind::Image => "imagem",
            Kind::Storyboard => "storyboard",
            Kind::Audio => "áudio",
            Kind::Cinema => "cinema",
            Kind::Model => "modelo",
            Kind::Schematic => "esquema",
            Kind::Pcb => "placa",
            Kind::Work => "obra",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AssetMeta {
    pub name: String,
    pub media: String,
    pub bytes: u64,
    #[serde(default)]
    pub role: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub kind: Kind,
    pub title: String,
    #[serde(default)]
    pub generator: String,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub updated: i64,
    #[serde(default)]
    pub preview: bool,
    #[serde(default)]
    pub assets: Vec<AssetMeta>,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct Package {
    pub manifest: Manifest,
    pub content: Value,
    pub assets: Vec<(AssetMeta, Vec<u8>)>,
    pub preview: Option<Vec<u8>>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Package {
    pub fn new(kind: Kind, title: &str, content: Value) -> Package {
        let t = now_ms();
        Package {
            manifest: Manifest { format: FORMAT.into(), version: 1, kind, title: title.into(), generator: "techne".into(), created: t, updated: t, preview: false, assets: Vec::new(), source: String::new() },
            content,
            assets: Vec::new(),
            preview: None,
        }
    }

    pub fn with_source(mut self, source: &str) -> Self {
        self.manifest.source = source.into();
        self
    }

    pub fn add_asset(&mut self, name: &str, media: &str, bytes: Vec<u8>, role: &str) -> &mut Self {
        let name = name.trim_start_matches('/').replace('\\', "/");
        self.assets.retain(|(m, _)| m.name != name);
        let meta = AssetMeta { name, media: media.into(), bytes: bytes.len() as u64, role: role.into() };
        self.assets.push((meta, bytes));
        self.manifest.assets = self.assets.iter().map(|(m, _)| m.clone()).collect();
        self
    }

    pub fn asset(&self, name: &str) -> Option<&[u8]> {
        self.assets.iter().find(|(m, _)| m.name == name).map(|(_, b)| b.as_slice())
    }

    pub fn set_preview(&mut self, png: Vec<u8>) {
        self.preview = Some(png);
        self.manifest.preview = true;
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut entries: Vec<(String, Vec<u8>, bool)> = Vec::new();
        let manifest = serde_json::to_vec_pretty(&self.manifest).unwrap_or_default();
        entries.push(("manifest.json".into(), manifest, true));
        let content = serde_json::to_vec_pretty(&self.content).unwrap_or_default();
        entries.push(("content.json".into(), content, true));
        if let Some(p) = &self.preview {
            entries.push(("preview.png".into(), p.clone(), false));
        }
        for (m, b) in &self.assets {
            entries.push((format!("assets/{}", m.name), b.clone(), true));
        }
        let refs: Vec<(String, &[u8], bool)> = entries.iter().map(|(n, d, z)| (n.clone(), d.as_slice(), *z)).collect();
        crate::board::zip::write_with(&refs)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Package, String> {
        let entries = crate::board::zip::read(bytes)?;
        let manifest = entries.iter().find(|(n, _)| n == "manifest.json").ok_or("arquivo techne sem manifest.json")?;
        let manifest: Manifest = serde_json::from_slice(&manifest.1).map_err(|e| format!("manifest.json: {e}"))?;
        if !manifest.format.starts_with("techne/") { return Err(format!("formato desconhecido: {}", manifest.format)); }
        let content = entries.iter().find(|(n, _)| n == "content.json").ok_or("arquivo techne sem content.json")?;
        let content: Value = serde_json::from_slice(&content.1).map_err(|e| format!("content.json: {e}"))?;
        let preview = entries.iter().find(|(n, _)| n == "preview.png").map(|(_, d)| d.clone());
        let mut assets = Vec::new();
        for (name, data) in entries {
            if let Some(rest) = name.strip_prefix("assets/") {
                let media = rest.rsplit_once('.').map(|(_, e)| mime(e)).unwrap_or("application/octet-stream").to_string();
                let meta = manifest.assets.iter().find(|a| a.name == rest).cloned().unwrap_or(AssetMeta { name: rest.into(), media, bytes: data.len() as u64, role: String::new() });
                assets.push((meta, data));
            }
        }
        Ok(Package { manifest, content, assets, preview })
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        crate::vault::write_atomic_bytes(path, &self.to_bytes()).map_err(|e| e.to_string())
    }

    pub fn load(path: &Path) -> Result<Package, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Package::from_bytes(&bytes)
    }

    pub fn rel_name(title: &str, kind: Kind) -> String {
        format!("{}/{}.{}", folder(kind), crate::techne::slug(title), kind.extension())
    }
}

pub fn folder(k: Kind) -> &'static str {
    match k {
        Kind::Text | Kind::Book => "Livros",
        Kind::Image | Kind::Storyboard => "Imagens",
        Kind::Audio => "Áudio",
        Kind::Cinema => "Filmes",
        Kind::Model => "Modelos",
        Kind::Schematic | Kind::Pcb => "Dev",
        Kind::Work => "Obras",
    }
}

fn mime(ext: &str) -> &'static str {
    match ext.to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "m4a" | "aac" => "audio/aac",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "glb" => "model/gltf-binary",
        "gltf" => "model/gltf+json",
        "obj" => "model/obj",
        "stl" => "model/stl",
        "3mf" => "model/3mf",
        "step" | "stp" => "model/step",
        "ttf" | "otf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

/// Finds a native package by path, regardless of the extension case.
pub fn is_native(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).and_then(Kind::from_extension).is_some()
}

pub fn native_path(root: &Path, p: &str) -> PathBuf {
    let p = Path::new(p);
    if p.is_absolute() { p.to_path_buf() } else { root.join(p) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn o_pacote_de_texto_vai_e_volta() {
        let mut p = Package::new(Kind::Text, "Carta", json!({ "markdown": "# oi\n" }));
        p.add_asset("capa.png", "image/png", b"png".to_vec(), "cover");
        let bytes = p.to_bytes();
        let back = Package::from_bytes(&bytes).unwrap();
        assert_eq!(back.manifest.kind, Kind::Text);
        assert_eq!(back.manifest.title, "Carta");
        assert_eq!(back.content["markdown"], "# oi\n");
        assert_eq!(back.asset("capa.png").unwrap(), b"png");
        assert_eq!(back.manifest.assets.len(), 1);
    }

    #[test]
    fn as_extensoes_identificam_o_tipo() {
        assert_eq!(Kind::from_extension("Tcinema"), Some(Kind::Cinema));
        assert_eq!(Kind::from_extension("wav"), None);
        assert_eq!(Kind::Cinema.extension(), "tcinema");
    }

    #[test]
    fn o_manifesto_tem_a_versao() {
        let p = Package::new(Kind::Pcb, "placa", json!({}));
        assert_eq!(p.manifest.format, "techne/1");
        assert_eq!(p.manifest.version, 1);
    }
}
