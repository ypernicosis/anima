//! Techne: the studios and the works that join their products.
//!
//! A *studio* is a craft (literature, visual, cinema, audio, dev). A *work*
//! is the final product being assembled — a book, a film, a game, a board —
//! and it links one product from each studio that takes part in it. The
//! registry lives in `.anima/techne/obras.json`; collecting a work copies
//! the linked products into `Obras/<slug>/`, the folder that leaves the app.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One of the five studios of techne.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Studio {
    Literature,
    Visual,
    Cinema,
    Audio,
    Dev,
}

impl Studio {
    pub const ALL: [Studio; 5] = [Studio::Literature, Studio::Visual, Studio::Cinema, Studio::Audio, Studio::Dev];

    /// The stable id, as written in the files.
    pub fn id(self) -> &'static str {
        match self {
            Studio::Literature => "literature",
            Studio::Visual => "visual",
            Studio::Cinema => "cinema",
            Studio::Audio => "audio",
            Studio::Dev => "dev",
        }
    }

    /// The name on screen.
    pub fn label(self) -> &'static str {
        match self {
            Studio::Literature => "Letter",
            Studio::Visual => "Visual",
            Studio::Cinema => "Cinema",
            Studio::Audio => "Audio",
            Studio::Dev => "Dev",
        }
    }

    /// The vault folder a collected work uses for this studio's products.
    pub fn folder(self) -> &'static str {
        match self {
            Studio::Literature => "Literatura",
            Studio::Visual => "Visual",
            Studio::Cinema => "Cinema",
            Studio::Audio => "Audio",
            Studio::Dev => "Dev",
        }
    }

    /// The craft, in one line, for the hub.
    pub fn about(self) -> &'static str {
        match self {
            Studio::Literature => "livros, fanfics, roteiros e quadrinhos",
            Studio::Visual => "desenhos, mangá, storyboard, design e 3D",
            Studio::Cinema => "edição de vídeo, montagem e motion design",
            Studio::Audio => "trilha, gravação, edição, dublagem e beats",
            Studio::Dev => "código, jogos, circuitos, PCB e simulações",
        }
    }

    /// Whether a file with this extension belongs to the studio's shelf.
    pub fn takes(self, path: &str) -> bool {
        let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        match self {
            Studio::Literature => matches!(ext.as_str(), "md" | "txt" | "docx" | "epub" | "pdf"),
            Studio::Visual => matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "storyboard" | "excalidraw" | "clip" | "psd" | "kra" | "glb" | "gltf" | "obj" | "stl" | "3mf" | "step"),
            Studio::Cinema => matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "cinema"),
            Studio::Audio => matches!(ext.as_str(), "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" | "aiff" | "aif"),
            Studio::Dev => matches!(ext.as_str(), "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "hpp" | "go" | "java" | "cs" | "json" | "toml" | "yaml" | "yml" | "pcb" | "kicad_pcb" | "sch" | "md"),
        }
    }

    /// The extensions the studio's pickers look for.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Studio::Literature => &["md"],
            Studio::Visual => &["png", "jpg", "jpeg", "gif", "webp", "svg", "storyboard", "glb", "gltf", "obj", "stl", "3mf", "step"],
            Studio::Cinema => &["mp4", "mov", "mkv", "webm", "avi", "m4v"],
            Studio::Audio => &["mp3", "wav", "flac", "ogg", "m4a", "aac", "opus", "aiff", "aif"],
            Studio::Dev => &["rs", "py", "js", "ts", "c", "h", "cpp", "go", "java", "cs", "json", "toml", "pcb"],
        }
    }
}

/// What a work will become.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkKind {
    Book,
    Comic,
    Film,
    Album,
    Game,
    Circuit,
    Other,
}

impl WorkKind {
    pub const ALL: [WorkKind; 7] = [WorkKind::Book, WorkKind::Comic, WorkKind::Film, WorkKind::Album, WorkKind::Game, WorkKind::Circuit, WorkKind::Other];

    pub fn label(self) -> &'static str {
        match self {
            WorkKind::Book => "Livro",
            WorkKind::Comic => "Quadrinho",
            WorkKind::Film => "Filme",
            WorkKind::Album => "Álbum",
            WorkKind::Game => "Jogo",
            WorkKind::Circuit => "Placa / hardware",
            WorkKind::Other => "Outro",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            WorkKind::Book => "manuscrito, capa, trilha e o PDF final",
            WorkKind::Comic => "roteiro, páginas, animática e edição",
            WorkKind::Film => "roteiro, storyboard, montagem, trilha e som",
            WorkKind::Album => "faixas, capa e encarte",
            WorkKind::Game => "narrativa, arte, música e código",
            WorkKind::Circuit => "esquema, placa, firmware e case",
            WorkKind::Other => "o que os cinco estúdios fizerem junto",
        }
    }

    /// The studios that take part, and what each one delivers.
    pub fn roles(self) -> &'static [(Studio, &'static str)] {
        use Studio::*;
        match self {
            WorkKind::Book => &[(Literature, "manuscrito"), (Visual, "capa e ilustrações"), (Audio, "trilha e audiobook")],
            WorkKind::Comic => &[(Literature, "roteiro"), (Visual, "páginas e arte"), (Cinema, "animática"), (Audio, "trilha")],
            WorkKind::Film => &[(Literature, "roteiro"), (Visual, "storyboard e arte"), (Cinema, "montagem"), (Audio, "trilha e som")],
            WorkKind::Album => &[(Audio, "faixas"), (Visual, "capa"), (Literature, "encarte")],
            WorkKind::Game => &[(Literature, "narrativa"), (Visual, "arte e animação"), (Audio, "música e efeitos"), (Dev, "código e sistemas")],
            WorkKind::Circuit => &[(Dev, "esquema, placa e firmware"), (Visual, "case e produto"), (Literature, "manual")],
            WorkKind::Other => &[(Literature, "texto"), (Visual, "arte"), (Cinema, "vídeo"), (Audio, "som"), (Dev, "código")],
        }
    }
}

/// A product of a studio, linked into a work.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asset {
    pub studio: Studio,
    /// Vault-relative path (or an absolute path for a dev project outside it).
    pub path: String,
    pub title: String,
    /// What the studio contributes to this work ("capa", "trilha", "montagem"…).
    #[serde(default)]
    pub role: String,
}

impl Asset {
    pub fn new(studio: Studio, path: impl Into<String>, title: impl Into<String>, role: impl Into<String>) -> Asset {
        Asset { studio, path: path.into(), title: title.into(), role: role.into() }
    }

    pub fn exists(&self, root: &Path) -> bool {
        let p = Path::new(&self.path);
        if p.is_absolute() { p.exists() } else { root.join(p).exists() }
    }
}

/// The final product being assembled across studios.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Work {
    pub id: String,
    pub title: String,
    pub kind: WorkKind,
    #[serde(default)]
    pub brief: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub updated: i64,
}

impl Work {
    pub fn new(id: impl Into<String>, title: impl Into<String>, kind: WorkKind) -> Work {
        Work { id: id.into(), title: title.into(), kind, brief: String::new(), assets: Vec::new(), created: 0, updated: 0 }
    }

    /// The studios still missing a product, from the kind's roles.
    pub fn missing(&self) -> Vec<(Studio, &'static str)> {
        self.kind.roles().iter().copied().filter(|(s, _)| !self.assets.iter().any(|a| a.studio == *s)).collect()
    }

    /// The role a new product of `studio` usually takes in this kind of work.
    pub fn role_of(&self, studio: Studio) -> &'static str {
        self.kind.roles().iter().find(|(s, _)| *s == studio).map(|(_, r)| *r).unwrap_or("produto")
    }

    pub fn add(&mut self, asset: Asset) -> bool {
        if let Some(a) = self.assets.iter_mut().find(|a| a.studio == asset.studio && a.path == asset.path) {
            a.title = asset.title;
            if !asset.role.is_empty() {
                a.role = asset.role;
            }
            return false;
        }
        self.assets.push(asset);
        true
    }

    pub fn remove(&mut self, studio: Studio, path: &str) -> bool {
        let n = self.assets.len();
        self.assets.retain(|a| !(a.studio == studio && a.path == path));
        n != self.assets.len()
    }

    pub fn count(&self, studio: Studio) -> usize {
        self.assets.iter().filter(|a| a.studio == studio).count()
    }
}

/// The registry of works: every final product of the vault.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Works {
    pub items: Vec<Work>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// A file-name-safe slug for a title.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in title.chars() {
        let c = c.to_lowercase().next().unwrap_or(c);
        if c.is_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { "obra".into() } else { out.chars().take(60).collect() }
}

impl Works {
    /// Where the registry lives in the vault.
    pub fn path(root: &Path) -> PathBuf {
        crate::vault::config_dir(root).join("techne").join("obras.json")
    }

    pub fn load(root: &Path) -> Works {
        std::fs::read_to_string(Works::path(root)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        let path = Works::path(root);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())
    }

    /// Creates a work with an id that does not collide with the others.
    pub fn create(&mut self, title: &str, kind: WorkKind) -> &mut Work {
        let title = title.trim();
        let title = if title.is_empty() { kind.label() } else { title };
        let base = slug(title);
        let mut id = base.clone();
        let mut n = 2;
        while self.items.iter().any(|w| w.id == id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        let t = now_ms();
        self.items.push(Work { id, title: title.to_string(), kind, brief: String::new(), assets: Vec::new(), created: t, updated: t });
        self.items.last_mut().unwrap()
    }

    pub fn find(&self, id: &str) -> Option<&Work> {
        self.items.iter().find(|w| w.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Work> {
        self.items.iter_mut().find(|w| w.id == id)
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let n = self.items.len();
        self.items.retain(|w| w.id != id);
        n != self.items.len()
    }

    pub fn total(&self) -> usize {
        self.items.iter().map(|w| w.assets.len()).sum()
    }

    /// Collects a work into `Obras/<slug>/`: a folder per studio, the files
    /// themselves, a manifest and a note that opens in the vault.
    pub fn collect(&self, root: &Path, id: &str) -> Result<PathBuf, String> {
        let work = self.find(id).ok_or("obra não encontrada")?;
        let mut dir = root.join("Obras").join(slug(&work.title));
        // two works with the same title must not collect into the same folder
        if let Ok(text) = std::fs::read_to_string(dir.join("manifest.json")) {
            if let Ok(old) = serde_json::from_str::<serde_json::Value>(&text) {
                if old["id"].as_str().is_some_and(|x| x != work.id) {
                    dir = root.join("Obras").join(format!("{}-{}", slug(&work.title), work.id));
                }
            }
        }
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut copied: Vec<(String, String)> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        for a in &work.assets {
            let src = if Path::new(&a.path).is_absolute() { PathBuf::from(&a.path) } else { root.join(&a.path) };
            if !src.exists() {
                missing.push(format!("{} · {}", a.studio.label(), a.path));
                continue;
            }
            let sub = dir.join(a.studio.folder());
            std::fs::create_dir_all(&sub).map_err(|e| e.to_string())?;
            let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| slug(&a.title));
            let mut dst = sub.join(&name);
            if dst.exists() {
                let stem = Path::new(&name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| slug(&a.title));
                let ext = Path::new(&name).extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
                dst = sub.join(format!("{stem} - {}{ext}", a.studio.id()));
            }
            if src.is_dir() {
                copy_dir(&src, &dst).map_err(|e| format!("{}: {e}", a.path))?;
            } else {
                std::fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", a.path))?;
            }
            copied.push((a.studio.label().to_string(), a.path.clone()));
        }
        let manifest = serde_json::json!({
            "techne": "obra",
            "id": work.id,
            "titulo": work.title,
            "tipo": work.kind.label(),
            "resumo": work.brief,
            "produtos": work.assets.iter().map(|a| serde_json::json!({
                "estudio": a.studio.id(), "papel": a.role, "arquivo": a.path, "titulo": a.title
            })).collect::<Vec<_>>(),
            "coletado": now_ms(),
        });
        std::fs::write(dir.join("manifest.json"), serde_json::to_string_pretty(&manifest).unwrap_or_default()).map_err(|e| e.to_string())?;
        let mut note = format!("---\ntechne: obra\ntitulo: \"{}\"\ntipo: {}\n---\n\n# {}\n\n{}\n\n## Produtos\n\n", work.title.replace('"', "'"), work.kind.label(), work.title, if work.brief.is_empty() { work.kind.about().to_string() } else { work.brief.clone() });
        for (studio, path) in &copied {
            note.push_str(&format!("- **{studio}** · `{path}`\n"));
        }
        if !missing.is_empty() {
            note.push_str("\n## Faltando\n\n");
            for m in &missing {
                note.push_str(&format!("- {m}\n"));
            }
        }
        std::fs::write(dir.join("obra.md"), note).map_err(|e| e.to_string())?;
        Ok(dir)
    }
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), &to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(crate::vault::config_dir(d.path())).unwrap();
        d
    }

    #[test]
    fn uma_obra_junta_os_estudios_e_volta_do_json() {
        let d = root();
        let mut w = Works::default();
        let id = {
            let work = w.create("A Cidade e as Serras", WorkKind::Book);
            assert_eq!(work.id, "a-cidade-e-as-serras");
            work.brief = "um romance".into();
            work.add(Asset::new(Studio::Literature, "Livros/a-cidade/manuscrito.md", "Manuscrito", "manuscrito"));
            work.add(Asset::new(Studio::Visual, "Imagens/capa.png", "Capa", "capa"));
            // the same product twice is one link
            assert!(!work.add(Asset::new(Studio::Visual, "Imagens/capa.png", "Capa", "capa")));
            work.id.clone()
        };
        w.save(d.path()).unwrap();
        let back = Works::load(d.path());
        let work = back.find(&id).unwrap();
        assert_eq!(work.assets.len(), 2);
        assert_eq!(work.count(Studio::Visual), 1);
        assert_eq!(work.kind, WorkKind::Book);
        assert!(work.missing().iter().any(|(s, _)| *s == Studio::Audio));
    }

    #[test]
    fn coletar_copia_os_produtos_e_escreve_a_nota() {
        let d = root();
        let root = d.path();
        std::fs::create_dir_all(root.join("Livros")).unwrap();
        std::fs::create_dir_all(root.join("Imagens")).unwrap();
        std::fs::write(root.join("Livros/manuscrito.md"), "# capítulo").unwrap();
        std::fs::write(root.join("Imagens/capa.png"), b"png").unwrap();

        let mut w = Works::default();
        let id = w.create("Meu Livro", WorkKind::Book).id.clone();
        let work = w.find_mut(&id).unwrap();
        work.add(Asset::new(Studio::Literature, "Livros/manuscrito.md", "Manuscrito", "manuscrito"));
        work.add(Asset::new(Studio::Visual, "Imagens/capa.png", "Capa", "capa"));
        work.add(Asset::new(Studio::Audio, "Audio/nao-existe.mp3", "Tema", "trilha"));

        let out = w.collect(root, &id).unwrap();
        assert_eq!(out.file_name().unwrap(), "meu-livro");
        assert!(out.join("Literatura/manuscrito.md").is_file());
        assert!(out.join("Visual/capa.png").is_file());
        let note = std::fs::read_to_string(out.join("obra.md")).unwrap();
        assert!(note.contains("techne: obra"), "{note}");
        assert!(note.contains("Meu Livro"));
        assert!(note.contains("Faltando"), "the missing track is listed: {note}");
        let manifest: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["produtos"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn duas_obras_com_o_mesmo_titulo_nao_se_misturam() {
        let d = root();
        let mut w = Works::default();
        let a = w.create("Mesmo Nome", WorkKind::Book).id.clone();
        let b = w.create("Mesmo Nome", WorkKind::Film).id.clone();
        assert_ne!(a, b);
        let da = w.collect(d.path(), &a).unwrap();
        let db = w.collect(d.path(), &b).unwrap();
        assert_ne!(da, db);
        assert!(da.join("obra.md").is_file());
        assert!(db.join("obra.md").is_file());
    }

    #[test]
    fn os_papeis_de_cada_tipo_de_obra() {
        for k in WorkKind::ALL {
            assert!(!k.roles().is_empty());
            let mut w = Work::new("x", "x", k);
            for (s, role) in k.roles() {
                assert_eq!(w.role_of(*s), *role);
                w.add(Asset::new(*s, format!("{}/{role}.bin", s.id()), *role, *role));
            }
            assert!(w.missing().is_empty(), "{k:?} should be complete");
        }
    }

    #[test]
    fn o_slug_nao_deixa_o_titulo_escapar() {
        assert_eq!(slug("Olá, Mundo!"), "olá-mundo");
        assert_eq!(slug("  ---  "), "obra");
        assert_eq!(slug("a/b\\c").matches('/').count(), 0);
    }
}
