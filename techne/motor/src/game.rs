//! Exportação e importação de jogo 3D no formato de bundle `anima.game` v2.
//!
//! O bundle é uma pasta com `manifest.json` (`format: "anima.game"`, `version: 2`,
//! `engine: "anima-engine-3d"`), o projeto `.tanima`, as cenas `.tcena`, os
//! materiais `.tmat`/`.trec`, scripts `.tscript`, sidecars `.timport` e os
//! assets referenciados, preservando os caminhos relativos à raiz do projeto.
//!
//! No formato novo do bundle, projeto/cenas/materiais/scripts/imports são
//! gravados em texto tipado (`to_text`/`ResourceDoc::to_text`); bundles
//! antigos com JSON (`{...}`) continuam sendo lidos por `import_game`,
//! `import_project`, `import_world` e `load_bundle_project`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::cena::Cena;
use super::import::ImportSidecar;
use super::material::Material;
use super::project::{resolve_existing, safe_relative, Project};
use super::resource::{from_res_path, ResourceDoc};
use super::script::ScriptDoc;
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
    /// Recursos `.trec`/extras referenciados.
    #[serde(default)]
    pub resources: Vec<String>,
    /// Sidecars `.timport` incluídos no bundle.
    #[serde(default)]
    pub imports: Vec<String>,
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
            resources: Vec::new(),
            imports: Vec::new(),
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
    let cwd =
        std::env::current_dir().map_err(|e| format!("não consigo obter o diretório atual: {e}"))?;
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
    _out: &Path,
    rel: &str,
    missing: &mut BTreeSet<String>,
) -> Result<Option<(PathBuf, String)>, String> {
    let raw = from_res_path(rel);
    let Some(src) = resolve_existing(root_canon, assets_dir, &raw) else {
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
    let dest_rel = rel_string(&safe);
    Ok(Some((src, dest_rel)))
}

fn write_resource_text(src: &Path, dest: &Path) -> Result<bool, String> {
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "tmat" => {
            if let Ok(mat) = Material::load(src) {
                write_string(dest, &mat.to_text()?)?;
                return Ok(true);
            }
            if let Ok(doc) = ResourceDoc::load(src) {
                write_string(dest, &doc.to_text()?)?;
                return Ok(true);
            }
        }
        "trec" => {
            if let Ok(doc) = ResourceDoc::load(src) {
                write_string(dest, &doc.to_text()?)?;
                return Ok(true);
            }
            if let Ok(mat) = Material::load(src) {
                write_string(dest, &mat.to_text()?)?;
                return Ok(true);
            }
        }
        "tscript" => {
            if let Ok(script) = ScriptDoc::load(src) {
                write_string(dest, &script.to_text()?)?;
                return Ok(true);
            }
        }
        "timport" => {
            if let Ok(side) = ImportSidecar::load(src) {
                write_string(dest, &side.to_text()?)?;
                return Ok(true);
            }
        }
        _ => {}
    }
    copy_bytes(src, dest)?;
    Ok(false)
}

fn export_asset(
    root_canon: &Path,
    assets_dir: &str,
    out: &Path,
    rel: &str,
    missing: &mut BTreeSet<String>,
) -> Result<Option<String>, String> {
    let raw = from_res_path(rel);
    let Some((src, dest_rel)) = copy_referenced(root_canon, assets_dir, out, &raw, missing)? else {
        return Ok(None);
    };
    let dest = out.join(&dest_rel);
    write_resource_text(&src, &dest)?;
    Ok(Some(dest_rel))
}

fn scan_timports(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let walk_root = if root.as_os_str().is_empty() {
        Path::new(".")
    } else {
        root
    };
    let mut stack = vec![walk_root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if name.starts_with('.') || name == "target" || name == "node_modules" {
                    continue;
                }
                stack.push(path);
            } else if path.is_file() && name.to_ascii_lowercase().ends_with(".timport") {
                if let Ok(relative) = path.strip_prefix(walk_root) {
                    if let Some(safe) = safe_relative(&rel_string(relative)) {
                        out.push((path, rel_string(&safe)));
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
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

    let file_name = project_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("projeto.tanima");
    let project_rel = safe_relative(file_name)
        .map(|p| rel_string(&p))
        .filter(|s| s.ends_with(".tanima"))
        .unwrap_or_else(|| "projeto.tanima".to_string());
    let project_text = project.to_text()?;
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

    let mut scene_refs: BTreeSet<String> =
        project.scenes.iter().map(|s| from_res_path(s)).collect();
    scene_refs.insert(from_res_path(&project.main_scene));
    let mut material_refs: BTreeSet<String> = BTreeSet::new();
    let mut asset_refs: BTreeSet<String> = BTreeSet::new();
    let mut script_refs: BTreeSet<String> = BTreeSet::new();
    let mut resource_refs: BTreeSet<String> = BTreeSet::new();
    let mut scene_paths: Vec<String> = Vec::new();
    let mut material_paths: Vec<String> = Vec::new();
    let mut asset_paths: Vec<String> = Vec::new();
    let mut script_paths: Vec<String> = Vec::new();
    let mut resource_paths: Vec<String> = Vec::new();
    let mut import_paths: Vec<String> = Vec::new();
    let mut missing: BTreeSet<String> = BTreeSet::new();
    let mut processed_scenes: BTreeSet<String> = BTreeSet::new();
    let mut pending_scenes: VecDeque<String> = VecDeque::new();
    for s in &scene_refs {
        pending_scenes.push_back(s.clone());
    }

    while let Some(rel) = pending_scenes.pop_front() {
        if !processed_scenes.insert(rel.clone()) {
            continue;
        }
        let Some(safe) = safe_relative(&rel) else {
            missing.insert(format!("caminho de cena inválido: {rel}"));
            continue;
        };
        let cena = if rel == from_res_path(&project.main_scene) {
            main_cena.clone()
        } else {
            let Some(src) = resolve_existing(&root_canon, &project.assets_dir, &rel) else {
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
                if !m.starts_with("sub://") {
                    material_refs.insert(from_res_path(m));
                }
            }
            if let Some(m) = &node.mesh {
                if !m.starts_with("sub://") {
                    asset_refs.insert(from_res_path(m));
                }
            }
            if let Some(s) = &node.script {
                if !s.starts_with("sub://") {
                    script_refs.insert(from_res_path(s));
                }
            }
            if let Some(inst) = &node.instance {
                if !inst.starts_with("uid://") && !inst.starts_with("sub://") {
                    let rel = from_res_path(inst);
                    if scene_refs.insert(rel.clone()) && !processed_scenes.contains(&rel) {
                        pending_scenes.push_back(rel);
                    }
                }
            }
        }
        for ext in &cena.ext_resources {
            let Some(path) = &ext.path else { continue };
            let rel = from_res_path(path);
            let ext_low = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            match ext.type_.as_str() {
                "Scene" => {
                    if scene_refs.insert(rel.clone()) && !processed_scenes.contains(&rel) {
                        pending_scenes.push_back(rel);
                    }
                }
                "Script" => {
                    script_refs.insert(rel);
                }
                "Material" | "StandardMaterial3D" | "ORMMaterial3D" => {
                    material_refs.insert(rel);
                }
                _ if matches!(ext_low.as_str(), "tmat") => {
                    material_refs.insert(rel);
                }
                _ if matches!(ext_low.as_str(), "tscript") => {
                    script_refs.insert(rel);
                }
                _ if matches!(ext_low.as_str(), "tcena") => {
                    if scene_refs.insert(rel.clone()) && !processed_scenes.contains(&rel) {
                        pending_scenes.push_back(rel);
                    }
                }
                _ if matches!(ext_low.as_str(), "trec" | "timport") => {
                    resource_refs.insert(rel);
                }
                _ => {
                    asset_refs.insert(rel);
                }
            }
        }
        let dest_rel = rel_string(&safe);
        match cena.to_text() {
            Ok(text) => write_string(&out.join(&dest_rel), &text)?,
            Err(_) if rel != from_res_path(&project.main_scene) => {
                missing.insert(rel.clone());
                continue;
            }
            Err(e) => return Err(e),
        }
        scene_paths.push(dest_rel);
    }

    // materiais (+ texturas referenciadas)
    for rel in &material_refs {
        let Some((src, dest_rel)) =
            copy_referenced(&root_canon, &project.assets_dir, &out, rel, &mut missing)?
        else {
            continue;
        };
        if let Ok(mat) = Material::load(&src) {
            for tex in mat.texture_paths() {
                asset_refs.insert(from_res_path(tex));
            }
            match mat.to_text() {
                Ok(text) => write_string(&out.join(&dest_rel), &text)?,
                Err(_) => copy_bytes(&src, &out.join(&dest_rel))?,
            }
        } else if let Ok(doc) = ResourceDoc::load(&src) {
            write_string(&out.join(&dest_rel), &doc.to_text()?)?;
        } else {
            copy_bytes(&src, &out.join(&dest_rel))?;
        }
        material_paths.push(dest_rel);
    }

    // recursos .trec/.timport e extras referenciados
    for rel in &resource_refs {
        let Some((src, dest_rel)) =
            copy_referenced(&root_canon, &project.assets_dir, &out, rel, &mut missing)?
        else {
            continue;
        };
        let _ = write_resource_text(&src, &out.join(&dest_rel))?;
        resource_paths.push(dest_rel);
    }

    // assets
    for rel in &asset_refs {
        if let Some(dest_rel) =
            export_asset(&root_canon, &project.assets_dir, &out, rel, &mut missing)?
        {
            asset_paths.push(dest_rel);
        }
    }

    // scripts (.tscript em texto novo; .gd legado copiado como fonte)
    for rel in &script_refs {
        let Some((src, dest_rel)) =
            copy_referenced(&root_canon, &project.assets_dir, &out, rel, &mut missing)?
        else {
            continue;
        };
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "tscript" {
            if let Ok(script) = ScriptDoc::load(&src) {
                write_string(&out.join(&dest_rel), &script.to_text()?)?;
            } else {
                copy_bytes(&src, &out.join(&dest_rel))?;
            }
        } else if ext == "timport" {
            if let Ok(side) = ImportSidecar::load(&src) {
                write_string(&out.join(&dest_rel), &side.to_text()?)?;
            } else {
                copy_bytes(&src, &out.join(&dest_rel))?;
            }
        } else {
            copy_bytes(&src, &out.join(&dest_rel))?;
        }
        script_paths.push(dest_rel);
    }

    // sidecars .timport do projeto (texto novo)
    for (src, rel) in scan_timports(&root_canon) {
        let dest = out.join(&rel);
        if dest.exists() {
            if !import_paths.contains(&rel) {
                import_paths.push(rel);
            }
            continue;
        }
        if let Ok(side) = ImportSidecar::load(&src) {
            write_string(&dest, &side.to_text()?)?;
        } else {
            copy_bytes(&src, &dest)?;
        }
        import_paths.push(rel);
    }

    scene_paths.sort();
    material_paths.sort();
    asset_paths.sort();
    script_paths.sort();
    resource_paths.sort();
    import_paths.sort();
    import_paths.dedup();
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
        resources: resource_paths,
        imports: import_paths,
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

/// Lê o projeto `.tanima` de um bundle (sem montar o mundo). Aceita bundles
/// novos (texto) e antigos (JSON).
pub fn import_project(dir: &Path) -> Result<Project, String> {
    let manifest = load_manifest(dir)?;
    let project_path = project_file_in_bundle(dir, &manifest)?;
    Project::load(&project_path)
}

/// Alias descritivo de `import_project`.
pub fn load_bundle_project(dir: &Path) -> Result<Project, String> {
    import_project(dir)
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
