//! Exportação e importação de jogo 3D no formato de bundle `anima.game` v2.
//!
//! O bundle é uma pasta com `manifest.json` (`format: "anima.game"`, `version: 2`,
//! `engine: "anima-engine-3d"`), o projeto `.tanima`, as cenas `.tcena`, os
//! materiais `.tmat` e os assets/scripts referenciados, preservando os caminhos
//! relativos à raiz do projeto.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::cena::Cena;
use super::material::Material;
use super::project::{resolve_existing, safe_relative, Project};
use super::world::World;

pub const FORMAT: &str = "anima.game";
pub const VERSION: u32 = 2;
pub const ENGINE: &str = "anima-engine-3d";
pub const MANIFEST_FILE: &str = "manifest.json";

fn default_format() -> String {
    FORMAT.to_string()
}
fn default_version() -> u32 {
    VERSION
}
fn default_engine() -> String {
    ENGINE.to_string()
}
fn default_meta() -> Value {
    serde_json::json!({})
}

/// Conteúdo de `manifest.json` de um bundle `anima.game` v2.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameManifest {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_engine")]
    pub engine: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub main_scene: String,
    /// Número de nós da cena principal.
    #[serde(default)]
    pub nodes: usize,
    /// Caminho do `.tanima` dentro do bundle.
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub scenes: Vec<String>,
    #[serde(default)]
    pub materials: Vec<String>,
    #[serde(default)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub scripts: Vec<String>,
    /// Referências que não existiam na origem (exportadas mesmo assim).
    #[serde(default)]
    pub missing: Vec<String>,
    #[serde(default = "default_meta")]
    pub meta: Value,
}

impl Default for GameManifest {
    fn default() -> Self {
        GameManifest {
            format: default_format(),
            version: default_version(),
            engine: default_engine(),
            name: String::new(),
            main_scene: String::new(),
            nodes: 0,
            project: String::new(),
            scenes: Vec::new(),
            materials: Vec::new(),
            assets: Vec::new(),
            scripts: Vec::new(),
            missing: Vec::new(),
            meta: default_meta(),
        }
    }
}

impl GameManifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!(
                "formato de bundle inválido: esperado \"{FORMAT}\", veio \"{}\"",
                self.format
            ));
        }
        if self.version != VERSION {
            return Err(format!(
                "versão de bundle não suportada: {} (esperado {VERSION})",
                self.version
            ));
        }
        if self.engine != ENGINE {
            return Err(format!(
                "engine do bundle inválida: esperado \"{ENGINE}\", veio \"{}\"",
                self.engine
            ));
        }
        if self.main_scene.trim().is_empty() {
            return Err("manifesto sem main_scene".into());
        }
        Ok(())
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        self.validate()?;
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(MANIFEST_FILE), text)
            .map_err(|e| format!("não consegui gravar {MANIFEST_FILE}: {e}"))
    }
}

/// Lê o `manifest.json` de um bundle.
pub fn load_manifest(dir: &Path) -> Result<GameManifest, String> {
    let path = dir.join(MANIFEST_FILE);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("não consegui ler {}: {e}", path.display()))?;
    let manifest: GameManifest = serde_json::from_str(&text)
        .map_err(|e| format!("manifesto inválido em {}: {e}", path.display()))?;
    manifest.validate()?;
    Ok(manifest)
}

fn write_string(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("não consegui gravar {}: {e}", path.display()))
}

fn copy_bytes(src: &Path, dest: &Path) -> Result<(), String> {
    if src == dest {
        return Ok(());
    }
    if let Some(dir) = dest.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
    }
    std::fs::copy(src, dest).map_err(|e| {
        format!(
            "não consegui copiar {} -> {}: {e}",
            src.display(),
            dest.display()
        )
    })?;
    Ok(())
}

fn rel_string(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn canonical_target(path: &Path) -> Result<PathBuf, String> {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return Ok(canon);
    }
    let cwd = std::env::current_dir()
        .map_err(|e| format!("não consegui obter o diretório atual: {e}"))?;
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let mut norm = PathBuf::new();
    for comp in abs.components() {
        match comp {
            std::path::Component::Prefix(p) => norm.push(p.as_os_str()),
            std::path::Component::RootDir => norm.push(comp.as_os_str()),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                norm.pop();
            }
            std::path::Component::Normal(c) => norm.push(c),
        }
    }
    let mut suffix: Vec<OsString> = Vec::new();
    let mut cur = norm;
    loop {
        if let Ok(canon) = std::fs::canonicalize(&cur) {
            let mut out = canon;
            for part in suffix.iter().rev() {
                out.push(part);
            }
            return Ok(out);
        }
        let Some(name) = cur.file_name().map(|n| n.to_os_string()) else {
            return Err(format!(
                "não consegui resolver o caminho {}",
                path.display()
            ));
        };
        suffix.push(name);
        if !cur.pop() {
            return Err(format!(
                "não consegui resolver o caminho {}",
                path.display()
            ));
        }
    }
}

fn copy_referenced(
    root_canon: &Path,
    assets_dir: &str,
    out: &Path,
    rel: &str,
    missing: &mut BTreeSet<String>,
) -> Result<Option<String>, String> {
    let Some(src) = resolve_existing(root_canon, assets_dir, rel) else {
        missing.insert(rel.to_string());
        return Ok(None);
    };
    let Ok(within) = src.strip_prefix(root_canon) else {
        missing.insert(format!("fora da raiz do projeto: {rel}"));
        return Ok(None);
    };
    let Some(safe) = safe_relative(&rel_string(within)) else {
        missing.insert(format!("caminho inválido: {rel}"));
        return Ok(None);
    };
    copy_bytes(&src, &out.join(&safe))?;
    Ok(Some(rel_string(&safe)))
}

/// Exporta um projeto `.tanima` para uma pasta de bundle `anima.game` v2.
pub fn export_game(project_path: &Path, out_dir: &Path) -> Result<GameManifest, String> {
    let project = Project::load(project_path)?;
    let root = project_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let root_canon = std::fs::canonicalize(&root).map_err(|e| {
        format!(
            "não consegui resolver a raiz do projeto {}: {e}",
            root.display()
        )
    })?;
    let out_target = canonical_target(out_dir)?;
    if out_target == root_canon || out_target.starts_with(&root_canon) {
        return Err(format!(
            "out_dir não pode ser a raiz nem ficar dentro da raiz do projeto: {}",
            out_dir.display()
        ));
    }
    // O destino precisa ser novo ou uma pasta vazia; nunca sobrescreve arquivos.
    if out_dir.exists() {
        let out_can = std::fs::canonicalize(out_dir)
            .map_err(|e| format!("não consegui resolver {}: {e}", out_dir.display()))?;
        if out_can == root_canon || out_can.starts_with(&root_canon) {
            return Err(format!(
                "out_dir não pode ser a raiz nem ficar dentro da raiz do projeto: {}",
                out_dir.display()
            ));
        }
        if !out_can.is_dir() {
            return Err(format!(
                "out_dir existe e não é um diretório: {}",
                out_dir.display()
            ));
        }
        let mut entradas = std::fs::read_dir(&out_can)
            .map_err(|e| format!("não consegui ler {}: {e}", out_dir.display()))?;
        if entradas.next().is_some() {
            return Err(format!(
                "out_dir já existe e não está vazio: {} (escolha uma pasta nova ou vazia)",
                out_dir.display()
            ));
        }
    } else {
        std::fs::create_dir_all(out_dir)
            .map_err(|e| format!("não consegui criar {}: {e}", out_dir.display()))?;
    }
    let out = std::fs::canonicalize(out_dir).unwrap_or_else(|_| out_dir.to_path_buf());

    // projeto (.tanima) normalizado
    let file_name = project_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("projeto.tanima");
    let project_rel = safe_relative(file_name)
        .map(|p| rel_string(&p))
        .filter(|s| s.ends_with(".tanima"))
        .unwrap_or_else(|| "projeto.tanima".to_string());
    let project_text = project.to_json_pretty()?;
    write_string(&out.join(&project_rel), &project_text)?;

    if safe_relative(&project.main_scene).is_none() {
        return Err(format!(
            "caminho de cena principal inválido: {}",
            project.main_scene
        ));
    }
    let main_path = resolve_existing(&root_canon, &project.assets_dir, &project.main_scene)
        .ok_or_else(|| format!("cena principal não encontrada: {}", project.main_scene))?;
    let main_cena = Cena::load(&main_path)?;
    let main_nodes = main_cena.nodes.len();

    let mut scene_refs: BTreeSet<String> = project.scenes.iter().cloned().collect();
    scene_refs.insert(project.main_scene.clone());
    let mut material_refs: BTreeSet<String> = BTreeSet::new();
    let mut asset_refs: BTreeSet<String> = BTreeSet::new();
    let mut script_refs: BTreeSet<String> = BTreeSet::new();
    let mut scene_paths: Vec<String> = Vec::new();
    let mut missing: BTreeSet<String> = BTreeSet::new();

    // cenas (cena principal já validada acima; extras ausentes/inválidas vão para missing)
    for rel in &scene_refs {
        let Some(safe) = safe_relative(rel) else {
            missing.insert(format!("caminho de cena inválido: {rel}"));
            continue;
        };
        let cena = if rel == &project.main_scene {
            main_cena.clone()
        } else {
            let Some(src) = resolve_existing(&root_canon, &project.assets_dir, rel) else {
                missing.insert(rel.clone());
                continue;
            };
            match Cena::load(&src) {
                Ok(c) => c,
                Err(_) => {
                    missing.insert(rel.clone());
                    continue;
                }
            }
        };
        for node in &cena.nodes {
            if let Some(m) = &node.material {
                material_refs.insert(m.clone());
            }
            if let Some(m) = &node.mesh {
                asset_refs.insert(m.clone());
            }
            if let Some(s) = &node.script {
                script_refs.insert(s.clone());
            }
        }
        let dest_rel = rel_string(&safe);
        write_string(&out.join(&dest_rel), &cena.to_json_pretty()?)?;
        scene_paths.push(dest_rel);
    }

    // materiais (+ texturas referenciadas)
    let mut material_paths: Vec<String> = Vec::new();
    for rel in &material_refs {
        let Some(dest_rel) =
            copy_referenced(&root_canon, &project.assets_dir, &out, rel, &mut missing)?
        else {
            continue;
        };
        if let Some(mat) = resolve_existing(&root_canon, &project.assets_dir, rel)
            .and_then(|src| Material::load(&src).ok())
        {
            for tex in mat.texture_paths() {
                asset_refs.insert(tex.to_string());
            }
        }
        material_paths.push(dest_rel);
    }

    // assets
    let mut asset_paths: Vec<String> = Vec::new();
    for rel in &asset_refs {
        if let Some(dest_rel) =
            copy_referenced(&root_canon, &project.assets_dir, &out, rel, &mut missing)?
        {
            asset_paths.push(dest_rel);
        }
    }

    // scripts
    let mut script_paths: Vec<String> = Vec::new();
    for rel in &script_refs {
        if let Some(dest_rel) =
            copy_referenced(&root_canon, &project.assets_dir, &out, rel, &mut missing)?
        {
            script_paths.push(dest_rel);
        }
    }

    scene_paths.sort();
    let manifest = GameManifest {
        format: FORMAT.to_string(),
        version: VERSION,
        engine: ENGINE.to_string(),
        name: project.name.clone(),
        main_scene: project.main_scene.clone(),
        nodes: main_nodes,
        project: project_rel,
        scenes: scene_paths,
        materials: material_paths,
        assets: asset_paths,
        scripts: script_paths,
        missing: missing.into_iter().collect(),
        meta: project.meta.clone(),
    };
    manifest.save(&out)?;
    Ok(manifest)
}

/// Resultado da importação de um bundle `anima.game`.
pub struct ImportedGame {
    pub manifest: GameManifest,
    pub project: Project,
    pub world: World,
    pub root: PathBuf,
}

fn validate_bundle_file(dir_canon: &Path, path: &Path) -> Result<PathBuf, String> {
    let canon = std::fs::canonicalize(path)
        .map_err(|e| format!("projeto do bundle não encontrado: {}: {e}", path.display()))?;
    if !canon.starts_with(dir_canon) || !canon.is_file() {
        return Err(format!(
            "projeto do bundle aponta para fora da raiz ou não é arquivo: {}",
            path.display()
        ));
    }
    Ok(path.to_path_buf())
}

fn project_file_in_bundle(dir: &Path, manifest: &GameManifest) -> Result<PathBuf, String> {
    let dir_canon = std::fs::canonicalize(dir)
        .map_err(|e| format!("não consegui resolver o bundle {}: {e}", dir.display()))?;
    if !manifest.project.trim().is_empty() {
        let rel = safe_relative(&manifest.project).ok_or_else(|| {
            format!(
                "caminho de projeto inválido no manifesto: {}",
                manifest.project
            )
        })?;
        let path = dir.join(rel);
        if !path.exists() {
            return Err(format!(
                "projeto do bundle não encontrado: {}",
                path.display()
            ));
        }
        return validate_bundle_file(&dir_canon, &path);
    }
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("não consegui ler {}: {e}", dir.display()))?;
    let mut last_err = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("tanima") {
            match validate_bundle_file(&dir_canon, &path) {
                Ok(path) => return Ok(path),
                Err(e) => last_err = Some(e),
            }
        }
    }
    Err(last_err.unwrap_or_else(|| format!("nenhum .tanima encontrado em {}", dir.display())))
}

/// Lê o projeto `.tanima` de um bundle (sem montar o mundo).
pub fn import_project(dir: &Path) -> Result<Project, String> {
    let manifest = load_manifest(dir)?;
    let project_path = project_file_in_bundle(dir, &manifest)?;
    Project::load(&project_path)
}

/// Monta o mundo a partir de um bundle `anima.game`.
pub fn import_world(dir: &Path) -> Result<World, String> {
    let manifest = load_manifest(dir)?;
    let project_path = project_file_in_bundle(dir, &manifest)?;
    World::from_project(&project_path)
}

/// Importa um bundle `anima.game` de volta para projeto + mundo.
pub fn import_game(dir: &Path) -> Result<ImportedGame, String> {
    let manifest = load_manifest(dir)?;
    let project_path = project_file_in_bundle(dir, &manifest)?;
    let project = Project::load(&project_path)?;
    let world = World::from_project(&project_path)?;
    Ok(ImportedGame {
        manifest,
        project,
        world,
        root: dir.to_path_buf(),
    })
}
