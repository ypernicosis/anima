//! Standalone export of a game scene.
//!
//! A bundle is a folder with a versioned `manifest.json`, `cena.json` (the
//! scene plus the physics description resolved at export time), an optional
//! `estado.json` (the runner snapshot when a play was active) and the scripts
//! copied under `scripts/`. `import_game` reads the bundle back into a
//! `GameScene`, so export → import is a lossless roundtrip of the scene.

use super::physics::{
    solids_at, triggers, Runner, Solid, Trigger, GRAVITY, JUMP_SPEED, MOVE_SPEED, PLAYER_SIZE,
};
use super::GameScene;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const EXPORT_FORMAT: &str = "anima.game";
pub const EXPORT_VERSION: u32 = 1;
pub const ENGINE: &str = "anima-runner-2d";
pub const MANIFEST_FILE: &str = "manifest.json";
pub const SCENE_FILE: &str = "cena.json";
pub const RUNTIME_FILE: &str = "estado.json";

/// One script referenced by a node. `source` is the path as written in the
/// scene; `file` is where the copy lives inside the bundle (`None` when the
/// source file did not exist at export time).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScriptEntry {
    pub node: u64,
    pub node_name: String,
    pub source: String,
    #[serde(default)]
    pub file: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameManifest {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub engine: String,
    pub scene: String,
    #[serde(default)]
    pub runtime: Option<String>,
    #[serde(default)]
    pub scripts: Vec<ScriptEntry>,
    pub nodes: usize,
    pub solids: usize,
    pub triggers: usize,
}

/// The physics constants and the collision/trigger layout resolved at export
/// time, so a standalone reader knows the world without re-deriving rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicsSpec {
    pub gravity: f32,
    pub move_speed: f32,
    pub jump_speed: f32,
    pub player_size: (f32, f32),
    pub solids: Vec<Solid>,
    pub triggers: Vec<Trigger>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneFile {
    pub version: u32,
    pub scene: GameScene,
    pub physics: PhysicsSpec,
}

/// The runner snapshot when the export happened during a play.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuntimeState {
    pub version: u32,
    pub active: bool,
    pub paused: bool,
    pub time: f32,
    pub steps: u64,
    pub pos: (f32, f32),
    pub vel: (f32, f32),
    pub start: (f32, f32),
    pub on_ground: bool,
    pub ground: Option<u64>,
    pub jumps: u32,
    pub bumps: u32,
    pub areas: Vec<String>,
}

impl RuntimeState {
    pub fn from_runner(r: &Runner) -> RuntimeState {
        RuntimeState {
            version: EXPORT_VERSION,
            active: r.active,
            paused: r.paused,
            time: r.time,
            steps: r.steps,
            pos: r.pos,
            vel: r.vel,
            start: r.start,
            on_ground: r.on_ground,
            ground: r.ground,
            jumps: r.jumps,
            bumps: r.bumps,
            areas: r.areas.clone(),
        }
    }
}

/// What `import_game` reads back from a bundle.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)]
pub struct ExportedGame {
    pub manifest: GameManifest,
    pub scene: SceneFile,
    pub runtime: Option<RuntimeState>,
    /// Bundle-relative path (`scripts/x.gd`) and its bytes.
    pub scripts: Vec<(String, Vec<u8>)>,
}

/// A folder-safe scene name: lowercase ascii, `_` between words.
pub fn slug_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() {
        "cena".into()
    } else {
        out
    }
}

/// Where the export button writes a scene: `Dev/export/<slug>` under the
/// project root.
pub fn export_dir_for(base: &Path, scene_name: &str) -> PathBuf {
    base.join("Dev").join("export").join(slug_name(scene_name))
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(format!(".tmp-{}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(format!("{}: {e}", path.display()))
        }
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|e| format!("json: {e}"))?;
    text.push('\n');
    write_file(path, text.as_bytes())
}

fn script_basename(source: &str) -> String {
    let base = source.rsplit(['/', '\\']).next().unwrap_or(source).trim();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "script.gd".into()
    } else {
        cleaned
    }
}

#[allow(dead_code)]
fn safe_relative(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') || rel.contains(':') {
        return false;
    }
    rel.split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Exports `scene` (and optionally the live `runner`) to `out_dir`.
///
/// Script paths are resolved against `base`; scripts that exist are copied
/// into the bundle, missing ones are listed in the manifest without a file.
/// The bundle is written file by file (manifest last, so a partial export
/// never looks complete).
pub fn export_game(
    scene: &GameScene,
    runner: Option<&Runner>,
    base: &Path,
    out_dir: &Path,
) -> Result<GameManifest, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;

    let mut scripts = Vec::new();
    let mut used: Vec<String> = Vec::new();
    for node in &scene.nodes {
        let Some(source) = &node.script else {
            continue;
        };
        let src = base.join(source);
        let mut entry = ScriptEntry {
            node: node.id,
            node_name: node.name.clone(),
            source: source.clone(),
            file: None,
        };
        if src.is_file() {
            let bytes = std::fs::read(&src).map_err(|e| format!("{}: {e}", src.display()))?;
            let base_name = script_basename(source);
            let mut name = base_name.clone();
            let mut n = 2;
            while used.contains(&name) {
                // "player.gd" -> "player-2.gd"
                name = match base_name.rsplit_once('.') {
                    Some((stem, ext)) => format!("{stem}-{n}.{ext}"),
                    None => format!("{base_name}-{n}"),
                };
                n += 1;
            }
            let rel = format!("scripts/{name}");
            write_file(&out_dir.join(&rel), &bytes)?;
            used.push(name);
            entry.file = Some(rel);
        }
        scripts.push(entry);
    }

    let physics = PhysicsSpec {
        gravity: GRAVITY,
        move_speed: MOVE_SPEED,
        jump_speed: JUMP_SPEED,
        player_size: PLAYER_SIZE,
        solids: solids_at(scene, 0.0),
        triggers: triggers(scene),
    };
    let scene_file = SceneFile {
        version: EXPORT_VERSION,
        scene: scene.clone(),
        physics,
    };
    let runtime = runner.map(RuntimeState::from_runner);
    let runtime_rel = runtime.as_ref().map(|_| RUNTIME_FILE.to_string());
    write_json(&out_dir.join(SCENE_FILE), &scene_file)?;
    match &runtime {
        Some(r) => write_json(&out_dir.join(RUNTIME_FILE), r)?,
        None => {
            // a re-export without a running play must not leave a stale snapshot
            let stale = out_dir.join(RUNTIME_FILE);
            if stale.is_file() {
                let _ = std::fs::remove_file(&stale);
            }
        }
    }
    let manifest = GameManifest {
        format: EXPORT_FORMAT.into(),
        version: EXPORT_VERSION,
        name: scene.name.clone(),
        engine: ENGINE.into(),
        scene: SCENE_FILE.into(),
        runtime: runtime_rel,
        nodes: scene.nodes.len(),
        solids: scene_file.physics.solids.len(),
        triggers: scene_file.physics.triggers.len(),
        scripts,
    };
    write_json(&out_dir.join(MANIFEST_FILE), &manifest)?;
    Ok(manifest)
}

/// Reads a bundle written by [`export_game`] back.
#[allow(dead_code)]
pub fn import_game(dir: &Path) -> Result<ExportedGame, String> {
    let manifest_path = dir.join(MANIFEST_FILE);
    let text = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let manifest: GameManifest =
        serde_json::from_str(&text).map_err(|e| format!("manifesto inválido: {e}"))?;
    if manifest.format != EXPORT_FORMAT {
        return Err(format!(
            "formato desconhecido: {} (esperado {EXPORT_FORMAT})",
            manifest.format
        ));
    }
    if manifest.version == 0 || manifest.version > EXPORT_VERSION {
        return Err(format!(
            "versão {} não suportada (máxima {EXPORT_VERSION})",
            manifest.version
        ));
    }
    if !safe_relative(&manifest.scene) {
        return Err(format!("caminho de cena inválido: {}", manifest.scene));
    }
    let scene_text = std::fs::read_to_string(dir.join(&manifest.scene))
        .map_err(|e| format!("{}: {e}", manifest.scene))?;
    let scene: SceneFile =
        serde_json::from_str(&scene_text).map_err(|e| format!("cena inválida: {e}"))?;
    if scene.version == 0 || scene.version > EXPORT_VERSION {
        return Err(format!(
            "versão da cena {} não suportada (máxima {EXPORT_VERSION})",
            scene.version
        ));
    }
    let runtime = match &manifest.runtime {
        Some(rel) => {
            if !safe_relative(rel) {
                return Err(format!("caminho de estado inválido: {rel}"));
            }
            let text = std::fs::read_to_string(dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
            Some(
                serde_json::from_str::<RuntimeState>(&text)
                    .map_err(|e| format!("estado inválido: {e}"))?,
            )
        }
        None => None,
    };
    let mut scripts = Vec::new();
    for entry in &manifest.scripts {
        let Some(rel) = &entry.file else { continue };
        if !safe_relative(rel) {
            return Err(format!("caminho de script inválido: {rel}"));
        }
        let bytes = std::fs::read(dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        scripts.push((rel.clone(), bytes));
    }
    Ok(ExportedGame {
        manifest,
        scene,
        runtime,
        scripts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studios::dev::game::{GameScene, NodeKind, NodeMotion, PlayInput, Runner};

    fn write(path: &Path, text: &str) {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    fn rich_scene() -> GameScene {
        let mut s = GameScene::demo();
        s.name = "fase 1".into();
        let root = s.nodes.iter().find(|n| n.name == "mundo").unwrap().id;
        // a moving one-way platform
        let plat = s.add(NodeKind::Collision, Some(root));
        let n = s.node_mut(plat).unwrap();
        n.name = "plataforma".into();
        n.x = 520.0;
        n.y = 330.0;
        n.motion = Some(NodeMotion {
            dx: 40.0,
            dy: 0.0,
            period: 3.0,
            phase: 0.25,
        });
        // an enemy with its own script
        let enemy = s.add(NodeKind::Sprite, Some(root));
        let n = s.node_mut(enemy).unwrap();
        n.name = "inimigo".into();
        n.x = 620.0;
        n.y = 382.0;
        n.script = Some("Dev/jogo/scripts/inimigo.gd".into());
        // a trigger area
        let area = s.add(NodeKind::Area, Some(root));
        let n = s.node_mut(area).unwrap();
        n.name = "checkpoint".into();
        n.x = 430.0;
        n.y = 360.0;
        s
    }

    #[test]
    fn exporta_e_importa_a_cena_com_scripts_e_estado() {
        let project = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let player_script = "extends Sprite2D\n\nfunc _ready() -> void:\n\tvar x = 1\n\tx += 1\n";
        let enemy_script = "extends Sprite2D\n\nvar vida = 3\n";
        write(
            &project.path().join("Dev/jogo/scripts/player.gd"),
            player_script,
        );
        write(
            &project.path().join("Dev/jogo/scripts/inimigo.gd"),
            enemy_script,
        );
        let scene = rich_scene();
        // simulate a bit so the exported runtime snapshot has real state
        let mut runner = Runner::start(&scene);
        for _ in 0..45 {
            runner.step(
                &scene,
                1.0 / 60.0,
                PlayInput {
                    right: true,
                    ..Default::default()
                },
            );
        }
        assert!(runner.active);

        let bundle = out.path().join("fase");
        let manifest =
            export_game(&scene, Some(&runner), project.path(), &bundle).expect("exporta");
        assert_eq!(manifest.format, EXPORT_FORMAT);
        assert_eq!(manifest.version, EXPORT_VERSION);
        assert_eq!(manifest.name, "fase 1");
        assert_eq!(manifest.nodes, scene.nodes.len());
        assert_eq!(manifest.solids, 3, "chao, porta e plataforma");
        assert_eq!(manifest.triggers, 1);
        assert_eq!(manifest.scripts.len(), 2);
        assert_eq!(manifest.runtime.as_deref(), Some(RUNTIME_FILE));

        // files on disk
        assert!(bundle.join(MANIFEST_FILE).is_file());
        assert!(bundle.join(SCENE_FILE).is_file());
        assert!(bundle.join(RUNTIME_FILE).is_file());
        assert_eq!(
            std::fs::read_to_string(bundle.join("scripts/player.gd")).unwrap(),
            player_script
        );
        assert_eq!(
            std::fs::read_to_string(bundle.join("scripts/inimigo.gd")).unwrap(),
            enemy_script
        );

        // roundtrip
        let back = import_game(&bundle).expect("importa");
        assert_eq!(back.manifest, manifest);
        assert_eq!(back.scene.version, EXPORT_VERSION);
        assert_eq!(back.scene.scene, scene, "a cena volta idêntica");
        assert_eq!(back.runtime, Some(RuntimeState::from_runner(&runner)));
        let rt = back.runtime.unwrap();
        assert_eq!(rt.pos, runner.pos);
        assert_eq!(rt.time, runner.time);
        assert_eq!(rt.steps, 45);
        assert_eq!(back.scripts.len(), 2);
        assert_eq!(back.scripts[0].0, "scripts/player.gd");
        assert_eq!(back.scripts[0].1, player_script.as_bytes());
        // physics snapshot carries the resolved solids and triggers
        let phys = &back.scene.physics;
        assert_eq!(phys.gravity, GRAVITY);
        assert!(phys.solids.iter().any(|s| s.moving && s.one_way));
        assert_eq!(phys.triggers.len(), 1);
        assert_eq!(phys.triggers[0].name, "checkpoint");
    }

    #[test]
    fn exporta_sem_runner_e_sem_sobras_de_estado() {
        let project = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        write(
            &project.path().join("Dev/jogo/scripts/player.gd"),
            "extends Sprite2D\n",
        );
        let scene = rich_scene();
        let bundle = out.path().join("b");
        let runner = Runner::start(&scene);
        export_game(&scene, Some(&runner), project.path(), &bundle).unwrap();
        assert!(bundle.join(RUNTIME_FILE).is_file());
        // second export without runner: no estado.json, manifest without runtime
        let manifest = export_game(&scene, None, project.path(), &bundle).unwrap();
        assert!(manifest.runtime.is_none());
        assert!(!bundle.join(RUNTIME_FILE).exists());
        let back = import_game(&bundle).unwrap();
        assert!(back.runtime.is_none());
        assert_eq!(back.scene.scene, scene);
    }

    #[test]
    fn script_ausente_fica_no_manifesto_sem_arquivo() {
        let project = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let scene = rich_scene(); // enemy points to a script that was never created
        let bundle = out.path().join("b");
        let manifest = export_game(&scene, None, project.path(), &bundle).unwrap();
        let enemy = manifest
            .scripts
            .iter()
            .find(|s| s.source.ends_with("inimigo.gd"))
            .unwrap();
        assert!(enemy.file.is_none());
        let player = manifest
            .scripts
            .iter()
            .find(|s| s.source.ends_with("player.gd"))
            .unwrap();
        assert!(
            player.file.is_none(),
            "também não existe no projeto temporário"
        );
        let back = import_game(&bundle).unwrap();
        assert!(back.scripts.is_empty());
        assert_eq!(back.scene.scene, scene, "o caminho do script fica na cena");
    }

    #[test]
    fn scripts_com_o_mesmo_nome_nao_se_sobrescrevem() {
        let project = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        write(&project.path().join("Dev/jogo/scripts/a.gd"), "a\n");
        write(&project.path().join("Dev/jogo/scripts/sub/a.gd"), "b\n");
        let mut s = GameScene::new_scene("dup");
        let root = s.nodes[0].id;
        let n1 = s.add(NodeKind::Sprite, Some(root));
        s.node_mut(n1).unwrap().script = Some("Dev/jogo/scripts/a.gd".into());
        let n2 = s.add(NodeKind::Sprite, Some(root));
        s.node_mut(n2).unwrap().script = Some("Dev/jogo/scripts/sub/a.gd".into());
        let bundle = out.path().join("b");
        let manifest = export_game(&s, None, project.path(), &bundle).unwrap();
        let files: Vec<String> = manifest
            .scripts
            .iter()
            .filter_map(|e| e.file.clone())
            .collect();
        assert_eq!(files, vec!["scripts/a.gd", "scripts/a-2.gd"]);
        let back = import_game(&bundle).unwrap();
        assert_eq!(back.scripts[0].1, b"a\n");
        assert_eq!(back.scripts[1].1, b"b\n");
    }

    #[test]
    fn formato_e_versao_sao_conferidos() {
        let out = tempfile::tempdir().unwrap();
        let scene = GameScene::demo();
        let bundle = out.path().join("b");
        export_game(&scene, None, out.path(), &bundle).unwrap();
        let original = std::fs::read_to_string(bundle.join(MANIFEST_FILE)).unwrap();

        // wrong format
        let mut m: GameManifest = serde_json::from_str(&original).unwrap();
        m.format = "outra.coisa".into();
        write(
            &bundle.join(MANIFEST_FILE),
            &serde_json::to_string_pretty(&m).unwrap(),
        );
        let err = import_game(&bundle).unwrap_err();
        assert!(err.contains("formato"), "{err}");

        // future version
        let mut m: GameManifest = serde_json::from_str(&original).unwrap();
        m.version = EXPORT_VERSION + 1;
        write(
            &bundle.join(MANIFEST_FILE),
            &serde_json::to_string_pretty(&m).unwrap(),
        );
        let err = import_game(&bundle).unwrap_err();
        assert!(err.contains("versão"), "{err}");

        // path escaping the bundle is refused
        let mut m: GameManifest = serde_json::from_str(&original).unwrap();
        m.scene = "../fora.json".into();
        write(
            &bundle.join(MANIFEST_FILE),
            &serde_json::to_string_pretty(&m).unwrap(),
        );
        let err = import_game(&bundle).unwrap_err();
        assert!(err.contains("inválido"), "{err}");
    }

    #[test]
    fn o_diretorio_de_exportacao_deriva_do_nome() {
        let base = Path::new("/tmp/projeto");
        assert_eq!(
            export_dir_for(base, "Fase 1 / Floresta"),
            base.join("Dev/export/fase_1_floresta")
        );
        assert_eq!(export_dir_for(base, "  !!! "), base.join("Dev/export/cena"));
        assert_eq!(slug_name("cena"), "cena");
    }
}
