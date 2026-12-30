//! Workspace **Jogo 3D** da área Engine do dev studio.
//!
//! O projeto é um `.tanima` (projeto nativo tipado `[tanima format=2]`), com
//! cenas `.tcena` (`[tcena format=2]`, cenas tipadas com UID, nós, ExtResource/
//! SubResource e instâncias), recursos `.trec`, materiais `.tmat` (alias legado
//! de Material) e scripts `.tscript`/`.timport`, todos lidos e gravados pelo
//! crate `motor` (JSON antigo abre e migra ao salvar). A árvore de cena é por
//! `parent`/`id`; o inspetor edita transform,
//! câmera, luz, colisão, corpo, primitiva, caminhos de asset e o material
//! referenciado. O viewport usa `motor::render_preview` em CPU numa thread de
//! fundo (640×360) e o play roda `motor::World` em passo fixo com
//! `PlayerInput` (WASD/setas, espaço, shift e arrastar o mouse).
//!
//! A **prévia de filme** (o antigo workspace `motor` de fluidos/personagem,
//! `techne_core::engine`) foi acomodada como a segunda aba deste workspace:
//! continua abrindo `.glb` e exportando MP4, sem ficar solta fora da Engine.
//!
//! As ações **Godot** ficam no menu `ponte Godot (opcional)` da barra da cena e
//! usam a crate externa opcional `godot_ponte`: importar um projeto Godot 4
//! vira um projeto Anima novo no cofre (`Dev/godot/...`), exportar escreve o
//! projeto atual numa pasta Godot nova, sem sobrescrever a origem. A tipagem
//! nativa da engine não depende de Godot nem de `godot_ponte`.

use super::peel;
use super::synth;
use techne_gui::icons;
use techne_gui::kit;
use techne_gui::chrome;
use techne_gui::theme::Palette;
use eframe::egui::{self, Color32, RichText, Sense, Stroke};
use godot_ponte::{
    assar_cena_godot, encontrar_cena_por_res, exportar_anima_cena_de, exportar_anima_de,
    importar_cena_isolada, importar_godot, localizar_raiz_godot, origem_do_projeto,
    procurar_projeto_importado_com_cena, resolver_tscn, ProjetoGodot, Relatorio,
};
use motor::cena::{
    BodyDef, CameraDef, Cena, CollisionDef, CollisionShape, LightDef, Node, NodeKind, PrimitiveDef,
};
use motor::material::Material;
use motor::project::{resolve_existing, safe_relative, Project};
use motor::world::{PlayerInput, World};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

/// As quatro abas do workspace Jogo 3D: a cena editável, a antiga prévia de
/// filme/personagem (fluidos do `motor`), a aba **peel**, que tira texturas
/// de fotos, e a aba **mapsynth**, que cresce materiais procedurais e as
/// assenta nos materiais do modelo.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum JogoTab {
    #[default]
    Cena,
    Filme,
    Peel,
    Synth,
}

impl JogoTab {
    pub fn index(self) -> usize {
        match self {
            JogoTab::Cena => 0,
            JogoTab::Filme => 1,
            JogoTab::Peel => 2,
            JogoTab::Synth => 3,
        }
    }

    pub fn from_index(i: usize) -> JogoTab {
        match i {
            1 => JogoTab::Filme,
            2 => JogoTab::Peel,
            3 => JogoTab::Synth,
            _ => JogoTab::Cena,
        }
    }

    #[allow(dead_code)]
    pub fn key(self) -> &'static str {
        match self {
            JogoTab::Cena => "cena",
            JogoTab::Filme => "filme",
            JogoTab::Peel => "peel",
            JogoTab::Synth => "mapsynth",
        }
    }

    #[allow(dead_code)]
    pub fn from_key(s: &str) -> Option<JogoTab> {
        match s
            .trim()
            .to_ascii_lowercase()
            .replace('é', "e")
            .replace('í', "i")
            .as_str()
        {
            "cena" | "cena3d" | "jogo3d" => Some(JogoTab::Cena),
            "filme" | "previa" | "prévia" | "movie" => Some(JogoTab::Filme),
            "peel" | "textura" | "texturas" | "foto" => Some(JogoTab::Peel),
            "mapsynth" | "synth" | "superficies" => Some(JogoTab::Synth),
            _ => None,
        }
    }
}

// ── prévia de filme (antigo motor_ui) ──────────────────────────────────────

/// O viewport antigo de filme/personagem: um worker possui a simulação e o
/// rasterizador; a interface só sobe o último quadro como textura.
pub struct Motor {
    pub tx: Option<Sender<MotorCmd>>,
    pub rx: Option<Receiver<MotorMsg>>,
    pub tex: Option<egui::TextureHandle>,
    pub scene: usize,
    pub playing: bool,
    pub status: String,
    pub model: Option<PathBuf>,
    pub size: (usize, usize),
}

pub enum MotorCmd {
    Scene(usize),
    Play(bool),
    #[allow(dead_code)]
    Shot,
    Export(PathBuf),
}

pub enum MotorMsg {
    Frame(usize, usize, Vec<u8>),
    Status(String),
}

impl Default for Motor {
    fn default() -> Self {
        Motor {
            tx: None,
            rx: None,
            tex: None,
            scene: 0,
            playing: true,
            status: String::new(),
            model: None,
            size: (480, 270),
        }
    }
}

fn find_model(root: &Path) -> Option<PathBuf> {
    let candidates = [
        root.join("Modelos/Andromeda_Kid.glb"),
        root.join("../arte/andromeda/modelos/Andromeda_Kid.glb"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

/// O worker possui a engine: a interface nunca espera por um quadro.
fn start_motor(motor: &mut Motor, model: PathBuf) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<MotorCmd>();
    let (msg_tx, msg_rx) = mpsc::channel::<MotorMsg>();
    motor.tx = Some(cmd_tx);
    motor.rx = Some(msg_rx);
    motor.model = Some(model.clone());
    motor.status = "carregando…".into();
    let (w, h) = motor.size;
    std::thread::spawn(move || {
        let mut engine = techne_core::engine::Engine::new(techne_core::engine::load_glb(&model));
        let mut playing = true;
        let mut last = std::time::Instant::now();
        loop {
            while let Ok(c) = cmd_rx.try_recv() {
                match c {
                    MotorCmd::Scene(i) => engine.set_scene(i),
                    MotorCmd::Play(b) => playing = b,
                    MotorCmd::Shot => {}
                    MotorCmd::Export(path) => {
                        let _ = msg_tx.send(MotorMsg::Status("exportando o filme…".into()));
                        let dir = std::env::temp_dir().join("techne-motor-film");
                        let _ = std::fs::remove_dir_all(&dir);
                        let mut fresh =
                            techne_core::engine::Engine::new(techne_core::engine::load_glb(&model));
                        let done = techne_core::engine::film::render_film(
                            &mut fresh,
                            &dir,
                            1280,
                            720,
                            0,
                            usize::MAX,
                            |_, _| {},
                        );
                        let status = match done {
                            Ok(_) => {
                                let out = path.to_string_lossy().to_string();
                                let st = std::process::Command::new("ffmpeg")
                                    .args(["-y", "-v", "error", "-framerate", "30", "-i"])
                                    .arg(dir.join("%05d.ppm"))
                                    .args([
                                        "-c:v",
                                        "libx264",
                                        "-pix_fmt",
                                        "yuv420p",
                                        "-crf",
                                        "19",
                                        "-movflags",
                                        "+faststart",
                                        &out,
                                    ])
                                    .status();
                                match st {
                                    Ok(s) if s.success() => format!("filme em {out}"),
                                    _ => "o ffmpeg falhou (instale com brew install ffmpeg)"
                                        .to_string(),
                                }
                            }
                            Err(e) => format!("erro ao renderizar: {e}"),
                        };
                        let _ = msg_tx.send(MotorMsg::Status(status));
                    }
                }
            }
            let now = std::time::Instant::now();
            let dt = now.duration_since(last).as_secs_f32().min(0.2);
            last = now;
            if playing {
                engine.update(dt);
            }
            let f = engine.frame(
                w,
                h,
                &techne_core::engine::Compose {
                    split: true,
                    labels: true,
                    exposure: 1.0,
                },
            );
            if msg_tx.send(MotorMsg::Frame(w, h, f.rgba)).is_err() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    });
}

// ── estado do workspace ────────────────────────────────────────────────────

/// Edição em memória de um `.tmat` referenciado por nó.
#[derive(Clone, Debug)]
pub struct MaterialEdit {
    pub material: Material,
    pub dirty: bool,
    /// O arquivo ainda não existe (ou não pôde ser lido); salvar cria.
    pub missing: bool,
}

/// Play ativo do mundo 3D (o play parte de uma cópia do projeto/cena, então
/// parar devolve a cena original intacta).
pub struct PlayState {
    pub world: World,
    pub paused: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub time: f32,
}

struct PreviewJob {
    generation: u64,
    project: Project,
    cena: Cena,
    root: PathBuf,
    w: usize,
    h: usize,
}

struct PreviewDone {
    generation: u64,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    missing: Vec<String>,
    error: Option<String>,
}

struct PreviewWorker {
    tx: Sender<PreviewJob>,
    rx: Receiver<PreviewDone>,
}

impl PreviewWorker {
    fn spawn() -> PreviewWorker {
        let (tx, job_rx) = mpsc::channel::<PreviewJob>();
        let (done_tx, rx) = mpsc::channel::<PreviewDone>();
        std::thread::spawn(move || {
            while let Ok(mut job) = job_rx.recv() {
                // Só o quadro mais recente importa: descarta os antigos.
                while let Ok(next) = job_rx.try_recv() {
                    job = next;
                }
                let done = match World::from_project_and_scene(job.project, job.cena, &job.root) {
                    Ok(world) => {
                        let missing = world.missing_assets.clone();
                        let frame = motor::render_preview(&world, job.w, job.h);
                        PreviewDone {
                            generation: job.generation,
                            width: frame.w,
                            height: frame.h,
                            rgba: frame.rgba,
                            missing,
                            error: None,
                        }
                    }
                    Err(e) => PreviewDone {
                        generation: job.generation,
                        width: job.w,
                        height: job.h,
                        rgba: Vec::new(),
                        missing: Vec::new(),
                        error: Some(e),
                    },
                };
                if done_tx.send(done).is_err() {
                    break;
                }
            }
        });
        PreviewWorker { tx, rx }
    }
}

const PREVIEW_W: usize = 640;
const PREVIEW_H: usize = 360;
/// Quantas linhas de saída/eventos o play guarda.
const PLAY_LOG_MAX: usize = 48;

pub struct Jogo3D {
    pub project: Project,
    pub cena: Cena,
    pub project_path: Option<PathBuf>,
    pub active_scene: String,
    pub selected: Option<String>,
    pub dirty_project: bool,
    pub dirty_scene: bool,
    pub tab: JogoTab,
    pub status: String,
    pub materials: BTreeMap<String, MaterialEdit>,
    pub last_missing: Vec<String>,
    pub preview_tex: Option<egui::TextureHandle>,
    preview_dirty: bool,
    preview_in_flight: bool,
    preview_generation: u64,
    preview_worker: Option<PreviewWorker>,
    preview_error: Option<String>,
    pub play: Option<PlayState>,
    pub play_log: Vec<String>,
    confirm_delete: Option<String>,
    /// Antigo preview de filme/personagem (`motor_ui`).
    pub motor: Motor,
    /// Aba peel: extração de texturas de fotos para os materiais.
    pub peel: peel::Peel,
    /// Aba mapsynth: materiais procedurais gerados em CPU.
    pub synth: synth::Synth,
    /// Pedido de abrir as ferramentas de cidade dentro da techne engine (lido pelo Dev).
    pub open_city_tool: bool,
    /// Widget flutuante da árvore de cena aberto (fechado = viewport limpo).
    pub show_tree: bool,
    /// Widget flutuante do inspetor aberto.
    pub show_inspector: bool,
    /// Pasta do projeto Godot de origem, lembrada para assar cenas de runtime.
    godot_origem: Option<PathBuf>,
    /// Bake de cena Godot rodando em segundo plano.
    godot_bake_rx: Option<mpsc::Receiver<Result<godot_ponte::RelatorioAssado, String>>>,
    scene_undo: Vec<Cena>,
    scene_redo: Vec<Cena>,
    pub scene_history: techne_gui::history::Feed,
    scene_pushed: bool,
    last_viewport: Option<egui::Rect>,
    last_export: Option<PathBuf>,
    undo_limit: usize,
}

/// Cena inicial do projeto novo: câmera, luz direcional, chão com primitiva e
/// colisão, e um corpo de personagem para o play começar jogável.
pub fn starter_cena(name: &str) -> Cena {
    let mut cena = Cena::new(name);
    let mundo = Node::new("mundo", "Mundo", NodeKind::Node3d);

    let mut chao = Node::new("chao", "Chão", NodeKind::StaticBody)
        .with_parent("mundo")
        .at(0.0, -0.25, 0.0);
    chao.primitive = Some(PrimitiveDef::Box {
        size: [20.0, 0.5, 20.0],
    });
    chao.collision = Some(CollisionDef {
        shape: CollisionShape::Box,
        size: Some([20.0, 0.5, 20.0]),
        radius: None,
        height: None,
        trigger: false,
    });

    let mut camera = Node::new("camera", "Câmera", NodeKind::Camera)
        .with_parent("mundo")
        .at(0.0, 4.0, 8.0);
    camera.transform.rotation = euler_deg_to_quat([-26.565, 0.0, 0.0]);
    camera.camera = Some(CameraDef {
        fov: 60.0,
        near: 0.05,
        far: 500.0,
        active: false,
        ..Default::default()
    });

    let mut sol = Node::new("sol", "Sol", NodeKind::DirectionalLight)
        .with_parent("mundo")
        .at(0.0, 6.0, 0.0);
    sol.transform.rotation = euler_deg_to_quat([-35.0, 0.0, 0.0]);
    sol.light = Some(LightDef {
        color: [1.0, 0.97, 0.9],
        energy: 1.2,
        range: 20.0,
        angle: 45.0,
        ..Default::default()
    });

    let mut heroi = Node::new("heroi", "Herói", NodeKind::CharacterBody).with_parent("mundo");
    heroi.collision = Some(CollisionDef {
        shape: CollisionShape::Capsule,
        size: None,
        radius: Some(0.35),
        height: Some(1.8),
        trigger: false,
    });
    heroi.body = Some(BodyDef::default());

    cena.nodes = vec![mundo, chao, camera, sol, heroi];
    cena
}

impl Default for Jogo3D {
    fn default() -> Self {
        // O starter implícito (ao abrir o estúdio) não conta como alteração
        // não salva; já `new_starter` explícito (botão "novo") conta.
        let mut state = Jogo3D::new_starter("projeto");
        state.dirty_project = false;
        state.dirty_scene = false;
        state
    }
}

impl Jogo3D {
    fn base_state(
        project: Project,
        cena: Cena,
        project_path: Option<PathBuf>,
        active_scene: String,
    ) -> Jogo3D {
        let selected = cena.nodes.first().map(|n| n.id.clone());
        let godot_origem = godot_origem_do_projeto(&project);
        Jogo3D {
            project,
            cena,
            project_path,
            active_scene,
            selected,
            dirty_project: false,
            dirty_scene: false,
            tab: JogoTab::Cena,
            status: String::new(),
            materials: BTreeMap::new(),
            last_missing: Vec::new(),
            preview_tex: None,
            preview_dirty: true,
            preview_in_flight: false,
            preview_generation: 0,
            preview_worker: None,
            preview_error: None,
            play: None,
            play_log: Vec::new(),
            confirm_delete: None,
            motor: Motor::default(),
            peel: peel::Peel::default(),
            synth: synth::Synth::default(),
            open_city_tool: false,
            show_tree: false,
            show_inspector: false,
            godot_origem,
            godot_bake_rx: None,
            scene_undo: Vec::new(),
            scene_redo: Vec::new(),
            scene_history: techne_gui::history::Feed::fresh(),
            scene_pushed: false,
            last_viewport: None,
            last_export: None,
            undo_limit: 64,
        }
    }

    /// Projeto novo em memória (ainda sem arquivo `.tanima`), com a cena mínima.
    pub fn new_starter(name: impl Into<String>) -> Jogo3D {
        let project = Project::new(name);
        let cena = starter_cena("main");
        let mut state = Jogo3D::base_state(project.clone(), cena, None, project.main_scene.clone());
        state.dirty_project = true;
        state.dirty_scene = true;
        state.status = "novo projeto 3D · salve como… para gravar o .tanima".into();
        state
    }

    /// Lê um projeto `.tanima` e a cena principal.
    pub fn load_project(path: &Path) -> Result<Jogo3D, String> {
        let project = Project::load(path)?;
        let root = project_root_of(path);
        let scene_path = resolve_existing(&root, &project.assets_dir, &project.main_scene)
            .ok_or_else(|| format!("cena principal não encontrada: {}", project.main_scene))?;
        let cena = Cena::load(&scene_path)?;
        let mut state = Jogo3D::base_state(
            project.clone(),
            cena,
            Some(path.to_path_buf()),
            project.main_scene.clone(),
        );
        state.status = format!(
            "projeto aberto: {} · {} nós",
            project.name,
            state.cena.nodes.len()
        );
        Ok(state)
    }

    /// Importa um bundle `anima.game` v2 e o deixa editável.
    pub fn import_bundle(dir: &Path) -> Result<Jogo3D, String> {
        let imported = motor::import_game(dir)?;
        let manifest = imported.manifest;
        let root = imported.root;
        let project = imported.project;
        let project_path = project_file_in_bundle(&root, &manifest)
            .ok_or_else(|| format!("projeto .tanima não encontrado no bundle {}", dir.display()))?;
        let scene_path = resolve_existing(&root, &project.assets_dir, &project.main_scene)
            .ok_or_else(|| {
                format!(
                    "cena principal não encontrada no bundle: {}",
                    project.main_scene
                )
            })?;
        let cena = Cena::load(&scene_path)?;
        let nodes = cena.nodes.len();
        let mut state = Jogo3D::base_state(
            project.clone(),
            cena,
            Some(project_path),
            project.main_scene.clone(),
        );
        state.status = format!(
            "bundle importado: {} · {nodes} nós · {} assets · {} cenas",
            manifest.name,
            manifest.assets.len(),
            manifest.scenes.len()
        );
        if !manifest.missing.is_empty() {
            state.last_missing = manifest.missing.clone();
        }
        Ok(state)
    }

    /// Substitui o workspace pelo estado carregado, preservando a prévia de
    /// filme e o trabalho das abas peel e mapsynth (o trabalho de textura não
    /// some ao trocar de projeto).
    fn replace_with(&mut self, mut loaded: Jogo3D) {
        let motor = std::mem::take(&mut self.motor);
        let peel = std::mem::take(&mut self.peel);
        let synth = std::mem::take(&mut self.synth);
        loaded.motor = motor;
        loaded.peel = peel;
        loaded.synth = synth;
        *self = loaded;
    }

    /// Pasta raiz do projeto (onde ficam cenas/assets); sem `.tanima` salvo,
    /// cai na raiz do cofre recebida.
    pub fn project_dir(&self, vault_root: &Path) -> PathBuf {
        self.project_path
            .as_ref()
            .map(|p| project_root_of(p))
            .unwrap_or_else(|| vault_root.to_path_buf())
    }

    pub fn active_scene_rel(&self) -> String {
        if self.active_scene.trim().is_empty() {
            self.project.main_scene.clone()
        } else {
            self.active_scene.clone()
        }
    }

    /// Há qualquer alteração 3D pendente (projeto, cena ou material)?
    pub fn has_unsaved(&self) -> bool {
        self.dirty_project || self.dirty_scene || self.materials.values().any(|m| m.dirty)
    }

    /// Salva o trabalho pendente antes de trocar/abrir/criar algo. Sem
    /// `.tanima`, recusa para não descartar um projeto novo sem aviso.
    fn save_before_switch(&mut self, root: Option<&Path>, action: &str) -> Result<(), String> {
        if !self.has_unsaved() {
            return Ok(());
        }
        let Some(project_path) = self.project_path.clone() else {
            return Err(format!(
                "salve o projeto 3D antes de {action}: ele ainda não tem arquivo .tanima."
            ));
        };
        let root = root
            .map(Path::to_path_buf)
            .unwrap_or_else(|| project_root_of(&project_path));
        self.save(&root)
            .map_err(|e| format!("não consegui salvar antes de {action}: {e}"))
    }

    pub fn scene_path(&self, vault_root: &Path, rel: &str) -> Result<PathBuf, String> {
        let safe = safe_relative_path(rel, "cena")?;
        let root = self.project_dir(vault_root);
        Ok(
            resolve_existing(&root, &self.project.assets_dir, &safe.to_string_lossy())
                .unwrap_or_else(|| root.join(&safe)),
        )
    }

    /// Salva projeto, cena ativa e materiais sujos; chamar só com `.tanima` já
    /// definido (`save_as` ou `load_project`).
    pub fn save(&mut self, vault_root: &Path) -> Result<(), String> {
        let Some(path) = self.project_path.clone() else {
            return Err("projeto sem caminho — use salvar como…".into());
        };
        let root_dir = self.project_dir(vault_root);
        if self.active_scene.trim().is_empty() {
            self.active_scene = self.project.main_scene.clone();
        }
        let _ = safe_relative_path(&self.active_scene, "cena")?;
        if !self.project.scenes.contains(&self.active_scene) {
            self.project.scenes.push(self.active_scene.clone());
        }
        self.project.normalize();
        self.project.validate()?;
        self.cena.validate()?;
        for (rel, edit) in &self.materials {
            if edit.dirty {
                let _ = safe_relative_path(rel, "material")?;
                let mut material = edit.material.clone();
                material.normalize();
                material.validate()?;
            }
        }
        let scene_path = self.scene_path(vault_root, &self.active_scene)?;
        self.project.save(&path)?;
        self.cena.save(&scene_path)?;
        for rel in self.materials.keys().cloned().collect::<Vec<_>>() {
            let dirty = self.materials.get(&rel).is_some_and(|m| m.dirty);
            if dirty {
                self.save_material(&root_dir, &rel)?;
            }
        }
        self.dirty_project = false;
        self.dirty_scene = false;
        let rel = path
            .strip_prefix(vault_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.to_string_lossy().into_owned());
        self.status = format!(
            "salvo: {rel} · {} nós · cena {}",
            self.cena.nodes.len(),
            self.active_scene
        );
        Ok(())
    }

    /// Define o caminho do projeto e grava tudo (projeto + cena + materiais).
    pub fn save_as(&mut self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
        }
        let new_root = project_root_of(path);
        if let Some(old_path) = self.project_path.clone() {
            let old_root = project_root_of(&old_path);
            let same_root = match (
                std::fs::canonicalize(&old_root),
                std::fs::canonicalize(&new_root),
            ) {
                (Ok(a), Ok(b)) => a == b,
                _ => old_root == new_root,
            };
            if !same_root {
                self.copy_extra_project_files(&old_root, &new_root)?;
            }
        }
        self.project_path = Some(path.to_path_buf());
        self.save(&new_root)
    }

    /// Copia para a nova raiz (sem sobrescrever) as demais cenas do projeto,
    /// os materiais referenciados e os assets/scripts/texturas encontrados.
    fn copy_extra_project_files(&self, old_root: &Path, new_root: &Path) -> Result<(), String> {
        if !old_root.exists() {
            return Ok(());
        }
        let old_can = std::fs::canonicalize(old_root).map_err(|e| {
            format!(
                "não consegui resolver a pasta antiga do projeto {}: {e}",
                old_root.display()
            )
        })?;
        let assets_dir = self.project.assets_dir.as_str();
        let active_rel = self.active_scene_rel();
        let mut scene_rels = BTreeSet::new();
        for rel in &self.project.scenes {
            scene_rels.insert(rel.clone());
        }
        if !self.project.main_scene.trim().is_empty() {
            scene_rels.insert(self.project.main_scene.clone());
        }
        if !active_rel.trim().is_empty() {
            scene_rels.insert(active_rel.clone());
        }
        let mut materials = BTreeSet::new();
        let mut assets = BTreeSet::new();
        collect_scene_refs(&self.cena, &mut materials, &mut assets);
        for rel in &scene_rels {
            if *rel == active_rel {
                continue;
            }
            let Some(src) = resolve_existing(old_root, assets_dir, rel) else {
                continue;
            };
            if let Ok(cena) = Cena::load(&src) {
                collect_scene_refs(&cena, &mut materials, &mut assets);
            }
        }
        for rel in self.materials.keys() {
            materials.insert(rel.clone());
        }
        for rel in &materials {
            if let Some(edit) = self.materials.get(rel) {
                for tex in edit.material.texture_paths() {
                    assets.insert(tex.to_string());
                }
            } else if let Some(src) = resolve_existing(old_root, assets_dir, rel) {
                if let Ok(mat) = Material::load(&src) {
                    for tex in mat.texture_paths() {
                        assets.insert(tex.to_string());
                    }
                }
            }
        }
        for rel in scene_rels
            .iter()
            .chain(materials.iter())
            .chain(assets.iter())
        {
            copy_project_file(&old_can, new_root, assets_dir, rel)?;
        }
        Ok(())
    }

    fn save_scene_only(&mut self, vault_root: &Path) -> Result<(), String> {
        let rel = self.active_scene_rel();
        let path = self.scene_path(vault_root, &rel)?;
        self.cena.save(&path)?;
        self.dirty_scene = false;
        Ok(())
    }

    fn next_scene_rel(&self) -> String {
        for n in 1..10_000 {
            let rel = format!("cenas/cena{n}.tcena");
            if !self.project.scenes.contains(&rel) && rel != self.project.main_scene {
                return rel;
            }
        }
        "cenas/nova.tcena".into()
    }

    /// Cria uma cena nova mínima e a torna ativa.
    pub fn new_scene(&mut self) -> Result<String, String> {
        self.save_before_switch(None, "criar uma cena nova")?;
        let rel = self.next_scene_rel();
        let _ = safe_relative_path(&rel, "cena")?;
        let name = Path::new(&rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("cena")
            .to_string();
        let cena = starter_cena(&name);
        self.clear_undo();
        self.cena = cena;
        self.active_scene = rel.clone();
        self.project.scenes.push(rel.clone());
        self.selected = self.cena.nodes.first().map(|n| n.id.clone());
        self.dirty_project = true;
        self.dirty_scene = true;
        self.confirm_delete = None;
        self.materials.clear();
        self.preview_dirty = true;
        self.status = format!("nova cena: {rel} · salve para gravar");
        Ok(rel)
    }

    /// Carrega uma cena listada em `project.scenes`.
    pub fn load_scene(&mut self, rel: &str, vault_root: &Path) -> Result<(), String> {
        let path = self.scene_path(vault_root, rel)?;
        self.save_before_switch(Some(vault_root), "trocar de cena")?;
        let cena = Cena::load(&path)?;
        if !self.project.scenes.iter().any(|s| s == rel) {
            self.project.scenes.push(rel.to_string());
            self.dirty_project = true;
        }
        self.clear_undo();
        self.cena = cena;
        self.active_scene = rel.to_string();
        self.selected = self.cena.nodes.first().map(|n| n.id.clone());
        self.dirty_scene = false;
        self.confirm_delete = None;
        self.materials.clear();
        self.preview_dirty = true;
        self.status = format!("cena carregada: {rel} · {} nós", self.cena.nodes.len());
        Ok(())
    }

    /// Abre um `.tcena` solto. Dentro da pasta do projeto, entra na lista de
    /// cenas; fora (ou sem projeto), vira a cena principal de um projeto novo
    /// cuja pasta é a do arquivo.
    pub fn open_scene_file(&mut self, path: &Path) -> Result<(), String> {
        let cena = Cena::load(path)?;
        self.save_before_switch(None, "abrir outra cena")?;
        if let Some(project_root) = self.project_path.as_ref().map(|p| project_root_of(p)) {
            if let Ok(rel) = path.strip_prefix(&project_root) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                let _ = safe_relative_path(&rel, "cena")?;
                if !self.project.scenes.contains(&rel) {
                    self.project.scenes.push(rel.clone());
                    self.dirty_project = true;
                }
                self.clear_undo();
                self.cena = cena;
                self.active_scene = rel.clone();
                self.selected = self.cena.nodes.first().map(|n| n.id.clone());
                self.dirty_scene = false;
                self.confirm_delete = None;
                self.materials.clear();
                self.preview_dirty = true;
                self.status = format!("cena aberta: {rel} · {} nós", self.cena.nodes.len());
                return Ok(());
            }
        }
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| format!("arquivo de cena inválido: {}", path.display()))?;
        let _ = safe_relative_path(&file, "cena")?;
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "projeto".into());
        let mut project = Project::new(name);
        project.main_scene = file.clone();
        project.scenes = vec![file.clone()];
        self.clear_undo();
        self.project = project;
        self.project_path = Some(dir.join("projeto.tanima"));
        self.active_scene = file;
        self.cena = cena;
        self.selected = self.cena.nodes.first().map(|n| n.id.clone());
        self.dirty_project = true;
        self.dirty_scene = false;
        self.confirm_delete = None;
        self.materials.clear();
        self.preview_dirty = true;
        self.status = format!("cena aberta: {} · salve o projeto novo", path.display());
        Ok(())
    }

    pub fn replace_project_file(&mut self, path: &Path) -> Result<(), String> {
        let loaded = Jogo3D::load_project(path)?;
        self.save_before_switch(None, "abrir outro projeto")?;
        self.replace_with(loaded);
        Ok(())
    }

    pub fn import_bundle_replace(&mut self, dir: &Path) -> Result<(), String> {
        let loaded = Jogo3D::import_bundle(dir)?;
        self.save_before_switch(None, "importar um bundle")?;
        self.replace_with(loaded);
        Ok(())
    }

    /// Exporta o bundle `anima.game` v2; grava antes se houver edição pendente.
    pub fn export_bundle(
        &mut self,
        vault_root: &Path,
        out_dir: &Path,
    ) -> Result<motor::GameManifest, String> {
        if self.project_path.is_none() {
            return Err("salve o projeto (.tanima) antes de exportar o jogo.".into());
        }
        if self.has_unsaved() {
            self.save(vault_root)?;
        }
        let path = self
            .project_path
            .clone()
            .ok_or_else(|| "projeto sem caminho".to_string())?;
        let manifest = motor::export_game(&path, out_dir)?;
        self.last_export = Some(out_dir.to_path_buf());
        self.status = format!(
            "jogo exportado: {} · {} nós · {} cenas · {} materiais · {} assets · {} ausentes",
            out_dir.display(),
            manifest.nodes,
            manifest.scenes.len(),
            manifest.materials.len(),
            manifest.assets.len(),
            manifest.missing.len()
        );
        if !manifest.missing.is_empty() {
            self.last_missing = manifest.missing.clone();
        }
        Ok(manifest)
    }

    // ── árvore de cena ────────────────────────────────────────────────────

    fn next_node_id(&self) -> String {
        for n in 1..1_000_000 {
            let id = format!("n{n}");
            if self.cena.node(&id).is_none() {
                return id;
            }
        }
        "n".into()
    }

    fn unique_name(&self, parent: Option<&str>, base: &str) -> String {
        let base = if base.trim().is_empty() { "nó" } else { base };
        let mut candidate = base.to_string();
        let mut n = 2;
        while self
            .cena
            .nodes
            .iter()
            .any(|node| node.parent.as_deref() == parent && node.name == candidate)
        {
            candidate = format!("{base} {n}");
            n += 1;
        }
        candidate
    }

    fn default_node_for(&self, id: String, kind: NodeKind, parent: Option<String>) -> Node {
        let label = kind_label(kind);
        let name = self.unique_name(parent.as_deref(), label);
        let mut node = Node::new(id, name, kind);
        node.parent = parent;
        match kind {
            NodeKind::MeshInstance => {
                node.primitive = Some(PrimitiveDef::Box {
                    size: [1.0, 1.0, 1.0],
                });
            }
            NodeKind::Camera => node.camera = Some(CameraDef::default()),
            NodeKind::DirectionalLight | NodeKind::OmniLight | NodeKind::SpotLight => {
                node.light = Some(LightDef::default());
            }
            NodeKind::StaticBody | NodeKind::CollisionShape => {
                node.collision = Some(CollisionDef::default());
            }
            NodeKind::CharacterBody => {
                node.collision = Some(CollisionDef {
                    shape: CollisionShape::Capsule,
                    size: None,
                    radius: Some(0.35),
                    height: Some(1.8),
                    trigger: false,
                });
                node.body = Some(BodyDef::default());
            }
            NodeKind::RigidBody => {
                node.collision = Some(CollisionDef {
                    shape: CollisionShape::Sphere,
                    size: None,
                    radius: Some(0.4),
                    height: None,
                    trigger: false,
                });
                node.body = Some(BodyDef::default());
            }
            NodeKind::Area => {
                node.collision = Some(CollisionDef {
                    shape: CollisionShape::Box,
                    size: Some([1.0, 1.0, 1.0]),
                    radius: None,
                    height: None,
                    trigger: true,
                });
            }
            _ => {}
        }
        node
    }

    /// Ordem de árvore (pai antes dos filhos) com profundidade.
    pub fn ordered(&self) -> Vec<(String, usize)> {
        ordered_nodes(&self.cena)
    }

    pub fn selected_or_first(&self) -> Option<String> {
        self.selected
            .clone()
            .filter(|id| self.cena.node(id).is_some())
            .or_else(|| self.cena.nodes.first().map(|n| n.id.clone()))
    }

    pub fn add_node(&mut self, kind: NodeKind, parent: Option<String>) -> String {
        let parent = parent.filter(|id| self.cena.node(id).is_some());
        let id = self.next_node_id();
        let node = self.default_node_for(id.clone(), kind, parent);
        self.remember_scene();
        self.cena.nodes.push(node);
        self.selected = Some(id.clone());
        self.dirty_scene = true;
        self.confirm_delete = None;
        self.preview_dirty = true;
        self.status = format!("nó criado: {id} ({})", kind_label(kind));
        id
    }

    pub fn subtree_ids(&self, id: &str) -> Vec<String> {
        let mut out = vec![id.to_string()];
        let mut i = 0;
        while i < out.len() {
            let parent = out[i].clone();
            i += 1;
            for node in &self.cena.nodes {
                if node.parent.as_deref() == Some(parent.as_str()) && !out.contains(&node.id) {
                    out.push(node.id.clone());
                }
            }
        }
        out
    }

    /// Remove o nó e todos os descendentes; devolve quantos saíram.
    pub fn remove_node(&mut self, id: &str) -> usize {
        if self.cena.node(id).is_none() {
            return 0;
        }
        let ids = self.subtree_ids(id);
        self.remember_scene();
        self.cena.nodes.retain(|n| !ids.contains(&n.id));
        let removed = ids.len();
        self.selected = self.cena.nodes.first().map(|n| n.id.clone());
        self.dirty_scene = true;
        self.confirm_delete = None;
        self.preview_dirty = true;
        self.status = format!("removido: {id} e {removed} nó(s) da subárvore");
        removed
    }

    /// Renomeia o nó; vazio ou igual não muda nada. Devolve se mudou.
    pub fn rename_node(&mut self, id: &str, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let Some(node) = self.cena.node(id) else {
            return false;
        };
        if node.name == name {
            return false;
        }
        let parent = node.parent.clone();
        let unique = self.unique_name(parent.as_deref(), name);
        self.remember_scene();
        if let Some(node) = self.cena.nodes.iter_mut().find(|n| n.id == id) {
            node.name = unique.clone();
        }
        self.dirty_scene = true;
        self.preview_dirty = true;
        self.status = format!("{id} renomeado para «{unique}»");
        true
    }

    // ── desfazer/refazer da cena (histórico unificado) ───────────────────

    fn remember_scene(&mut self) {
        if self.scene_undo.last() == Some(&self.cena) {
            self.scene_pushed = true;
            return;
        }
        if self.scene_undo.len() >= self.undo_limit {
            self.scene_undo.remove(0);
        }
        self.scene_undo.push(self.cena.clone());
        self.scene_redo.clear();
        self.scene_history.push("editar cena 3d");
        self.scene_pushed = true;
    }

    /// Registra a cena anterior se algo mudou neste quadro (edições do
    /// inspetor que não passam por `add_node`/`remove_node`/`rename_node`).
    pub fn scene_changed(&mut self, before: &Cena) -> bool {
        if &self.cena == before {
            return false;
        }
        if !self.scene_pushed {
            if self.scene_undo.len() >= self.undo_limit {
                self.scene_undo.remove(0);
            }
            self.scene_undo.push(before.clone());
            self.scene_redo.clear();
            self.scene_history.push("editar cena 3d");
        }
        self.dirty_scene = true;
        self.preview_dirty = true;
        true
    }

    pub fn undo_scene(&mut self, root: &Path) -> bool {
        let Some(prev) = self.scene_undo.pop() else {
            self.status = "nada para desfazer na cena.".into();
            return false;
        };
        self.scene_redo.push(self.cena.clone());
        self.cena = prev;
        self.selected = self.selected_or_first();
        self.confirm_delete = None;
        self.materials.clear();
        if self.project_path.is_some() {
            if let Err(e) = self.save_scene_only(root) {
                self.status = format!("desfeito em memória; não consegui gravar: {e}");
            } else {
                self.status = "cena restaurada e gravada.".into();
            }
        } else {
            self.dirty_scene = true;
            self.status = "cena restaurada (projeto ainda sem arquivo).".into();
        }
        self.preview_dirty = true;
        self.scene_history.note_undo();
        true
    }

    pub fn redo_scene(&mut self, root: &Path) -> bool {
        let Some(next) = self.scene_redo.pop() else {
            self.status = "nada para refazer na cena.".into();
            return false;
        };
        self.scene_undo.push(self.cena.clone());
        self.cena = next;
        self.selected = self.selected_or_first();
        self.confirm_delete = None;
        self.materials.clear();
        if self.project_path.is_some() {
            if let Err(e) = self.save_scene_only(root) {
                self.status = format!("refeito em memória; não consegui gravar: {e}");
            } else {
                self.status = "cena refeita e gravada.".into();
            }
        } else {
            self.dirty_scene = true;
            self.status = "cena refeita (projeto ainda sem arquivo).".into();
        }
        self.preview_dirty = true;
        self.scene_history.note_redo();
        true
    }

    pub fn clear_undo(&mut self) {
        self.scene_undo.clear();
        self.scene_redo.clear();
        self.scene_history.clear();
        self.scene_pushed = false;
    }

    // ── materiais ─────────────────────────────────────────────────────────

    /// Garante que o `.tmat` do nó selecionado foi lido para edição.
    pub fn sync_material(&mut self, vault_root: &Path, node_id: &str) -> Result<(), String> {
        let Some(rel) = self.cena.node(node_id).and_then(|n| n.material.clone()) else {
            return Ok(());
        };
        let _ = safe_relative_path(&rel, "material")?;
        if self.materials.contains_key(&rel) {
            return Ok(());
        }
        let root = self.project_dir(vault_root);
        let stem = Path::new(&rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("material")
            .to_string();
        let (material, missing) = match resolve_existing(&root, &self.project.assets_dir, &rel) {
            Some(path) => match Material::load(&path) {
                Ok(m) => (m, false),
                Err(e) => {
                    self.status =
                        format!("material inválido ({e}); editando um padrão para regravar");
                    (Material::new(stem, [0.8, 0.8, 0.8, 1.0]), true)
                }
            },
            None => (Material::new(stem, [0.8, 0.8, 0.8, 1.0]), true),
        };
        self.materials.insert(
            rel,
            MaterialEdit {
                material,
                dirty: false,
                missing,
            },
        );
        Ok(())
    }

    /// Grava o `.tmat` editado (cria se ainda não existia).
    pub fn save_material(&mut self, vault_root: &Path, rel: &str) -> Result<(), String> {
        let safe = safe_relative_path(rel, "material")?;
        let root = self.project_dir(vault_root);
        let path = resolve_existing(&root, &self.project.assets_dir, rel)
            .unwrap_or_else(|| root.join(&safe));
        let edit = self
            .materials
            .get_mut(rel)
            .ok_or_else(|| format!("material não carregado: {rel}"))?;
        edit.material.normalize();
        edit.material.validate()?;
        edit.material.save(&path)?;
        edit.dirty = false;
        edit.missing = false;
        self.status = format!("material salvo: {rel}");
        self.preview_dirty = true;
        Ok(())
    }

    // ── play ──────────────────────────────────────────────────────────────

    pub fn play_running(&self) -> bool {
        self.play.is_some()
    }

    pub fn play_paused(&self) -> bool {
        self.play.as_ref().is_some_and(|p| p.paused)
    }

    /// Inicia o play a partir do projeto/cena em memória; assets são
    /// resolvidos na pasta do projeto.
    pub fn play_start(&mut self, vault_root: &Path) -> Result<(), String> {
        let root = self.project_dir(vault_root);
        let mut project = self.project.clone();
        project.normalize();
        project.validate()?;
        self.cena.validate()?;
        let world = World::from_project_and_scene(project, self.cena.clone(), &root)?;
        let missing = world.missing_assets.clone();
        let pos = match world.character_pos() {
            Some(p) => format!("({:.1}, {:.1}, {:.1})", p.x, p.y, p.z),
            None => "sem character_body (só física de corpos/áreas)".into(),
        };
        self.play = Some(PlayState {
            world,
            paused: false,
            yaw: std::f32::consts::PI,
            pitch: 0.2,
            time: 0.0,
        });
        self.last_missing = missing.clone();
        self.play_log.clear();
        self.log_play(format!(
            "$ jogar · {} · personagem {pos}",
            self.project.name
        ));
        for m in &missing {
            self.log_play(format!("asset ausente: {m}"));
        }
        self.status = "play · WASD/setas move · espaço pula · shift corre · arraste o mouse gira a câmera de acompanhamento (câmera ativa de nó tem prioridade) · f6 pausa · f8 para".into();
        self.preview_dirty = true;
        Ok(())
    }

    pub fn play_toggle_pause(&mut self) {
        let Some(play) = self.play.as_mut() else {
            self.status = "play não está rodando.".into();
            return;
        };
        play.paused = !play.paused;
        self.status = if play.paused {
            "play pausado.".into()
        } else {
            "play seguindo.".into()
        };
    }

    pub fn play_stop(&mut self) {
        if self.play.take().is_some() {
            self.status = "play parado · a cena editada continua intacta.".into();
            self.log_play("— play parado · mundo descartado —");
            self.preview_dirty = true;
        }
    }

    fn log_play(&mut self, line: impl Into<String>) {
        self.play_log.push(line.into());
        if self.play_log.len() > PLAY_LOG_MAX {
            self.play_log.remove(0);
        }
    }

    /// Um passo de simulação com o input dado (usado pelo play da UI e pelos
    /// testes determinísticos).
    pub fn step_play(&mut self, dt: f32, input: &PlayerInput, correndo: bool) {
        let (events, time) = {
            let Some(play) = self.play.as_mut() else {
                return;
            };
            if play.paused {
                return;
            }
            play.world
                .update_running(dt.clamp(0.0, 0.05), input, correndo);
            play.time += dt.clamp(0.0, 0.05);
            (play.world.take_events(), play.time)
        };
        for ev in events {
            self.log_play(format!(
                "gatilho {} · {} · t {:.2}s",
                ev.area,
                if ev.entered { "entrou" } else { "saiu" },
                time
            ));
        }
        self.preview_dirty = true;
    }

    fn advance_play(&mut self, ctx: &egui::Context) {
        if self.play.is_none() {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let viewport = self.last_viewport;
        let (mut yaw, mut pitch) = match &self.play {
            Some(p) => (p.yaw, p.pitch),
            None => return,
        };
        let mut input = PlayerInput {
            yaw,
            pitch,
            ..PlayerInput::default()
        };
        let mut correndo = false;
        if !typing {
            ctx.input(|i| {
                let up = i.key_down(egui::Key::W) || i.key_down(egui::Key::ArrowUp);
                let down = i.key_down(egui::Key::S) || i.key_down(egui::Key::ArrowDown);
                let left = i.key_down(egui::Key::A) || i.key_down(egui::Key::ArrowLeft);
                let right = i.key_down(egui::Key::D) || i.key_down(egui::Key::ArrowRight);
                input.frente = (up as i32 - down as i32) as f32;
                input.direita = (right as i32 - left as i32) as f32;
                input.pular = i.key_down(egui::Key::Space);
                correndo = i.modifiers.shift;
                if let Some(rect) = viewport {
                    if i.pointer.any_down()
                        && i.pointer.hover_pos().is_some_and(|pos| rect.contains(pos))
                    {
                        let d = i.pointer.delta();
                        if d.x != 0.0 || d.y != 0.0 {
                            yaw -= d.x * 0.005;
                            pitch = (pitch + d.y * 0.004).clamp(-1.3, 1.3);
                        }
                    }
                }
            });
            if let Ok(auto) = std::env::var("TECHNE_DEV_PLAY") {
                match auto.trim().to_lowercase().as_str() {
                    "direita" | "right" => input.direita = 1.0,
                    "esquerda" | "left" => input.direita = -1.0,
                    "frente" | "up" => input.frente = 1.0,
                    "pulo" | "jump" => input.pular = true,
                    _ => {}
                }
            }
        }
        input.yaw = yaw;
        input.pitch = pitch;
        if let Some(play) = self.play.as_mut() {
            play.yaw = yaw;
            play.pitch = pitch;
        }
        let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.05);
        self.step_play(dt, &input, correndo);
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    // ── preview em thread ─────────────────────────────────────────────────

    fn cena_for_preview(&self) -> Cena {
        let mut cena = self.cena.clone();
        let Some(play) = &self.play else {
            return cena;
        };
        for (idx, state) in play.world.nodes.iter().enumerate() {
            let is_char = play.world.character.as_ref().is_some_and(|c| c.node == idx);
            let is_rigid = play.world.rigid_bodies.iter().any(|r| r.node == idx);
            if !is_char && !is_rigid {
                continue;
            }
            let Some(pos) = play.world.node_position(&state.node.id) else {
                continue;
            };
            if let Some(node) = cena.nodes.iter_mut().find(|n| n.id == state.node.id) {
                node.parent = None;
                node.transform.translation = [pos.x, pos.y, pos.z];
                if is_char {
                    if let Some(ch) = &play.world.character {
                        let half = ch.yaw * 0.5;
                        node.transform.rotation = [0.0, half.sin(), 0.0, half.cos()];
                    }
                }
            }
        }
        cena
    }

    fn poll_preview(&mut self, ctx: &egui::Context) {
        let mut done = Vec::new();
        if let Some(worker) = &self.preview_worker {
            while let Ok(msg) = worker.rx.try_recv() {
                done.push(msg);
            }
        }
        for msg in done {
            self.preview_in_flight = false;
            if msg.generation != self.preview_generation {
                continue;
            }
            if let Some(err) = msg.error {
                self.preview_error = Some(err);
                continue;
            }
            self.preview_error = None;
            self.last_missing = msg.missing;
            let img = egui::ColorImage::from_rgba_unmultiplied([msg.width, msg.height], &msg.rgba);
            self.preview_tex =
                Some(ctx.load_texture("jogo3d-preview", img, egui::TextureOptions::LINEAR));
        }
    }

    fn request_preview(&mut self, root: &Path) {
        if !self.preview_dirty || self.preview_in_flight {
            return;
        }
        if self.preview_worker.is_none() {
            self.preview_worker = Some(PreviewWorker::spawn());
        }
        self.preview_generation += 1;
        let job = PreviewJob {
            generation: self.preview_generation,
            project: self.project.clone(),
            cena: self.cena_for_preview(),
            root: self.project_dir(root),
            w: PREVIEW_W,
            h: PREVIEW_H,
        };
        if let Some(worker) = &self.preview_worker {
            if worker.tx.send(job).is_ok() {
                self.preview_in_flight = true;
                self.preview_dirty = false;
            }
        }
    }

    // ── UI ────────────────────────────────────────────────────────────────

    /// Abas do editor 3D + botão da ferramenta de cidade. Devolve `true`
    /// quando o usuário pediu para abrir as ferramentas de construção de
    /// cidade (que vivem dentro da techne engine, não são outra área).
    fn tool_tabs_ui(&mut self, ui: &mut egui::Ui, p: Palette) -> bool {
        let mut city = false;
        let items = [
            ("", "cena 3d"),
            ("", "filme"),
            ("", "peel"),
            ("", "mapsynth"),
        ];
        if let Some(i) = kit::tabs(ui, &items, self.tab.index(), p) {
            self.tab = JogoTab::from_index(i);
        }
        ui.add_space(4.0);
        if kit::quiet(ui, Some(icons::LANDMARK), "cidade", p)
            .on_hover_text("ferramentas de construção de cidade: quarteirões, ruas, trânsito, pessoas, luz e render")
            .clicked()
        {
            city = true;
        }
        city
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let ctx = ui.ctx().clone();
        self.poll_preview(&ctx);
        self.poll_godot_bake(root, &ctx);
        if self.tab == JogoTab::Cena {
            self.advance_play(&ctx);
        }
        self.request_preview(root);

        // atalhos de desfazer/refazer da cena (quando nenhum campo tem foco)
        if self.tab == JogoTab::Cena && !ctx.egui_wants_keyboard_input() {
            let mut undo = false;
            let mut redo = false;
            ctx.input_mut(|i| {
                let cmd_shift = egui::Modifiers {
                    command: true,
                    shift: true,
                    ..Default::default()
                };
                let ctrl_shift = egui::Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                };
                redo = i.consume_key(cmd_shift, egui::Key::Z)
                    || i.consume_key(ctrl_shift, egui::Key::Z);
                undo = !redo
                    && (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)
                        || i.consume_key(egui::Modifiers::CTRL, egui::Key::Z));
            });
            if redo {
                self.redo_scene(root);
            } else if undo {
                self.undo_scene(root);
            }
        }

        // A cena 3D é um palco de tela cheia: o viewport ocupa toda a área útil
        // e as barras viram widgets flutuantes desenhados por `cena_ui`.
        if self.tab == JogoTab::Cena {
            // O inspetor agora é um widget fechável; ainda assim o material do
            // nó selecionado é sincronizado para que caminhos inseguros sejam
            // reportados na status mesmo com o widget fechado.
            if let Some(id) = self.selected_or_first() {
                let rel = self.cena.node(&id).and_then(|n| n.material.clone());
                if let Some(rel) = rel {
                    if !self.materials.contains_key(&rel) {
                        if let Err(e) = self.sync_material(root, &id) {
                            self.status = e;
                        }
                    }
                }
            }
            self.cena_ui(ui, root, p);
            self.request_preview(root);
            if self.preview_in_flight {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
            return;
        }

        let mut city = false;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            city = self.tool_tabs_ui(ui, p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.status.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&self.status).size(9.5).color(p.faint));
                }
            });
        });
        if city {
            self.open_city_tool = true;
        }
        kit::hairline(ui, p);
        ui.add_space(2.0);

        match self.tab {
            JogoTab::Filme => self.motor_ui(ui, root, p),
            JogoTab::Peel => self.peel_ui(ui, root, p),
            JogoTab::Synth => self.synth_ui(ui, root, p),
            JogoTab::Cena => {}
        }
        self.request_preview(root);
        if self.preview_in_flight {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    fn cena_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        self.scene_pushed = false;
        let ctx = ui.ctx().clone();
        let before = self.cena.clone();
        let full = fill_rect(ui);
        ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
            self.viewport_ui(ui, p)
        });

        let narrow = full.width() < 1240.0;
        let top_w = if narrow {
            (full.width() - 24.0).max(320.0)
        } else {
            840.0_f32.min(full.width() - 24.0)
        };
        let mut bake_now = false;
        let top_h = floating_area(
            &ctx,
            "jogo3d-top-widget",
            full.min + egui::vec2(12.0, 12.0),
            top_w,
            p,
            |ui| {
                self.project_bar(ui, root, p);
                ui.add_space(2.0);
                self.scene_bar(ui, root, p);
                if !self.status.is_empty() {
                    ui.add_space(3.0);
                    ui.add(
                        egui::Label::new(RichText::new(&self.status).size(9.5).color(p.faint))
                            .wrap(),
                    );
                }
                if self.pode_assar_cena_godot() {
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("cena shell Godot (mundo gerado em GDScript)")
                                .size(9.5)
                                .color(p.accent_strong),
                        );
                        if kit::quiet(ui, Some(icons::SPARKLES), "assar cena em runtime…", p)
                            .on_hover_text(
                                "executa o projeto Godot headless numa cópia temporária e abre a cena assada",
                            )
                            .clicked()
                        {
                            bake_now = true;
                        }
                    });
                }
                ui.min_rect().height()
            },
        );
        if bake_now {
            self.assar_godot_ui(root);
        }
        let top_bottom = full.top() + 12.0 + top_h + 16.0;
        let dock_w = 350.0_f32.min(full.width() - 24.0);
        let dock_pos = if narrow {
            egui::pos2(
                full.left() + 12.0,
                (top_bottom + 8.0).max(full.top() + 104.0),
            )
        } else {
            egui::pos2(full.right() - dock_w - 12.0, full.top() + 12.0)
        };
        let mut city = false;
        floating_area(&ctx, "jogo3d-tool-dock", dock_pos, dock_w, p, |ui| {
            city = self.tool_tabs_ui(ui, p);
        });
        if city {
            self.open_city_tool = true;
        }

        let top_clear = if narrow {
            (top_bottom + 10.0).max(full.top() + 164.0)
        } else {
            (top_bottom + 10.0).max(full.top() + 106.0)
        };
        let tools_pos = egui::pos2(
            full.left() + 12.0,
            (full.bottom() - 46.0).max(full.top() + 12.0),
        );
        floating_area(&ctx, "jogo3d-view-tools", tools_pos, 270.0, p, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let tree_label = format!("árvore · {}", self.cena.nodes.len());
                if kit::quiet(ui, Some(icons::LIST_TREE), &tree_label, p)
                    .on_hover_text("abrir/fechar a árvore da cena como widget flutuante")
                    .clicked()
                {
                    self.show_tree = !self.show_tree;
                }
                if kit::quiet(ui, Some(icons::TARGET), "inspetor", p)
                    .on_hover_text("abrir/fechar o inspetor como widget flutuante")
                    .clicked()
                {
                    self.show_inspector = !self.show_inspector;
                }
            });
        });

        let panel_top = top_clear.max(full.top() + 96.0);
        let panel_max_h = (full.bottom() - panel_top - 58.0).max(150.0);
        if self.show_tree {
            egui::Area::new(egui::Id::unique("jogo3d-tree-widget"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(full.left() + 12.0, panel_top))
                .show(&ctx, |ui| {
                    egui::Frame::new()
                        .fill(p.bg)
                        .stroke(Stroke::new(1.0_f32, p.border_strong))
                        .corner_radius(10.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.set_width(278.0);
                            ui.set_max_height(panel_max_h - 20.0);
                            self.tree_ui(ui, p);
                        });
                });
        }
        if self.show_inspector {
            let x = (full.right() - 12.0 - 326.0).max(full.left() + 12.0);
            egui::Area::new(egui::Id::unique("jogo3d-inspector-widget"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(x, panel_top))
                .show(&ctx, |ui| {
                    egui::Frame::new()
                        .fill(p.bg)
                        .stroke(Stroke::new(1.0_f32, p.border_strong))
                        .corner_radius(10.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.set_width(306.0);
                            ui.set_max_height(panel_max_h - 20.0);
                            self.inspector_ui(ui, root, p);
                        });
                });
        }

        self.scene_changed(&before);
    }

    fn project_bar(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut open = false;
        let mut new = false;
        let mut save = false;
        let mut save_as = false;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            ui.label(
                RichText::new("projeto")
                    .font(kit::medium(11.0))
                    .color(p.faint),
            );
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.project.name)
                    .desired_width(150.0)
                    .hint_text("nome do projeto"),
            );
            if r.changed() {
                self.dirty_project = true;
            }
            if self.dirty_project || self.dirty_scene {
                ui.label(
                    RichText::new("• não salvo")
                        .size(9.5)
                        .color(p.accent_strong),
                );
            }
            let path_label = self
                .project_path
                .as_ref()
                .map(|path| short_path(root, path))
                .unwrap_or_else(|| "novo · sem .tanima".into());
            ui.label(
                RichText::new(path_label)
                    .monospace()
                    .size(9.5)
                    .color(p.faint),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                if kit::button(ui, Some(icons::SAVE), "salvar", p).clicked() {
                    save = true;
                }
                if kit::button(ui, None, "salvar como…", p).clicked() {
                    save_as = true;
                }
                if kit::button(ui, Some(icons::PLUS), "novo", p).clicked() {
                    new = true;
                }
                if kit::button(ui, Some(icons::FOLDER_OPEN), "abrir…", p).clicked() {
                    open = true;
                }
            });
        });
        if open {
            if let Err(e) = self.save_before_switch(Some(root), "abrir outro projeto") {
                self.status = e;
                return;
            }
            self.open_dialog(root);
        }
        if new {
            if let Err(e) = self.save_before_switch(Some(root), "criar um projeto novo") {
                self.status = e;
                return;
            }
            let starter = Jogo3D::new_starter("projeto");
            self.replace_with(starter);
        }
        if save {
            self.action_save(root);
        }
        if save_as {
            self.action_save_as(root);
        }
    }

    fn open_dialog(&mut self, root: &Path) {
        let start = self
            .project_path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|d| d.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| root.to_path_buf());
        let Some(path) = rfd::FileDialog::new()
            .set_title("Abrir projeto (.tanima) ou cena nativa (.tcena)")
            .add_filter("projeto/cena 3D nativo", &["tanima", "tcena"])
            .set_directory(start)
            .pick_file()
        else {
            return;
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let result = if ext == "tcena" {
            self.open_scene_file(&path)
        } else {
            self.replace_project_file(&path)
        };
        if let Err(e) = result {
            self.status = format!("não consegui abrir {}: {e}", path.display());
        }
    }

    fn action_save(&mut self, root: &Path) {
        if self.project_path.is_some() {
            if let Err(e) = self.save(root) {
                self.status = format!("não consegui salvar: {e}");
            }
        } else {
            self.action_save_as(root);
        }
    }

    fn action_save_as(&mut self, root: &Path) {
        let default_dir = root.join("Dev").join("jogo3d");
        let start = if default_dir.is_dir() {
            default_dir
        } else {
            root.to_path_buf()
        };
        let Some(mut path) = rfd::FileDialog::new()
            .set_title("Salvar projeto 3D (.tanima)")
            .add_filter("projeto 3D", &["tanima"])
            .set_directory(start)
            .set_file_name("projeto.tanima")
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("tanima");
        }
        if let Err(e) = self.save_as(&path) {
            self.status = format!("não consegui salvar: {e}");
        }
    }

    fn scene_bar(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut pick_scene: Option<String> = None;
        let mut new_scene = false;
        let mut export = false;
        let mut import = false;
        let mut key_play = false;
        let mut key_pause = false;
        let mut key_stop = false;
        if !ui.ctx().egui_wants_keyboard_input() {
            ui.input_mut(|i| {
                key_play = i.consume_key(egui::Modifiers::NONE, egui::Key::F5);
                key_pause = i.consume_key(egui::Modifiers::NONE, egui::Key::F6);
                key_stop = i.consume_key(egui::Modifiers::NONE, egui::Key::F8);
            });
        }
        let mut click_play = false;
        let mut click_pause = false;
        let mut click_stop = false;
        let mut toggle_film = false;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            ui.label(RichText::new("cena").font(kit::medium(11.0)).color(p.faint));
            egui::ComboBox::from_id_salt("jogo3d-scene-combo")
                .width(190.0)
                .selected_text(self.active_scene.clone())
                .show_ui(ui, |ui| {
                    for rel in &self.project.scenes {
                        if ui
                            .selectable_label(rel == &self.active_scene, rel)
                            .clicked()
                        {
                            pick_scene = Some(rel.clone());
                        }
                    }
                });
            if kit::icon_button(ui, icons::PLUS, "nova cena", false, p).clicked() {
                new_scene = true;
            }
            ui.label(
                RichText::new(format!("{} nós", self.cena.nodes.len()))
                    .monospace()
                    .size(9.5)
                    .color(p.faint),
            );
            if let Some(path) = &self.last_export {
                ui.label(
                    RichText::new(format!("bundle: {}", path.display()))
                        .monospace()
                        .size(9.0)
                        .color(p.faint),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                if kit::icon_button(ui, icons::CIRCLE_STOP, "parar (f8)", false, p).clicked() {
                    click_stop = true;
                }
                let pause_icon = if self.play_paused() {
                    icons::PLAY
                } else {
                    icons::PAUSE
                };
                if kit::icon_button(
                    ui,
                    pause_icon,
                    "pausar / seguir (f6)",
                    self.play_paused(),
                    p,
                )
                .clicked()
                {
                    click_pause = true;
                }
                if kit::icon_button(ui, icons::PLAY, "jogar (f5)", self.play_running(), p).clicked()
                {
                    click_play = true;
                }
                ui.separator();
                self.godot_actions(ui, root, p);
                if kit::quiet(ui, Some(icons::DOWNLOAD), "importar bundle…", p).clicked() {
                    import = true;
                }
                if kit::quiet(ui, Some(icons::UPLOAD), "exportar bundle…", p).clicked() {
                    export = true;
                }
                ui.separator();
                if kit::quiet(ui, Some(icons::FILM), "prévia de filme", p).clicked() {
                    toggle_film = true;
                }
            });
        });
        if toggle_film {
            self.tab = JogoTab::Filme;
        }
        if let Some(rel) = pick_scene {
            if rel != self.active_scene {
                if let Err(e) = self.load_scene(&rel, root) {
                    self.status = format!("não consegui carregar {rel}: {e}");
                }
            }
        }
        if new_scene {
            if let Err(e) = self.new_scene() {
                self.status = format!("não consegui criar cena: {e}");
            }
        }
        if export {
            if self.project_path.is_none() {
                self.status = "salve o projeto antes de exportar o bundle.".into();
            } else {
                let project_root = self.project_dir(root);
                let start = project_root
                    .parent()
                    .filter(|p| p.is_dir())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| root.to_path_buf());
                if let Some(pai) = rfd::FileDialog::new()
                    .set_title(
                        "Exportar jogo (anima.game v2) — escolha a pasta onde criar o bundle",
                    )
                    .set_directory(start)
                    .pick_folder()
                {
                    let destino = bundle_dir_for(&pai, &self.project.name);
                    if let Err(e) = self.export_bundle(root, &destino) {
                        self.status = format!("não consegui exportar: {e}");
                    }
                }
            }
        }
        if import {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("Importar bundle anima.game v2")
                .set_directory(root)
                .pick_folder()
            {
                if let Err(e) = self.import_bundle_replace(&dir) {
                    self.status = format!("não consegui importar: {e}");
                }
            }
        }
        if click_play || key_play {
            if let Err(e) = self.play_start(root) {
                self.status = format!("não consegui jogar: {e}");
            }
        }
        if click_pause || key_pause {
            self.play_toggle_pause();
        }
        if click_stop || key_stop {
            self.play_stop();
        }
    }

    /// Ponte opcional `godot_ponte`: abrir `.tscn` diretamente (projeto ou
    /// cena isolada), importar projeto Godot 4 (pasta), assar em runtime a
    /// cena ativa (mundo gerado por GDScript) ou exportar o projeto Anima
    /// atual para uma pasta Godot nova (`<pai>/<slug>-godot`).
    /// Nada é sobrescrito: a ponte recusa destino existente/igual à origem e
    /// cria pasta nova.
    fn godot_actions(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut abrir_cena = false;
        let mut import = false;
        let mut assar = false;
        let mut export = false;
        let mut export_cena = false;
        glyph_menu(ui, icons::GLOBE, "ponte Godot (opcional)", p, |ui| {
            if kit::menu_item(
                ui,
                icons::FOLDER_OPEN,
                "abrir cena Godot (.tscn) via ponte…",
                p,
            ) {
                abrir_cena = true;
                ui.close();
            }
            if kit::menu_item(
                ui,
                icons::DOWNLOAD,
                "importar projeto Godot… via ponte (pasta)",
                p,
            ) {
                import = true;
                ui.close();
            }
            if kit::menu_item(
                ui,
                icons::SPARKLES,
                "assar cena em runtime… (ponte Godot)",
                p,
            ) {
                assar = true;
                ui.close();
            }
            if kit::menu_item(
                ui,
                icons::UPLOAD,
                "exportar para Godot… via ponte (projeto)",
                p,
            ) {
                export = true;
                ui.close();
            }
            if kit::menu_item(
                ui,
                icons::UPLOAD,
                "exportar cena atual (.tscn) via ponte…",
                p,
            ) {
                export_cena = true;
                ui.close();
            }
            ui.separator();
            ui.label(
                RichText::new(
                    "ponte externa opcional (godot_ponte): os formatos nativos do Jogo 3D continuam .tanima/.tcena",
                )
                .size(9.0)
                .color(p.faint),
            );
        });
        if abrir_cena {
            self.abrir_godot_tscn_ui(root);
        }
        if import {
            self.importar_godot_ui(root);
        }
        if assar {
            self.assar_godot_ui(root);
        }
        if export {
            self.exportar_godot_ui(root);
        }
        if export_cena {
            self.exportar_godot_cena_ui(root);
        }
    }

    /// Abre um `.tscn` pela ponte opcional: localiza `project.godot`
    /// ancestral (ou importa a cena isolada), reutiliza um projeto já
    /// importado no cofre quando possível e abre o `.tcena` correspondente.
    pub fn open_godot_scene(&mut self, path: &Path, root: &Path) -> Result<(), String> {
        let resolucao = resolver_tscn(path).map_err(|e| e.to_string())?;
        let raiz_godot = resolucao.raiz.clone();
        let cena_res = resolucao.cena_res.clone();
        let tem_projeto = resolucao.tem_projeto;
        self.save_before_switch(Some(root), "abrir cena Godot")?;
        let base = root.join("Dev").join("godot");
        std::fs::create_dir_all(&base)
            .map_err(|e| format!("não consegui criar {}: {e}", base.display()))?;
        let origem_can = std::fs::canonicalize(&raiz_godot).unwrap_or_else(|_| raiz_godot.clone());

        // 1) O projeto aberto já é a importação desta origem Godot?
        if let Some(proj) = self.project_path.clone() {
            if origem_do_projeto(&proj).as_deref() == Some(origem_can.as_path()) {
                if let Some(rel) =
                    encontrar_cena_por_res(&proj, &cena_res).map_err(|e| e.to_string())?
                {
                    self.load_scene(&rel, root)?;
                    let shell = cena_e_shell_godot(&self.cena);
                    self.godot_origem = if tem_projeto {
                        Some(raiz_godot.clone())
                    } else {
                        None
                    };
                    self.status = format!(
                        "cena Godot aberta pela ponte: {cena_res} → {rel} (projeto já importado){}",
                        dica_shell_godot(shell)
                    );
                    return Ok(());
                }
            }
        }

        // 2) Já existe no cofre um projeto importado desta origem com a cena?
        if let Some((proj, rel)) =
            procurar_projeto_importado_com_cena(&base, &raiz_godot, &cena_res)
        {
            let mut loaded = Jogo3D::load_project(&proj)?;
            if loaded.active_scene != rel {
                loaded.load_scene(&rel, root)?;
            }
            let shell = cena_e_shell_godot(&loaded.cena);
            let projeto_dir = project_root_of(&proj);
            self.replace_with(loaded);
            self.godot_origem = if tem_projeto {
                Some(raiz_godot.clone())
            } else {
                None
            };
            self.status = format!(
                "cena Godot aberta pela ponte: {cena_res} → {rel} (reutilizado projeto já importado em {}){}",
                short_path(root, &projeto_dir),
                dica_shell_godot(shell)
            );
            return Ok(());
        }

        // 3) Importa pela ponte para uma pasta nova no cofre.
        let (destino, relatorio) = if tem_projeto {
            importar_godot_para_cofre(&raiz_godot, root)?
        } else {
            importar_cena_isolada_para_cofre(path, root)?
        };
        let projeto_path = destino.join("projeto.tanima");
        let mut loaded = Jogo3D::load_project(&projeto_path).map_err(|e| {
            format!(
                "importei o Godot em {}, mas não consegui abrir o projeto: {e}",
                destino.display()
            )
        })?;
        let rel =
            match encontrar_cena_por_res(&projeto_path, &cena_res).map_err(|e| e.to_string())? {
                Some(rel) => rel,
                None if !tem_projeto => loaded.active_scene.clone(),
                None => {
                    return Err(format!(
                        "cena {cena_res} não foi encontrada no projeto importado em {}",
                        destino.display()
                    ));
                }
            };
        if loaded.active_scene != rel {
            loaded.load_scene(&rel, root)?;
        }
        let shell = cena_e_shell_godot(&loaded.cena);
        self.replace_with(loaded);
        self.godot_origem = if tem_projeto {
            Some(raiz_godot.clone())
        } else {
            None
        };
        let avisos = if relatorio.avisos.is_empty() {
            String::new()
        } else {
            format!(" · {} aviso(s)", relatorio.avisos.len())
        };
        let isolada = if tem_projeto {
            ""
        } else {
            " · .tscn isolado (sem project.godot)"
        };
        self.status = format!(
            "cena Godot aberta pela ponte: {cena_res} → {rel} · importado em {}{} · {}{}{}",
            short_path(root, &destino),
            isolada,
            relatorio.resumo("importação"),
            avisos,
            dica_shell_godot(shell)
        );
        Ok(())
    }

    fn abrir_godot_tscn_ui(&mut self, root: &Path) {
        let start = self
            .godot_origem
            .clone()
            .filter(|p| p.is_dir())
            .or_else(|| {
                let d = self.project_dir(root);
                d.is_dir().then_some(d)
            })
            .unwrap_or_else(|| root.to_path_buf());
        let Some(path) = rfd::FileDialog::new()
            .set_title("Abrir cena Godot 4 (.tscn) pela ponte opcional godot_ponte")
            .add_filter("cena Godot (.tscn)", &["tscn"])
            .set_directory(start)
            .pick_file()
        else {
            return;
        };
        if let Err(e) = self.open_godot_scene(&path, root) {
            self.status = format!("não consegui abrir {}: {e}", path.display());
        }
    }

    fn pode_assar_cena_godot(&self) -> bool {
        self.godot_bake_rx.is_none()
            && self.project_path.is_some()
            && cena_e_shell_godot(&self.cena)
    }

    /// Exporta o projeto atual para `<pai>/<slug>-godot` (pasta nova),
    /// salvando o `.tanima`/cena/materiais antes. Usa exatamente o `.tanima`
    /// aberto (`exportar_anima_de`).
    fn exportar_godot_para_pasta(&mut self, root: &Path, pai: &Path) -> Result<PathBuf, String> {
        let projeto_path = self
            .project_path
            .clone()
            .ok_or_else(|| "salve o projeto (.tanima) antes de exportar para Godot.".to_string())?;
        self.save(root)
            .map_err(|e| format!("não consegui salvar antes de exportar para Godot: {e}"))?;
        let origem = self.project_dir(root);
        verificar_pasta_pai_fora_do_projeto(&origem, pai)?;
        let nome = format!("{}-godot", slug_arquivo(&self.project.name));
        let destino = unique_dir(pai, &nome);
        let rel = exportar_anima_de(&origem, &projeto_path, &destino)
            .map_err(|e| format!("não consegui exportar Godot: {e}"))?;
        self.status = format!(
            "Godot exportado pela ponte em {} · {}",
            short_path(root, &destino),
            rel.resumo("exportação")
        );
        Ok(destino)
    }

    /// Exporta só a cena ativa como um projeto Godot mínimo cujo
    /// `run/main_scene` aponta para o `.tscn` dela (`<pai>/<slug>-cena-godot`).
    fn exportar_godot_cena_para_pasta(
        &mut self,
        root: &Path,
        pai: &Path,
    ) -> Result<PathBuf, String> {
        let projeto_path = self.project_path.clone().ok_or_else(|| {
            "salve o projeto (.tanima) antes de exportar a cena para Godot.".to_string()
        })?;
        self.save(root)
            .map_err(|e| format!("não consegui salvar antes de exportar a cena para Godot: {e}"))?;
        let origem = self.project_dir(root);
        verificar_pasta_pai_fora_do_projeto(&origem, pai)?;
        let cena_rel = self.active_scene_rel();
        let nome = format!("{}-cena-godot", slug_arquivo(&self.project.name));
        let destino = unique_dir(pai, &nome);
        let rel = exportar_anima_cena_de(&origem, &projeto_path, &cena_rel, &destino)
            .map_err(|e| format!("não consegui exportar a cena para Godot: {e}"))?;
        self.status = format!(
            "cena Godot exportada pela ponte em {} · {} · {}",
            short_path(root, &destino),
            cena_rel,
            rel.resumo("exportação")
        );
        Ok(destino)
    }

    /// Roda o projeto Godot original em cópia temporária e assa a cena ativa
    /// (gerada por GDScript) em `.tcena`/`.tmat`/GLB. O trabalho pesado roda
    /// numa thread; `poll_godot_bake` traz o resultado e abre a cena assada.
    fn assar_godot_ui(&mut self, root: &Path) {
        if self.godot_bake_rx.is_some() {
            self.status = "já há um bake Godot em andamento…".into();
            return;
        }
        let Some(_projeto) = self.project_path.clone() else {
            self.status = "salve o projeto (.tanima) antes de assar uma cena Godot.".into();
            return;
        };
        let cena_res = self
            .cena
            .meta
            .get("godot_assado")
            .and_then(|v| v.get("origem"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| {
                self.cena
                    .meta
                    .get("godot")
                    .and_then(|v| v.get("path"))
                    .and_then(|v| v.as_str())
                    .filter(|p| p.ends_with(".tscn"))
                    .map(str::to_string)
            });
        let Some(cena_res) = cena_res else {
            self.status =
                "abra uma cena importada do Godot (shell .tcena) antes de assar em runtime.".into();
            return;
        };
        let origem = match self
            .godot_origem
            .clone()
            .filter(|p| p.join("project.godot").is_file())
        {
            Some(p) => p,
            None => {
                let candidato = root.join("godot");
                let start = if candidato.join("project.godot").is_file() {
                    candidato
                } else {
                    root.to_path_buf()
                };
                let Some(p) = rfd::FileDialog::new()
                    .set_title("Pasta do projeto Godot original (com project.godot)")
                    .set_directory(start)
                    .pick_folder()
                else {
                    return;
                };
                if !p.join("project.godot").is_file() {
                    self.status = format!("não há project.godot em {}", p.display());
                    return;
                }
                self.godot_origem = Some(p.clone());
                p
            }
        };
        if self.has_unsaved() {
            if let Err(e) = self.save(root) {
                self.status = format!("não consegui salvar antes de assar: {e}");
                return;
            }
        }
        let destino = self.project_dir(root);
        let (tx, rx) = mpsc::channel();
        self.godot_bake_rx = Some(rx);
        self.status =
            format!("assando {cena_res} no Godot (cópia temporária)… a interface continua livre.");
        std::thread::spawn(move || {
            let r = assar_cena_godot(&origem, &destino, &cena_res).map_err(|e| e.to_string());
            let _ = tx.send(r);
        });
    }

    fn poll_godot_bake(&mut self, root: &Path, ctx: &egui::Context) {
        let Some(rx) = &self.godot_bake_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(rel)) => {
                self.godot_bake_rx = None;
                if !self.project.scenes.contains(&rel.cena) {
                    self.project.scenes.push(rel.cena.clone());
                    self.project.scenes.sort();
                }
                self.dirty_project = false;
                let avisos = if rel.avisos.is_empty() {
                    String::new()
                } else {
                    format!(" · {} aviso(s): {}", rel.avisos.len(), rel.avisos[0])
                };
                match self.load_scene(&rel.cena, root) {
                    Ok(()) => {
                        self.status = format!("{} · cena aberta{avisos}", rel.resumo());
                    }
                    Err(e) => {
                        self.status =
                            format!("cena assada em {}, mas não consegui abrir: {e}", rel.cena);
                    }
                }
                self.preview_dirty = true;
            }
            Ok(Err(e)) => {
                self.godot_bake_rx = None;
                self.status = format!("bake Godot falhou: {e}");
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.godot_bake_rx = None;
                self.status = "o bake Godot terminou sem resposta.".into();
            }
        }
    }

    fn importar_godot_ui(&mut self, root: &Path) {
        let start = {
            let d = root.join("Dev");
            if d.is_dir() {
                d
            } else {
                root.to_path_buf()
            }
        };
        let Some(escolhida) = rfd::FileDialog::new()
            .set_title("Importar projeto Godot 4 pela ponte opcional (pasta com project.godot)")
            .set_directory(start)
            .pick_folder()
        else {
            return;
        };
        let src = if escolhida.join("project.godot").is_file() {
            escolhida
        } else if let Some(raiz) = localizar_raiz_godot(&escolhida) {
            raiz
        } else {
            self.status = format!(
                "não há project.godot em {} (nem nas pastas acima); escolha a pasta do projeto ou use «abrir cena Godot (.tscn) via ponte…»",
                escolhida.display()
            );
            return;
        };
        if let Err(e) = self.save_before_switch(Some(root), "importar o projeto Godot") {
            self.status = e;
            return;
        }
        match importar_godot_para_cofre(&src, root) {
            Ok((destino, rel)) => {
                let projeto = destino.join("projeto.tanima");
                match Jogo3D::load_project(&projeto) {
                    Ok(loaded) => {
                        let shell = cena_e_shell_godot(&loaded.cena);
                        self.replace_with(loaded);
                        self.godot_origem =
                            Some(std::fs::canonicalize(&src).unwrap_or_else(|_| src.clone()));
                        let avisos = if rel.avisos.is_empty() {
                            String::new()
                        } else {
                            format!(" · {} aviso(s)", rel.avisos.len())
                        };
                        let dica = if shell {
                            " · cena shell gerada por GDScript: use «assar cena em runtime… (ponte Godot)»"
                        } else {
                            ""
                        };
                        self.status = format!(
                            "Godot importado pela ponte em {}{} · {}{}",
                            short_path(root, &destino),
                            avisos,
                            rel.resumo("importação"),
                            dica
                        );
                    }
                    Err(e) => {
                        self.status = format!(
                            "importei o Godot em {}, mas não consegui abrir o projeto: {e}",
                            destino.display()
                        );
                    }
                }
            }
            Err(e) => self.status = e,
        }
    }

    fn exportar_godot_ui(&mut self, root: &Path) {
        if self.project_path.is_none() {
            self.status = "salve o projeto (.tanima) antes de exportar para Godot.".into();
            return;
        }
        let origem = self.project_dir(root);
        let start = origem
            .parent()
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| root.to_path_buf());
        let Some(pai) = rfd::FileDialog::new()
            .set_title(
                "Exportar para Godot 4 pela ponte opcional — escolha a pasta PAI (fora do projeto; será criada <pasta>/<slug>-godot)",
            )
            .set_directory(start)
            .pick_folder()
        else {
            return;
        };
        if let Err(e) = self.exportar_godot_para_pasta(root, &pai) {
            self.status = e;
        }
    }

    fn exportar_godot_cena_ui(&mut self, root: &Path) {
        if self.project_path.is_none() {
            self.status = "salve o projeto (.tanima) antes de exportar a cena para Godot.".into();
            return;
        }
        let origem = self.project_dir(root);
        let start = origem
            .parent()
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| root.to_path_buf());
        let Some(pai) = rfd::FileDialog::new()
            .set_title(
                "Exportar cena atual (.tscn) pela ponte opcional — escolha a pasta PAI (fora do projeto; será criada <pasta>/<slug>-cena-godot)",
            )
            .set_directory(start)
            .pick_folder()
        else {
            return;
        };
        if let Err(e) = self.exportar_godot_cena_para_pasta(root, &pai) {
            self.status = e;
        }
    }

    fn tree_ui(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut add_kind: Option<NodeKind> = None;
        let mut close = false;
        ui.horizontal(|ui| {
            chrome::panel_head(ui, Some(icons::LIST_TREE), "árvore da cena", p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button_sized(ui, icons::X, "fechar árvore", false, p, 28.0, 14.0)
                    .clicked()
                {
                    close = true;
                }
                glyph_menu(ui, icons::PLUS, "adicionar nó", p, |ui| {
                    for kind in NodeKind::ALL {
                        if kit::menu_item(ui, kind_icon(kind), kind_label(kind), p) {
                            add_kind = Some(kind);
                            ui.close();
                        }
                    }
                });
            });
        });
        if close {
            self.show_tree = false;
        }
        ui.label(
            RichText::new(format!(
                "{} nós · {} cenas no projeto",
                self.cena.nodes.len(),
                self.project.scenes.len()
            ))
            .monospace()
            .size(9.5)
            .color(p.faint),
        );
        ui.add_space(3.0);
        let rows: Vec<(String, usize, String, NodeKind, bool, bool)> = self
            .ordered()
            .into_iter()
            .filter_map(|(id, depth)| {
                self.cena.node(&id).map(|n| {
                    (
                        id,
                        depth,
                        n.name.clone(),
                        n.kind,
                        n.visible,
                        n.script.is_some() || n.material.is_some(),
                    )
                })
            })
            .collect();
        let mut select: Option<String> = None;
        egui::ScrollArea::vertical()
            .id_salt("jogo3d-tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (id, depth, name, kind, visible, has_asset) in rows {
                    let selected = self.selected.as_deref() == Some(id.as_str());
                    let mut row = kit::Row::new(&name)
                        .icon(kind_icon(kind))
                        .depth(depth)
                        .selected(selected)
                        .dim(!visible);
                    if has_asset {
                        row = row.trailing(kind_trailing(kind));
                    }
                    let r = row.show(ui, p);
                    if r.clicked() {
                        select = Some(id);
                    }
                }
                if self.cena.nodes.is_empty() {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("crie o primeiro nó no +")
                            .size(11.0)
                            .color(p.faint),
                    );
                }
            });
        if let Some(id) = select {
            self.selected = Some(id);
        }
        if let Some(kind) = add_kind {
            let parent = self
                .selected
                .clone()
                .filter(|id| self.cena.node(id).is_some());
            self.add_node(kind, parent);
        }
    }

    fn viewport_ui(&mut self, ui: &mut egui::Ui, p: Palette) {
        let rect = ui.available_rect_before_wrap();
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_rgb(0x10, 0x11, 0x14));
        let resp = ui.interact(
            rect,
            egui::Id::unique("jogo3d-viewport"),
            Sense::click_and_drag(),
        );
        self.last_viewport = Some(rect);
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }

        if let Some(tex) = &self.preview_tex {
            let size = tex.resolution_vec2();
            if size.x > 0.0 && size.y > 0.0 {
                let scale = (rect.width() / size.x).min(rect.height() / size.y);
                let dst = egui::Rect::from_center_size(rect.center(), size * scale);
                ui.painter().image(
                    tex.id(),
                    dst,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                ui.painter().rect_stroke(
                    dst,
                    0.0,
                    egui::Stroke::new(1.0_f32, p.border),
                    egui::StrokeKind::Outside,
                );
            }
        } else if let Some(err) = &self.preview_error {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("sem prévia: {err}"),
                egui::FontId::proportional(12.0),
                p.error,
            );
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "prévia 3D em renderização…",
                egui::FontId::proportional(12.0),
                p.faint,
            );
        }

        if let Some(err) = &self.preview_error {
            let lines = vec![format!("prévia: {err}")];
            overlay_box(
                ui,
                rect.left_top() + egui::vec2(10.0, 10.0),
                &lines,
                p.error,
                p,
            );
        }
        if let Some(play) = &self.play {
            let state = format!(
                "play · t {:.2}s · {} · personagem {}",
                play.time,
                if play.paused { "pausado" } else { "rodando" },
                match play.world.character_pos() {
                    Some(pos) => format!("({:.1}, {:.1}, {:.1})", pos.x, pos.y, pos.z),
                    None => "—".into(),
                }
            );
            let hint = if play.paused {
                "f6 segue · f8 para · arraste o mouse: câmera de acompanhamento (câmera ativa de nó tem prioridade)"
            } else {
                "WASD/setas move · espaço pula · shift corre · arraste o mouse: câmera de acompanhamento (câmera ativa de nó tem prioridade) · f6 pausa · f8 para"
            };
            let mut lines = vec![state, hint.into()];
            for line in self.play_log.iter().rev().take(5).rev() {
                lines.push(line.clone());
            }
            overlay_box(
                ui,
                rect.left_top() + egui::vec2(10.0, 10.0),
                &lines,
                p.text,
                p,
            );
        }
        let mut warnings = Vec::new();
        for m in &self.last_missing {
            warnings.push(format!("asset ausente: {m}"));
        }
        if !warnings.is_empty() {
            let h = warnings.len() as f32 * 15.0 + 12.0;
            let pos = egui::pos2(
                rect.left() + 10.0,
                (rect.bottom() - h - 10.0).max(rect.top() + 10.0),
            );
            overlay_box(ui, pos, &warnings, p.accent_strong, p);
        }
        if let Some(node) = self.selected.as_deref().and_then(|id| self.cena.node(id)) {
            let label = format!("selecionado · {} ({})", node.name, kind_label(node.kind));
            ui.painter().text(
                rect.right_bottom() - egui::vec2(10.0, 10.0),
                egui::Align2::RIGHT_BOTTOM,
                label,
                egui::FontId::monospace(9.5),
                p.faint,
            );
        }
        if self.cena.nodes.is_empty() {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "cena vazia · crie um nó no + da árvore",
                egui::FontId::proportional(12.0),
                p.faint,
            );
        }
    }

    fn inspector_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut close = false;
        ui.horizontal(|ui| {
            chrome::panel_head(ui, Some(icons::TARGET), "inspetor", p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button_sized(ui, icons::X, "fechar inspetor", false, p, 28.0, 14.0)
                    .clicked()
                {
                    close = true;
                }
            });
        });
        if close {
            self.show_inspector = false;
        }
        egui::ScrollArea::vertical()
            .id_salt("jogo3d-inspector")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let Some(id) = self.selected_or_first() else {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("selecione um nó na árvore")
                            .size(11.0)
                            .color(p.faint),
                    );
                    self.project_settings_ui(ui, p);
                    return;
                };
                self.selected = Some(id.clone());
                let project_gravity = self.project.physics.gravity;
                let root_dir = self.project_dir(root);
                let mut scene_edited = false;
                let mut rename_to: Option<String> = None;
                let mut delete_now = false;
                let mut confirm_delete = false;
                let armed = self.confirm_delete.as_deref() == Some(id.as_str());
                if let Some(node) = self.cena.nodes.iter_mut().find(|n| n.id == id) {
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.label(kit::icon(kind_icon(node.kind), 13.0).color(p.muted));
                        ui.label(
                            RichText::new(kind_label(node.kind))
                                .size(11.0)
                                .color(p.faint),
                        );
                        if let Some(parent) = &node.parent {
                            ui.label(
                                RichText::new(format!("· pai {parent}"))
                                    .size(9.5)
                                    .color(p.faint),
                            );
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("nome").size(10.0).color(p.faint));
                        let mut name = node.name.clone();
                        if ui
                            .add(egui::TextEdit::singleline(&mut name).desired_width(170.0))
                            .changed()
                            && !name.trim().is_empty()
                        {
                            rename_to = Some(name);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("id").size(10.0).color(p.faint));
                        ui.label(RichText::new(&node.id).monospace().size(9.5).color(p.muted));
                    });

                    kit::section(ui, "transform", p);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("pos").size(10.0).color(p.faint));
                        for (i, label) in ["x", "y", "z"].iter().enumerate() {
                            ui.label(RichText::new(*label).size(9.0).color(p.faint));
                            if drag_f32(
                                ui,
                                &mut node.transform.translation[i],
                                0.1,
                                -10_000.0..=10_000.0,
                            ) {
                                scene_edited = true;
                            }
                        }
                    });
                    let mut euler = quat_to_euler_deg(node.transform.rotation);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("rot").size(10.0).color(p.faint));
                        let mut changed = false;
                        for (i, label) in ["x", "y", "z"].iter().enumerate() {
                            ui.label(RichText::new(*label).size(9.0).color(p.faint));
                            if drag_f32(ui, &mut euler[i], 0.5, -360.0..=360.0) {
                                changed = true;
                            }
                        }
                        if changed {
                            node.transform.rotation = euler_deg_to_quat(euler);
                            scene_edited = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("esc").size(10.0).color(p.faint));
                        for (i, label) in ["x", "y", "z"].iter().enumerate() {
                            ui.label(RichText::new(*label).size(9.0).color(p.faint));
                            if drag_f32(ui, &mut node.transform.scale[i], 0.05, 0.01..=1_000.0) {
                                scene_edited = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("visível").size(10.0).color(p.faint));
                        if kit::toggle(ui, &mut node.visible, p).changed() {
                            scene_edited = true;
                        }
                    });

                    kit::section(ui, "primitiva", p);
                    if primitive_editor(ui, &id, &mut node.primitive, p) {
                        scene_edited = true;
                    }

                    match node.kind {
                        NodeKind::Camera => {
                            kit::section(ui, "câmera", p);
                            if node.camera.is_none()
                                && kit::quiet(ui, Some(icons::PLUS), "adicionar câmera", p)
                                    .clicked()
                            {
                                node.camera = Some(CameraDef::default());
                                scene_edited = true;
                            }
                            if let Some(cam) = node.camera.as_mut() {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("fov").size(10.0).color(p.faint));
                                    if drag_f32(ui, &mut cam.fov, 0.5, 1.0..=179.0) {
                                        scene_edited = true;
                                    }
                                    ui.label(RichText::new("perto").size(10.0).color(p.faint));
                                    if drag_f32(ui, &mut cam.near, 0.01, 0.001..=100.0) {
                                        scene_edited = true;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("longe").size(10.0).color(p.faint));
                                    if drag_f32(ui, &mut cam.far, 1.0, 0.1..=100_000.0) {
                                        scene_edited = true;
                                    }
                                    if cam.far <= cam.near {
                                        cam.far = cam.near + 0.01;
                                        scene_edited = true;
                                    }
                                    ui.label(RichText::new("ativa").size(10.0).color(p.faint));
                                    if kit::toggle(ui, &mut cam.active, p).changed() {
                                        scene_edited = true;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("projeção").size(10.0).color(p.faint));
                                    egui::ComboBox::from_id_salt(("jogo3d-camera-projection", &id))
                                        .width(100.0)
                                        .selected_text(camera_projection_label(&cam.projection))
                                        .show_ui(ui, |ui| {
                                            for (value, label) in [
                                                ("perspective", "perspectiva"),
                                                ("orthogonal", "ortográfica"),
                                                ("frustum", "frustum"),
                                            ] {
                                                if ui
                                                    .selectable_label(
                                                        cam.projection == value,
                                                        label,
                                                    )
                                                    .clicked()
                                                    && cam.projection != value
                                                {
                                                    cam.projection = value.to_string();
                                                    scene_edited = true;
                                                }
                                            }
                                        });
                                    ui.label(RichText::new("tam").size(10.0).color(p.faint));
                                    if drag_f32(ui, &mut cam.size, 0.05, 0.01..=10_000.0) {
                                        scene_edited = true;
                                    }
                                });
                            }
                        }
                        NodeKind::DirectionalLight | NodeKind::OmniLight | NodeKind::SpotLight => {
                            kit::section(ui, "luz", p);
                            if node.light.is_none()
                                && kit::quiet(ui, Some(icons::PLUS), "adicionar luz", p).clicked()
                            {
                                node.light = Some(LightDef::default());
                                scene_edited = true;
                            }
                            if let Some(light) = node.light.as_mut() {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("cor").size(10.0).color(p.faint));
                                    for (i, label) in ["r", "g", "b"].iter().enumerate() {
                                        ui.label(RichText::new(*label).size(9.0).color(p.faint));
                                        if drag_f32(ui, &mut light.color[i], 0.02, 0.0..=8.0) {
                                            scene_edited = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("energia").size(10.0).color(p.faint));
                                    if drag_f32(ui, &mut light.energy, 0.05, 0.0..=100.0) {
                                        scene_edited = true;
                                    }
                                    ui.label(RichText::new("alcance").size(10.0).color(p.faint));
                                    if drag_f32(ui, &mut light.range, 0.5, 0.01..=10_000.0) {
                                        scene_edited = true;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("ângulo").size(10.0).color(p.faint));
                                    if drag_f32(ui, &mut light.angle, 0.5, 0.0..=180.0) {
                                        scene_edited = true;
                                    }
                                    ui.label(RichText::new("sombra").size(10.0).color(p.faint));
                                    if kit::toggle(ui, &mut light.shadow_enabled, p).changed() {
                                        scene_edited = true;
                                    }
                                });
                            }
                        }
                        _ => {}
                    }

                    let has_collision = matches!(
                        node.kind,
                        NodeKind::StaticBody
                            | NodeKind::CharacterBody
                            | NodeKind::RigidBody
                            | NodeKind::Area
                            | NodeKind::CollisionShape
                    ) || node.collision.is_some();
                    if has_collision {
                        kit::section(ui, "colisão", p);
                        if node.collision.is_none()
                            && kit::quiet(ui, Some(icons::PLUS), "adicionar colisão", p).clicked()
                        {
                            node.collision = Some(CollisionDef::default());
                            scene_edited = true;
                        }
                        let node_kind = node.kind;
                        if let Some(col) = node.collision.as_mut() {
                            if collision_editor(ui, &id, col, node_kind, p) {
                                scene_edited = true;
                            }
                        }
                    }

                    if matches!(
                        node.kind,
                        NodeKind::CharacterBody | NodeKind::RigidBody | NodeKind::StaticBody
                    ) || node.body.is_some()
                    {
                        kit::section(ui, "corpo", p);
                        if node.body.is_none()
                            && kit::quiet(ui, Some(icons::PLUS), "adicionar corpo", p).clicked()
                        {
                            node.body = Some(BodyDef::default());
                            scene_edited = true;
                        }
                        if let Some(body) = node.body.as_mut() {
                            if body_editor(ui, body, project_gravity, p) {
                                scene_edited = true;
                            }
                        }
                    }

                    kit::section(ui, "arquivos", p);
                    if asset_field(
                        ui,
                        "malha",
                        &mut node.mesh,
                        "malha (.glb/.tmodel)",
                        &["glb", "tmodel"],
                        &root_dir,
                        p,
                    ) {
                        scene_edited = true;
                    }
                    if asset_field(
                        ui,
                        "material",
                        &mut node.material,
                        "recurso Material (.trec/.tmat)",
                        &["trec", "tmat"],
                        &root_dir,
                        p,
                    ) {
                        scene_edited = true;
                    }
                    if asset_field(
                        ui,
                        "script",
                        &mut node.script,
                        "script (.tscript/.gd)",
                        &["tscript", "gd"],
                        &root_dir,
                        p,
                    ) {
                        scene_edited = true;
                    }

                    ui.add_space(8.0);
                    kit::section(ui, "nó", p);
                    let label = if armed {
                        "confirmar apagar (com filhos)"
                    } else {
                        "apagar nó e filhos"
                    };
                    if kit::quiet(ui, Some(icons::TRASH_2), label, p).clicked() {
                        if armed {
                            delete_now = true;
                        } else {
                            confirm_delete = true;
                        }
                    }
                }
                if confirm_delete {
                    self.confirm_delete = Some(id.clone());
                    self.status = "clique de novo para apagar o nó e os filhos.".into();
                }
                if let Some(name) = rename_to {
                    self.rename_node(&id, &name);
                }
                if scene_edited {
                    self.dirty_scene = true;
                    self.preview_dirty = true;
                }
                if delete_now {
                    self.remove_node(&id);
                } else {
                    let material_rel = self.cena.node(&id).and_then(|n| n.material.clone());
                    if let Some(rel) = material_rel {
                        match self.sync_material(root, &id) {
                            Ok(()) => self.material_ui(ui, root, &rel, p),
                            Err(e) => self.status = e,
                        }
                    }
                    self.project_settings_ui(ui, p);
                }
            });
    }

    fn material_ui(&mut self, ui: &mut egui::Ui, root: &Path, rel: &str, p: Palette) {
        let (changed, save) = {
            let root_dir = self.project_dir(root);
            let Some(edit) = self.materials.get_mut(rel) else {
                return;
            };
            let mut changed = false;
            let mut save = false;
            kit::section(ui, "material (recurso)", p);
            ui.label(RichText::new(rel).monospace().size(9.5).color(p.muted));
            if edit.missing {
                ui.label(
                    RichText::new(
                        "arquivo ainda não existe · salvar cria o recurso Material (.tmat/.trec)",
                    )
                    .size(9.5)
                    .color(p.accent_strong),
                );
            }
            let m = &mut edit.material;
            ui.horizontal(|ui| {
                ui.label(RichText::new("nome").size(10.0).color(p.faint));
                if ui
                    .add(egui::TextEdit::singleline(&mut m.name).desired_width(150.0))
                    .changed()
                {
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("albedo").size(10.0).color(p.faint));
                for (i, label) in ["r", "g", "b", "a"].iter().enumerate() {
                    ui.label(RichText::new(*label).size(9.0).color(p.faint));
                    if drag_f32(ui, &mut m.albedo[i], 0.01, 0.0..=1.0) {
                        changed = true;
                    }
                }
            });
            if asset_field(
                ui,
                "textura",
                &mut m.albedo_texture,
                "textura",
                &["png", "jpg", "jpeg", "webp"],
                &root_dir,
                p,
            ) {
                changed = true;
            }
            for (label, field) in [
                ("normal", &mut m.normal_texture),
                ("rugos.", &mut m.roughness_texture),
                ("oclusão", &mut m.ao_texture),
                ("altura", &mut m.height_texture),
            ] {
                if asset_field(
                    ui,
                    label,
                    field,
                    "mapa",
                    &["png", "jpg", "jpeg", "webp"],
                    &root_dir,
                    p,
                ) {
                    changed = true;
                }
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("metal").size(10.0).color(p.faint));
                if drag_f32(ui, &mut m.metallic, 0.01, 0.0..=1.0) {
                    changed = true;
                }
                ui.label(RichText::new("rugos").size(10.0).color(p.faint));
                if drag_f32(ui, &mut m.roughness, 0.01, 0.0..=1.0) {
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("emissão").size(10.0).color(p.faint));
                for (i, label) in ["r", "g", "b"].iter().enumerate() {
                    ui.label(RichText::new(*label).size(9.0).color(p.faint));
                    if drag_f32(ui, &mut m.emission[i], 0.02, 0.0..=8.0) {
                        changed = true;
                    }
                }
            });
            if edit.dirty || edit.missing {
                ui.label(
                    RichText::new(if edit.missing {
                        "material a criar"
                    } else {
                        "• material não salvo"
                    })
                    .size(9.5)
                    .color(p.accent_strong),
                );
            }
            ui.horizontal(|ui| {
                if kit::button(ui, Some(icons::SAVE), "salvar material", p).clicked() {
                    save = true;
                }
            });
            if changed {
                edit.dirty = true;
            }
            (changed, save)
        };
        if changed {
            self.preview_dirty = true;
            self.status = format!("material editado: {rel} · salve para gravar");
        }
        if save {
            if let Err(e) = self.save_material(root, rel) {
                self.status = format!("não consegui salvar o material: {e}");
            }
        }
    }

    fn project_settings_ui(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut changed = false;
        ui.add_space(8.0);
        kit::section(ui, "projeto .tanima", p);
        ui.horizontal(|ui| {
            ui.label(RichText::new("uid").size(10.0).color(p.faint));
            ui.label(
                RichText::new(self.project.uid.to_string())
                    .monospace()
                    .size(9.0)
                    .color(p.faint),
            )
            .on_hover_text("UID estável do projeto (preservado ao renomear/mover no cofre)");
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} autoload(s) · {} ação(ões) de input · {} camada(s) nomeada(s) · {} render",
                    self.project.autoloads.len(),
                    self.project.input_map.len(),
                    self.project.layer_names.len(),
                    self.project.rendering.len()
                ))
                .size(9.5)
                .color(p.faint),
            );
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("gravidade").size(10.0).color(p.faint));
            if drag_f32(ui, &mut self.project.physics.gravity, 0.1, 0.0..=100.0) {
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("assets").size(10.0).color(p.faint));
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.project.assets_dir)
                        .desired_width(150.0)
                        .hint_text("pasta de assets"),
                )
                .changed()
            {
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("principal").size(10.0).color(p.faint));
            ui.label(
                RichText::new(self.project.main_scene.clone())
                    .monospace()
                    .size(9.5)
                    .color(p.muted),
            );
        });
        if self.active_scene != self.project.main_scene
            && kit::quiet(
                ui,
                Some(icons::STAR),
                "definir cena ativa como principal",
                p,
            )
            .clicked()
        {
            self.project.main_scene = self.active_scene.clone();
            changed = true;
        }
        if changed {
            self.dirty_project = true;
            self.preview_dirty = true;
        }
    }

    // ── prévia de filme (motor_ui movido do modo motor antigo) ───────────

    pub fn motor_scene_names(&self) -> Vec<String> {
        techne_core::engine::default_scenes()
            .iter()
            .map(|s| s.look.label.clone())
            .collect()
    }

    fn motor_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        if self.motor.tx.is_none() {
            let found = self.motor.model.clone().or_else(|| find_model(root));
            if let Some(m) = found {
                start_motor(&mut self.motor, m);
            }
        }
        let mut frame = None;
        if let Some(rx) = &self.motor.rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    MotorMsg::Frame(w, h, px) => frame = Some((w, h, px)),
                    MotorMsg::Status(s) => self.motor.status = s,
                }
            }
        }
        if let Some((w, h, px)) = frame {
            let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &px);
            self.motor.tex = Some(ui.ctx().load_texture(
                "motor-preview",
                img,
                egui::TextureOptions::LINEAR,
            ));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("prévia de filme · motor 3d")
                    .font(kit::medium(12.0))
                    .color(p.text),
            );
            ui.label(
                RichText::new("fluidos estáveis, volume e rasterizador em cpu (personagem .glb)")
                    .size(10.0)
                    .color(p.faint),
            );
        });
        let mut cmd: Option<MotorCmd> = None;
        let mut open_model = false;
        let names: Vec<String> = self.motor_scene_names();
        ui.horizontal(|ui| {
            if kit::button(ui, Some(icons::FOLDER_OPEN), "abrir .glb", p).clicked() {
                open_model = true;
            }
            egui::ComboBox::from_id_salt("motor-scene")
                .width(150.0)
                .selected_text(names.get(self.motor.scene).cloned().unwrap_or_default())
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        if ui.selectable_label(self.motor.scene == i, n).clicked() {
                            self.motor.scene = i;
                            cmd = Some(MotorCmd::Scene(i));
                        }
                    }
                });
            let label = if self.motor.playing {
                "pausar"
            } else {
                "tocar"
            };
            if kit::button(ui, Some(icons::PLAY), label, p).clicked() {
                self.motor.playing = !self.motor.playing;
                cmd = Some(MotorCmd::Play(self.motor.playing));
            }
            if kit::primary(ui, "exportar filme", p).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("andromeda-motor.mp4")
                    .add_filter("mp4", &["mp4"])
                    .save_file()
                {
                    cmd = Some(MotorCmd::Export(path));
                }
            }
        });
        if open_model {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("glTF", &["glb"])
                .pick_file()
            {
                self.motor.model = Some(path.clone());
                start_motor(&mut self.motor, path);
            }
        }
        if let Some(c) = cmd {
            if let Some(tx) = &self.motor.tx {
                let _ = tx.send(c);
            }
        }
        if !self.motor.status.is_empty() {
            ui.label(RichText::new(&self.motor.status).size(10.5).color(p.faint));
        }
        ui.add_space(2.0);
        let avail = ui.available_size();
        let (rect, _) = ui.allocate_exact_size(avail, Sense::hover());
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_rgb(0x10, 0x11, 0x14));
        if let Some(tex) = &self.motor.tex {
            let s = tex.resolution_vec2();
            let scale = (rect.width() / s.x).min(rect.height() / s.y);
            let size = egui::vec2(s.x * scale, s.y * scale);
            let dst = egui::Rect::from_center_size(rect.center(), size);
            ui.painter().image(
                tex.id(),
                dst,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            ui.painter().rect_stroke(
                dst,
                0.0,
                egui::Stroke::new(1.0_f32, p.border),
                egui::StrokeKind::Outside,
            );
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "abra um .glb para a simulação de filme",
                egui::FontId::proportional(12.0),
                p.faint,
            );
        }
    }

    // ── aba peel: texturas de fotos ───────────────────────────────────────

    fn peel_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let project_dir = self.project_dir(root);
        let assets_dir = self.project.assets_dir.clone();
        let targets: Vec<(String, String, Option<String>)> = self
            .cena
            .nodes
            .iter()
            .filter(|n| {
                n.primitive.is_some() || n.mesh.is_some() || n.kind == NodeKind::MeshInstance
            })
            .map(|n| (n.id.clone(), n.name.clone(), n.material.clone()))
            .collect();
        let selected = self.selected.clone();
        let ctx = peel::PeelCtx {
            project_dir: &project_dir,
            assets_dir: &assets_dir,
            targets: &targets,
            selected: selected.as_deref(),
        };
        let action = self.peel.ui(ui, &ctx, p);
        if let Some(peel::PeelAction::Apply {
            target,
            material_rel,
            textures,
            name,
        }) = action
        {
            match self.apply_peel(root, target.as_deref(), &material_rel, &textures, &name) {
                Ok(msg) => {
                    self.status = msg.clone();
                    self.peel.set_status(msg);
                }
                Err(e) => {
                    let msg = format!("não consegui aplicar a textura: {e}");
                    self.status = msg.clone();
                    self.peel.set_status(msg);
                }
            }
        }
    }

    // ── aba mapsynth: materiais procedurais ───────────────────────────────

    fn synth_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let project_dir = self.project_dir(root);
        let assets_dir = self.project.assets_dir.clone();
        let targets: Vec<(String, String, Option<String>)> = self
            .cena
            .nodes
            .iter()
            .filter(|n| {
                n.primitive.is_some() || n.mesh.is_some() || n.kind == NodeKind::MeshInstance
            })
            .map(|n| (n.id.clone(), n.name.clone(), n.material.clone()))
            .collect();
        let selected = self.selected.clone();
        let ctx = synth::SynthCtx {
            project_dir: &project_dir,
            assets_dir: &assets_dir,
            targets: &targets,
            selected: selected.as_deref(),
        };
        let action = self.synth.ui(ui, &ctx, p);
        if let Some(synth::SynthAction::Apply {
            target,
            material_rel,
            textures,
            name,
        }) = action
        {
            match self.apply_texture_set(root, target.as_deref(), &material_rel, &textures, &name) {
                Ok(msg) => {
                    self.status = msg.clone();
                    self.synth.set_status(msg);
                }
                Err(e) => {
                    let msg = format!("não consegui aplicar a textura: {e}");
                    self.status = msg.clone();
                    self.synth.set_status(msg);
                }
            }
        }
    }

    /// Liga as texturas gravadas ao `.tmat` (cria se não existir), grava o
    /// material e aponta o nó alvo para ele. A prévia 3D recarrega em seguida.
    fn apply_peel(
        &mut self,
        root: &Path,
        target: Option<&str>,
        material_rel: &str,
        textures: &peel::TextureSet,
        name: &str,
    ) -> Result<String, String> {
        self.apply_texture_set(root, target, material_rel, textures, name)
    }

    /// Generalização de `apply_peel`: assenta um `TextureSet` (do peel ou do
    /// mapsynth) no `.tmat` e no nó alvo, marcando a cena e a prévia como sujas.
    fn apply_texture_set(
        &mut self,
        root: &Path,
        target: Option<&str>,
        material_rel: &str,
        textures: &peel::TextureSet,
        name: &str,
    ) -> Result<String, String> {
        let rel = material_rel.trim();
        let _ = safe_relative_path(rel, "material")?;
        if let Some(id) = target {
            if self.cena.node(id).is_none() {
                return Err(format!("nó alvo não encontrado na cena: {id}"));
            }
        }
        let root_dir = self.project_dir(root);
        if !self.materials.contains_key(rel) {
            let (material, missing) =
                match resolve_existing(&root_dir, &self.project.assets_dir, rel) {
                    Some(path) => match Material::load(&path) {
                        Ok(m) => (m, false),
                        Err(e) => return Err(format!("material existente inválido ({rel}): {e}")),
                    },
                    None => (Material::new(name, [1.0, 1.0, 1.0, 1.0]), true),
                };
            self.materials.insert(
                rel.to_string(),
                MaterialEdit {
                    material,
                    dirty: false,
                    missing,
                },
            );
        }
        {
            let edit = self
                .materials
                .get_mut(rel)
                .ok_or_else(|| format!("material não carregado: {rel}"))?;
            let m = &mut edit.material;
            if edit.missing || m.name.trim().is_empty() {
                m.name = name.to_string();
            }
            m.albedo = [1.0, 1.0, 1.0, 1.0];
            m.albedo_texture = Some(textures.albedo.clone());
            m.normal_texture = textures.normal.clone();
            m.roughness_texture = textures.roughness.clone();
            m.ao_texture = textures.ao.clone();
            m.height_texture = textures.height.clone();
            edit.dirty = true;
            edit.missing = false;
        }
        self.save_material(root, rel)?;
        if let Some(id) = target {
            if let Some(node) = self.cena.nodes.iter_mut().find(|n| n.id == id) {
                node.material = Some(rel.to_string());
                self.dirty_scene = true;
            }
        }
        self.preview_dirty = true;
        let target_msg = target
            .and_then(|id| self.cena.node(id).map(|n| n.name.clone()))
            .map(|n| format!(" no nó {n}"))
            .unwrap_or_default();
        Ok(format!("textura aplicada{target_msg} · material {rel}"))
    }
}

// ── helpers puros ──────────────────────────────────────────────────────────

/// Ordem de árvore por `parent`/`id`, com profundidade; órfãos entram no fim
/// (defesa para cenas ainda não validadas em memória).
pub fn ordered_nodes(cena: &Cena) -> Vec<(String, usize)> {
    fn walk(
        cena: &Cena,
        parent: Option<&str>,
        depth: usize,
        seen: &mut std::collections::BTreeSet<String>,
        out: &mut Vec<(String, usize)>,
    ) {
        for node in &cena.nodes {
            if node.parent.as_deref() == parent && seen.insert(node.id.clone()) {
                let id = node.id.clone();
                out.push((id.clone(), depth));
                walk(cena, Some(&id), depth + 1, seen, out);
            }
        }
    }
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    walk(cena, None, 0, &mut seen, &mut out);
    for node in &cena.nodes {
        if seen.insert(node.id.clone()) {
            out.push((node.id.clone(), 0));
        }
    }
    out
}

pub fn kind_label(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Node3d => "nó 3d",
        NodeKind::MeshInstance => "malha",
        NodeKind::Camera => "câmera",
        NodeKind::DirectionalLight => "luz direcional",
        NodeKind::OmniLight => "luz omni",
        NodeKind::SpotLight => "luz spot",
        NodeKind::StaticBody => "corpo estático",
        NodeKind::CharacterBody => "personagem",
        NodeKind::RigidBody => "corpo rígido",
        NodeKind::Area => "área",
        NodeKind::CollisionShape => "colisor",
        NodeKind::Environment => "ambiente",
        NodeKind::Marker => "marcador",
        NodeKind::Script => "script",
    }
}

fn kind_icon(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Node3d => icons::SHAPES,
        NodeKind::MeshInstance => icons::SHAPES,
        NodeKind::Camera => icons::MAXIMIZE,
        NodeKind::DirectionalLight | NodeKind::OmniLight => icons::SUN,
        NodeKind::SpotLight => icons::ZAP,
        NodeKind::StaticBody | NodeKind::CollisionShape => icons::SQUARE,
        NodeKind::CharacterBody => icons::USER,
        NodeKind::RigidBody => icons::CIRCLE,
        NodeKind::Area => icons::CIRCLE_DOT,
        NodeKind::Environment => icons::GLOBE,
        NodeKind::Marker => icons::MAP_PIN,
        NodeKind::Script => icons::CODE,
    }
}

fn kind_trailing(kind: NodeKind) -> String {
    match kind {
        NodeKind::Script => "script".into(),
        _ => "asset".into(),
    }
}

/// Quatérnio `[x,y,z,w]` a partir de Euler em graus (ordem X, depois Y, depois Z).
pub fn euler_deg_to_quat(deg: [f32; 3]) -> [f32; 4] {
    let [rx, ry, rz] = deg.map(f32::to_radians);
    let (sx, cx) = (rx * 0.5).sin_cos();
    let (sy, cy) = (ry * 0.5).sin_cos();
    let (sz, cz) = (rz * 0.5).sin_cos();
    // q = qz * qy * qx
    [
        cz * cy * sx - sz * sy * cx,
        cz * sy * cx + sz * cy * sx,
        sz * cy * cx - cz * sy * sx,
        cz * cy * cx + sz * sy * sx,
    ]
}

/// Euler em graus `[x,y,z]` a partir do quatérnio `[x,y,z,w]`.
pub fn quat_to_euler_deg(q: [f32; 4]) -> [f32; 3] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let q = if len > 1e-8 {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    let [x, y, z, w] = q;
    let r00 = 1.0 - 2.0 * (y * y + z * z);
    let r10 = 2.0 * (x * y + w * z);
    let r20 = 2.0 * (x * z - w * y);
    let r21 = 2.0 * (y * z + w * x);
    let r22 = 1.0 - 2.0 * (x * x + y * y);
    let r12 = 2.0 * (y * z - w * x);
    let r11 = 1.0 - 2.0 * (x * x + z * z);
    let ey = (-r20).clamp(-1.0, 1.0).asin();
    let cy = ey.cos();
    let (ex, ez) = if cy.abs() > 1e-5 {
        (r21.atan2(r22), r10.atan2(r00))
    } else {
        ((-r12).atan2(r11), 0.0)
    };
    [ex.to_degrees(), ey.to_degrees(), ez.to_degrees()]
}

fn project_root_of(path: &Path) -> PathBuf {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Valida um caminho relativo do projeto com a mesma regra do `motor`:
/// rejeita absolutos, `..`, escapes e vazios.
fn safe_relative_path(rel: &str, what: &str) -> Result<PathBuf, String> {
    safe_relative(rel).ok_or_else(|| {
        format!("caminho inválido para {what}: {rel:?} (use um caminho relativo dentro do projeto)")
    })
}

fn collect_scene_refs(
    cena: &Cena,
    materials: &mut BTreeSet<String>,
    assets: &mut BTreeSet<String>,
) {
    for node in &cena.nodes {
        if let Some(material) = &node.material {
            materials.insert(material.clone());
        }
        if let Some(mesh) = &node.mesh {
            assets.insert(mesh.clone());
        }
        if let Some(script) = &node.script {
            assets.insert(script.clone());
        }
    }
}

/// Copia um arquivo referenciado de um projeto antigo para a nova raiz,
/// preservando o caminho relativo e sem sobrescrever o que já existe.
fn copy_project_file(
    old_can: &Path,
    new_root: &Path,
    assets_dir: &str,
    rel: &str,
) -> Result<(), String> {
    let _ = safe_relative_path(rel, "arquivo do projeto")?;
    let Some(src) = resolve_existing(old_can, assets_dir, rel) else {
        return Ok(());
    };
    let Ok(within) = src.strip_prefix(old_can) else {
        return Ok(());
    };
    let within_rel = within.to_string_lossy().replace('\\', "/");
    let Some(dest_rel) = safe_relative(&within_rel) else {
        return Ok(());
    };
    let dest = new_root.join(&dest_rel);
    if dest.exists() {
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("não consegui criar {}: {e}", parent.display()))?;
    }
    std::fs::copy(&src, &dest).map_err(|e| {
        format!(
            "não consegui copiar {} para {}: {e}",
            src.display(),
            dest.display()
        )
    })?;
    Ok(())
}

fn camera_projection_label(projection: &str) -> &str {
    match projection {
        "orthogonal" => "ortográfica",
        "frustum" => "frustum",
        _ => "perspectiva",
    }
}

fn collision_shape_label(shape: CollisionShape) -> &'static str {
    match shape {
        CollisionShape::Box => "caixa",
        CollisionShape::Sphere => "esfera",
        CollisionShape::Capsule => "cápsula",
        CollisionShape::Cylinder => "cilindro",
        CollisionShape::WorldBoundary => "limite do mundo",
        CollisionShape::ConvexPolygon => "polígono convexo",
        CollisionShape::ConcavePolygon => "polígono côncavo",
        CollisionShape::Unknown => "desconhecida",
    }
}

/// Pasta do projeto Godot original registrada em `meta.godot.origem` de um
/// projeto importado, se ela ainda tiver `project.godot`.
fn godot_origem_do_projeto(project: &Project) -> Option<PathBuf> {
    let origem = project.meta.get("godot")?.get("origem")?.as_str()?;
    let path = PathBuf::from(origem);
    path.join("project.godot").is_file().then_some(path)
}

/// Cena shell gerada por GDScript: um único nó com script, sem malha nem
/// primitiva, vinda de um `.tscn` (pode ser assada em runtime).
fn cena_e_shell_godot(cena: &Cena) -> bool {
    let shell = cena.nodes.len() == 1
        && cena.nodes[0].script.is_some()
        && cena.nodes[0].mesh.is_none()
        && cena.nodes[0].primitive.is_none();
    shell
        && cena
            .meta
            .get("godot")
            .and_then(|v| v.get("path"))
            .and_then(|v| v.as_str())
            .is_some_and(|p| p.ends_with(".tscn"))
}

fn dica_shell_godot(shell: bool) -> &'static str {
    if shell {
        " · cena shell gerada por GDScript: use «assar cena em runtime… (ponte Godot)»"
    } else {
        ""
    }
}

/// A exportação nunca grava dentro da origem Anima (o destino é uma pasta
/// nova `<pai>/<slug>-godot`); explica isso quando a pasta escolhida está
/// dentro do projeto.
fn canonico_aproximado(path: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(path) {
        return c;
    }
    let mut atual = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|d| d.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut sufixo = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(&atual) {
            let mut out = c;
            for parte in sufixo.iter().rev() {
                out.push(parte);
            }
            return out;
        }
        let Some(nome) = atual.file_name().map(|n| n.to_os_string()) else {
            return path.to_path_buf();
        };
        sufixo.push(nome);
        if !atual.pop() {
            return path.to_path_buf();
        }
    }
}

fn verificar_pasta_pai_fora_do_projeto(origem: &Path, pai: &Path) -> Result<(), String> {
    let origem_can = canonico_aproximado(origem);
    let pai_can = canonico_aproximado(pai);
    if pai_can == origem_can || pai_can.starts_with(&origem_can) {
        return Err(format!(
            "a pasta escolhida está dentro do projeto ({}); escolha uma pasta fora de {} (por exemplo, a pasta acima)",
            pai.display(),
            origem.display()
        ));
    }
    Ok(())
}

/// Importa pela ponte opcional um projeto Godot 4 para
/// `<root>/Dev/godot/<slug>` (pasta nova, sem sobrescrever).
fn importar_godot_para_cofre(origem: &Path, root: &Path) -> Result<(PathBuf, Relatorio), String> {
    let base = root.join("Dev").join("godot");
    std::fs::create_dir_all(&base)
        .map_err(|e| format!("não consegui criar {}: {e}", base.display()))?;
    let nome = std::fs::read_to_string(origem.join("project.godot"))
        .ok()
        .and_then(|texto| ProjetoGodot::analisar(&texto).ok())
        .and_then(|pg| pg.nome())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| {
            origem
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("godot")
                .to_string()
        });
    let destino = unique_dir(&base, &slug_arquivo(&nome));
    let rel = importar_godot(origem, &destino)
        .map_err(|e| format!("não consegui importar Godot: {e}"))?;
    Ok((destino, rel))
}

/// Importa pela ponte opcional um `.tscn` sem `project.godot` (cena
/// isolada) para `<root>/Dev/godot/<slug>` (pasta nova).
fn importar_cena_isolada_para_cofre(
    tscn: &Path,
    root: &Path,
) -> Result<(PathBuf, Relatorio), String> {
    let base = root.join("Dev").join("godot");
    std::fs::create_dir_all(&base)
        .map_err(|e| format!("não consegui criar {}: {e}", base.display()))?;
    let nome = tscn
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("cena");
    let destino = unique_dir(&base, &slug_arquivo(nome));
    let rel = importar_cena_isolada(tscn, &destino)
        .map_err(|e| format!("não consegui importar a cena .tscn: {e}"))?;
    Ok((destino, rel))
}

/// Nome de pasta seguro para importar/exportar Godot (ex.: "Lady of Steel —
/// Godot" -> "lady-of-steel-godot").
fn slug_arquivo(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in name.chars() {
        let c = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' => Some('i'),
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => Some('o'),
            'ú' | 'ù' | 'û' | 'ü' => Some('u'),
            'ç' => Some('c'),
            'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => Some('a'),
            'É' | 'È' | 'Ê' | 'Ë' => Some('e'),
            'Í' | 'Ì' | 'Î' | 'Ï' => Some('i'),
            'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => Some('o'),
            'Ú' | 'Ù' | 'Û' | 'Ü' => Some('u'),
            'Ç' => Some('c'),
            _ => None,
        };
        if let Some(c) = c {
            out.push(c);
            dash = false;
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "projeto".into()
    } else {
        trimmed.to_string()
    }
}

/// Pasta nova dentro de `base` (acrescenta -2, -3… se já existir).
fn unique_dir(base: &Path, name: &str) -> PathBuf {
    let first = base.join(name);
    if !first.exists() {
        return first;
    }
    for n in 2..10_000 {
        let p = base.join(format!("{name}-{n}"));
        if !p.exists() {
            return p;
        }
    }
    base.join(format!("{name}-{}", std::process::id()))
}

fn bundle_dir_for(parent: &Path, project_name: &str) -> PathBuf {
    let name = format!("{}-anima-game", slug_arquivo(project_name));
    unique_dir(parent, &name)
}

fn short_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().into_owned())
}

fn project_file_in_bundle(dir: &Path, manifest: &motor::GameManifest) -> Option<PathBuf> {
    if !manifest.project.trim().is_empty() {
        if let Some(rel) = motor::project::safe_relative(&manifest.project) {
            let path = dir.join(rel);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("tanima"))
}

fn fill_rect(ui: &egui::Ui) -> egui::Rect {
    let mut r = ui.available_rect_before_wrap();
    let bottom = ui.ctx().content_rect().bottom() - 14.0;
    if bottom.is_finite() && bottom > r.min.y {
        r.max.y = bottom;
    }
    r
}

/// Widget flutuante sobre o viewport (camada de primeiro plano, sem consumir
/// layout do palco). O fundo é opaco para o texto continuar legível sobre a cena.
fn floating_area<R>(
    ctx: &egui::Context,
    id: &str,
    pos: egui::Pos2,
    width: f32,
    p: Palette,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let width = width.max(120.0);
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(p.bg)
                .stroke(Stroke::new(1.0_f32, p.border_strong))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width((width - 16.0).max(80.0));
                    add(ui)
                })
                .inner
        })
        .inner
}

fn drag_f32(
    ui: &mut egui::Ui,
    value: &mut f32,
    speed: f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    ui.add(egui::DragValue::new(value).speed(speed).range(range))
        .changed()
}

fn glyph_menu(
    ui: &mut egui::Ui,
    glyph: &str,
    tip: &str,
    p: Palette,
    content: impl FnOnce(&mut egui::Ui),
) {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.bg_stroke = egui::Stroke::NONE;
        }
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.hovered.weak_bg_fill = p.bg_hover;
        w.active.weak_bg_fill = p.bg_active;
        w.open.weak_bg_fill = p.bg_hover;
        let r = ui.menu_button(kit::icon(glyph, 14.0).color(p.muted), content);
        if !tip.is_empty() {
            r.response.on_hover_text(tip);
        }
    });
}

fn primitive_editor(
    ui: &mut egui::Ui,
    node_id: &str,
    primitive: &mut Option<PrimitiveDef>,
    p: Palette,
) -> bool {
    let mut changed = false;
    let current = match primitive {
        None => "nenhuma",
        Some(PrimitiveDef::Box { .. }) => "caixa",
        Some(PrimitiveDef::Sphere { .. }) => "esfera",
        Some(PrimitiveDef::Plane { .. }) => "plano",
        Some(PrimitiveDef::Capsule { .. }) => "cápsula",
    };
    egui::ComboBox::from_id_salt(("jogo3d-primitive", node_id))
        .width(160.0)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (label, kind) in [
                ("nenhuma", 0),
                ("caixa", 1),
                ("esfera", 2),
                ("plano", 3),
                ("cápsula", 4),
            ] {
                if ui.selectable_label(current == label, label).clicked() {
                    *primitive = match kind {
                        1 => Some(PrimitiveDef::Box {
                            size: [1.0, 1.0, 1.0],
                        }),
                        2 => Some(PrimitiveDef::Sphere { radius: 0.5 }),
                        3 => Some(PrimitiveDef::Plane { size: [1.0, 1.0] }),
                        4 => Some(PrimitiveDef::Capsule {
                            radius: 0.5,
                            height: 1.8,
                        }),
                        _ => None,
                    };
                    changed = true;
                }
            }
        });
    match primitive {
        Some(PrimitiveDef::Box { size }) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("tam").size(10.0).color(p.faint));
                for (i, label) in ["x", "y", "z"].iter().enumerate() {
                    ui.label(RichText::new(*label).size(9.0).color(p.faint));
                    if drag_f32(ui, &mut size[i], 0.05, 0.01..=10_000.0) {
                        changed = true;
                    }
                }
            });
        }
        Some(PrimitiveDef::Sphere { radius }) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("raio").size(10.0).color(p.faint));
                if drag_f32(ui, radius, 0.05, 0.01..=10_000.0) {
                    changed = true;
                }
            });
        }
        Some(PrimitiveDef::Plane { size }) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("tam").size(10.0).color(p.faint));
                for (i, label) in ["x", "z"].iter().enumerate() {
                    ui.label(RichText::new(*label).size(9.0).color(p.faint));
                    if drag_f32(ui, &mut size[i], 0.05, 0.01..=10_000.0) {
                        changed = true;
                    }
                }
            });
        }
        Some(PrimitiveDef::Capsule { radius, height }) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("raio").size(10.0).color(p.faint));
                if drag_f32(ui, radius, 0.05, 0.01..=10_000.0) {
                    changed = true;
                }
                ui.label(RichText::new("alt").size(10.0).color(p.faint));
                if drag_f32(ui, height, 0.05, 0.01..=10_000.0) {
                    changed = true;
                }
            });
        }
        None => {}
    }
    changed
}

fn collision_editor(
    ui: &mut egui::Ui,
    node_id: &str,
    col: &mut CollisionDef,
    node_kind: NodeKind,
    p: Palette,
) -> bool {
    let mut changed = false;
    let trigger_label = match node_kind {
        NodeKind::Area => "gatilho (área sempre)",
        NodeKind::CharacterBody => "trigger (não usado)",
        _ => "trigger",
    };
    let trigger_tip = match node_kind {
        NodeKind::Area => "Toda Area é sempre gatilho no play; o valor fica preservado no .tcena.",
        NodeKind::CharacterBody => {
            "CharacterBody não honra trigger no motor; o valor fica preservado no .tcena."
        }
        _ => "StaticBody, RigidBody e CollisionShape detectam entrada/saída sem empurrar quando o trigger está ligado.",
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("forma").size(10.0).color(p.faint));
        egui::ComboBox::from_id_salt(("jogo3d-collision", node_id))
            .width(135.0)
            .selected_text(collision_shape_label(col.shape))
            .show_ui(ui, |ui| {
                for shape in CollisionShape::ALL {
                    if ui
                        .selectable_label(col.shape == shape, collision_shape_label(shape))
                        .clicked()
                        && col.shape != shape
                    {
                        col.shape = shape;
                        changed = true;
                    }
                }
            });
        ui.label(RichText::new(trigger_label).size(10.0).color(p.faint))
            .on_hover_text(trigger_tip);
        if kit::toggle(ui, &mut col.trigger, p).changed() {
            changed = true;
        }
    });
    match col.shape {
        CollisionShape::Box => {
            let mut size = col.box_size();
            let mut geo_changed = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("tam").size(10.0).color(p.faint));
                for (i, label) in ["x", "y", "z"].iter().enumerate() {
                    ui.label(RichText::new(*label).size(9.0).color(p.faint));
                    if drag_f32(ui, &mut size[i], 0.05, 0.01..=10_000.0) {
                        geo_changed = true;
                    }
                }
            });
            if geo_changed {
                col.size = Some(size);
                changed = true;
            }
        }
        CollisionShape::Sphere => {
            let mut radius = col.radius_value();
            let mut geo_changed = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("raio").size(10.0).color(p.faint));
                if drag_f32(ui, &mut radius, 0.05, 0.01..=10_000.0) {
                    geo_changed = true;
                }
            });
            if geo_changed {
                col.radius = Some(radius);
                changed = true;
            }
        }
        CollisionShape::Capsule | CollisionShape::Cylinder => {
            let mut radius = col.radius_value();
            let mut height = col.height_value();
            let mut geo_changed = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("raio").size(10.0).color(p.faint));
                if drag_f32(ui, &mut radius, 0.05, 0.01..=10_000.0) {
                    geo_changed = true;
                }
                ui.label(RichText::new("alt").size(10.0).color(p.faint));
                if drag_f32(ui, &mut height, 0.05, 0.01..=10_000.0) {
                    geo_changed = true;
                }
            });
            if geo_changed {
                col.radius = Some(radius);
                col.height = Some(height.max(2.0 * radius));
                changed = true;
            }
            if col.shape == CollisionShape::Cylinder {
                ui.label(
                    RichText::new("física: cilindro aproximado por cápsula")
                        .size(9.0)
                        .color(p.faint),
                );
            }
        }
        CollisionShape::WorldBoundary
        | CollisionShape::ConvexPolygon
        | CollisionShape::ConcavePolygon
        | CollisionShape::Unknown => {
            ui.label(
                RichText::new("física: forma aproximada por caixa (tipo preservado)")
                    .size(9.0)
                    .color(p.faint),
            );
        }
    }
    changed
}

fn body_editor(ui: &mut egui::Ui, body: &mut BodyDef, project_gravity: f32, p: Palette) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("massa").size(10.0).color(p.faint));
        if drag_f32(ui, &mut body.mass, 0.1, 0.01..=10_000.0) {
            changed = true;
        }
        ui.label(RichText::new("veloc").size(10.0).color(p.faint));
        if drag_f32(ui, &mut body.speed, 0.1, 0.0..=200.0) {
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("corre").size(10.0).color(p.faint));
        if drag_f32(ui, &mut body.run, 0.1, 0.0..=200.0) {
            changed = true;
        }
        ui.label(RichText::new("pulo").size(10.0).color(p.faint));
        if drag_f32(ui, &mut body.jump, 0.1, 0.0..=200.0) {
            changed = true;
        }
    });
    let mut own_gravity = body.gravity.is_some();
    ui.horizontal(|ui| {
        ui.label(RichText::new("grav. própria").size(10.0).color(p.faint));
        if kit::toggle(ui, &mut own_gravity, p).changed() {
            body.gravity = if own_gravity {
                Some(project_gravity)
            } else {
                None
            };
            changed = true;
        }
    });
    if let Some(g) = body.gravity.as_mut() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("gravidade").size(10.0).color(p.faint));
            if drag_f32(ui, g, 0.1, 0.0..=100.0) {
                changed = true;
            }
        });
    }
    changed
}

fn asset_field(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<String>,
    filter_name: &str,
    filters: &[&str],
    root: &Path,
    p: Palette,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(10.0).color(p.faint));
        let mut text = value.clone().unwrap_or_default();
        let r = ui.add(
            egui::TextEdit::singleline(&mut text)
                .desired_width(125.0)
                .hint_text("relativo ao projeto"),
        );
        if r.changed() {
            *value = if text.trim().is_empty() {
                None
            } else {
                Some(text.trim().to_string())
            };
            changed = true;
        }
        if kit::icon_button_sized(
            ui,
            icons::FOLDER_OPEN,
            "escolher arquivo",
            false,
            p,
            24.0,
            12.0,
        )
        .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(filter_name, filters)
                .set_directory(root)
                .pick_file()
            {
                if let Ok(rel) = copy_asset_into_project(root, &path) {
                    *value = Some(rel);
                    changed = true;
                }
            }
        }
        if value.is_some()
            && kit::icon_button_sized(ui, icons::X, "limpar campo", false, p, 24.0, 12.0).clicked()
        {
            *value = None;
            changed = true;
        }
    });
    changed
}

/// Devolve o caminho relativo seguro de `source` para gravar no campo de
/// asset: se já estiver dentro da raiz do projeto, usa o relativo existente;
/// se estiver fora, copia para `<root>/assets/<nome-único>` sem sobrescrever.
fn copy_asset_into_project(root: &Path, source: &Path) -> Result<String, String> {
    let src_can = std::fs::canonicalize(source)
        .map_err(|e| format!("não consegui resolver o arquivo {}: {e}", source.display()))?;
    if !src_can.is_file() {
        return Err(format!("não é um arquivo: {}", source.display()));
    }
    if let Ok(root_can) = std::fs::canonicalize(root) {
        if let Ok(rel) = src_can.strip_prefix(&root_can) {
            let rel = rel.to_string_lossy().replace('\\', "/");
            if safe_relative(&rel).is_some() {
                return Ok(rel);
            }
        }
    }
    let assets_dir = root.join("assets");
    std::fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("não consegui criar {}: {e}", assets_dir.display()))?;
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("asset");
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .filter(|s| !s.is_empty());
    for n in 1..10_000 {
        let name = match (n, ext) {
            (1, Some(ext)) => format!("{stem}.{ext}"),
            (1, None) => stem.to_string(),
            (n, Some(ext)) => format!("{stem}-{n}.{ext}"),
            (n, None) => format!("{stem}-{n}"),
        };
        let rel = format!("assets/{name}");
        if safe_relative(&rel).is_none() {
            return Err(format!("nome de asset inválido: {name:?}"));
        }
        let dest = root.join("assets").join(&name);
        if dest.exists() {
            continue;
        }
        std::fs::copy(&src_can, &dest).map_err(|e| {
            format!(
                "não consegui copiar {} para {}: {e}",
                source.display(),
                dest.display()
            )
        })?;
        return Ok(rel);
    }
    Err("não consegui escolher um nome único para o asset".into())
}

fn overlay_box(ui: &egui::Ui, pos: egui::Pos2, lines: &[String], color: Color32, p: Palette) {
    if lines.is_empty() {
        return;
    }
    let line_h = 15.0;
    let h = lines.len() as f32 * line_h + 12.0;
    let max_w = (lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * 6.4 + 20.0)
        .clamp(160.0, 620.0);
    let rect = egui::Rect::from_min_size(pos, egui::vec2(max_w, h));
    let bg = Color32::from_rgba_unmultiplied(
        p.bg.r(),
        p.bg.g(),
        p.bg.b(),
        if p.dark { 220 } else { 210 },
    );
    ui.painter().rect_filled(rect, 5.0, bg);
    ui.painter().rect_stroke(
        rect,
        5.0,
        Stroke::new(1.0_f32, p.border_strong),
        egui::StrokeKind::Inside,
    );
    for (i, line) in lines.iter().enumerate() {
        let txt = truncate_chars(line, 92);
        ui.painter().text(
            rect.left_top() + egui::vec2(8.0, 6.0 + i as f32 * line_h),
            egui::Align2::LEFT_TOP,
            txt,
            egui::FontId::monospace(9.5),
            if i == 0 { color } else { p.muted },
        );
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

// ── testes ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use motor::GameManifest;

    #[test]
    fn o_starter_tem_camera_luz_chao_e_salva_volta() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Jogo3D::new_starter("Meu Jogo 3D");
        assert_eq!(j.project.format, "anima.projeto");
        assert_eq!(j.cena.format, "anima.cena");
        assert!(j.dirty_project && j.dirty_scene);
        let kinds: Vec<NodeKind> = j.cena.nodes.iter().map(|n| n.kind).collect();
        assert!(kinds.contains(&NodeKind::Camera));
        assert!(kinds.contains(&NodeKind::DirectionalLight));
        assert!(kinds.contains(&NodeKind::StaticBody));
        assert!(kinds.contains(&NodeKind::CharacterBody));
        let chao = j.cena.node("chao").unwrap();
        assert!(matches!(chao.primitive, Some(PrimitiveDef::Box { .. })));
        assert!(chao.collision.is_some());
        let cam = j.cena.node("camera").unwrap().camera.as_ref().unwrap();
        assert!(
            !cam.active,
            "starter usa a câmera de acompanhamento no play"
        );
        assert_eq!(cam.projection, "perspective");
        assert!((cam.size - 1.0).abs() < 1e-6);
        let luz = j.cena.node("sol").unwrap().light.as_ref().unwrap();
        assert!(!luz.shadow_enabled);
        assert!(luz.attenuation.is_none());
        j.cena.validate().unwrap();
        j.project.validate().unwrap();

        let path = d.path().join("Dev/jogo3d/projeto.tanima");
        j.save_as(&path).unwrap();
        assert!(path.is_file());
        assert!(d.path().join("Dev/jogo3d/cenas/main.tcena").is_file());
        assert!(!j.dirty_project && !j.dirty_scene);
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.starts_with("[tanima format=2"), "{raw}");
        assert!(raw.contains("uid=\"uid://"), "{raw}");
        let cena_raw =
            std::fs::read_to_string(d.path().join("Dev/jogo3d/cenas/main.tcena")).unwrap();
        assert!(cena_raw.starts_with("[tcena format=2"), "{cena_raw}");
        assert!(cena_raw.contains("uid=\"uid://"), "{cena_raw}");

        let back = Jogo3D::load_project(&path).unwrap();
        assert_eq!(back.project.name, "Meu Jogo 3D");
        assert_eq!(back.cena.nodes.len(), j.cena.nodes.len());
        assert!(back.cena.node("camera").is_some());
        assert!(back.cena.node("sol").is_some());
        assert!(back.cena.node("chao").is_some());
        assert_eq!(back.active_scene, "cenas/main.tcena");
        assert!(!back.dirty_project && !back.dirty_scene);
    }

    #[test]
    fn materiais_e_scripts_sao_salvos_em_texto_tipado_e_reabrem_no_jogo() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut j = Jogo3D::new_starter("tipado");
        let projeto = root.join("tipado.tanima");
        j.save_as(&projeto).unwrap();

        j.cena
            .nodes
            .iter_mut()
            .find(|n| n.id == "chao")
            .unwrap()
            .material = Some("materiais/pedra.tmat".into());
        j.sync_material(root, "chao").unwrap();
        {
            let edit = j.materials.get_mut("materiais/pedra.tmat").unwrap();
            edit.material.albedo = [0.3, 0.4, 0.5, 1.0];
            edit.dirty = true;
        }
        j.dirty_scene = true;
        j.save(root).unwrap();

        let tmat = root.join("materiais/pedra.tmat");
        let texto_mat = std::fs::read_to_string(&tmat).unwrap();
        assert!(texto_mat.starts_with("[trec"), "{texto_mat}");
        assert!(texto_mat.contains("type=\"Material\""), "{texto_mat}");
        let mat = Material::load(&tmat).unwrap();
        assert_eq!(mat.albedo, [0.3, 0.4, 0.5, 1.0]);

        // Script nativo `.tscript` é aceito no campo do nó e no save/reabertura.
        let script = root.join("scripts/porta.tscript");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        let script_doc = motor::ScriptDoc::parse_source(
            "extends Node3D\n@export var aberta: bool = false\nfunc abrir():\n\tpass\n",
        )
        .unwrap();
        script_doc.save(&script).unwrap();
        assert!(std::fs::read_to_string(&script)
            .unwrap()
            .starts_with("[tscript"));
        j.cena
            .nodes
            .iter_mut()
            .find(|n| n.id == "heroi")
            .unwrap()
            .script = Some("scripts/porta.tscript".into());
        j.dirty_scene = true;
        j.save(root).unwrap();

        // O UID do projeto é estável ao reabrir e salvar de novo.
        let uid_antes = Project::load(&projeto).unwrap().uid;
        let mut back = Jogo3D::load_project(&projeto).unwrap();
        assert_eq!(back.project.uid, uid_antes);
        assert_eq!(
            back.cena.node("heroi").unwrap().script.as_deref(),
            Some("scripts/porta.tscript")
        );
        assert_eq!(
            back.cena.node("chao").unwrap().material.as_deref(),
            Some("materiais/pedra.tmat")
        );
        back.sync_material(root, "chao").unwrap();
        assert!(back.materials.contains_key("materiais/pedra.tmat"));
        assert_eq!(
            back.materials["materiais/pedra.tmat"].material.albedo,
            [0.3, 0.4, 0.5, 1.0]
        );
    }

    #[test]
    fn inspetor_mostra_uid_e_contagens_do_projeto_tipado_sem_janela() {
        let d = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let p = Palette::new(&Default::default());
        let mut j = Jogo3D::new_starter("ui tipada");
        let marca = j.add_node(NodeKind::Marker, None);
        j.selected = Some(marca);
        j.show_inspector = true;
        j.show_tree = true;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = techne_gui::testutil::run_ui(&ctx, input, |ui| {
            j.ui(ui, d.path(), p);
        });
        assert_eq!(j.tab, JogoTab::Cena);
    }

    #[test]
    fn arvore_adiciona_renomeia_remove_com_filhos_e_desfaz() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Jogo3D::new_starter("arvore");
        j.save_as(&d.path().join("jogo.tanima")).unwrap();
        let before = j.cena.nodes.len();
        let pai = j.add_node(NodeKind::Marker, None);
        assert_eq!(j.cena.nodes.len(), before + 1);
        assert_eq!(j.selected.as_deref(), Some(pai.as_str()));
        let filho = j.add_node(NodeKind::MeshInstance, Some(pai.clone()));
        assert_eq!(
            j.cena.node(&filho).unwrap().parent.as_deref(),
            Some(pai.as_str())
        );
        assert!(j.cena.node(&filho).unwrap().primitive.is_some());
        assert_eq!(j.ordered().len(), j.cena.nodes.len());
        j.cena.validate().unwrap();

        assert!(j.rename_node(&filho, "caixa nova"));
        assert_eq!(j.cena.node(&filho).unwrap().name, "caixa nova");
        j.cena.validate().unwrap();

        let removed = j.remove_node(&pai);
        assert_eq!(removed, 2, "pai e filho saem juntos");
        assert!(j.cena.node(&pai).is_none());
        assert!(j.cena.node(&filho).is_none());
        j.cena.validate().unwrap();

        assert!(j.undo_scene(d.path()));
        assert!(j.cena.node(&pai).is_some());
        assert!(j.cena.node(&filho).is_some());
        // o undo grava a cena restaurada no disco
        let saved = Cena::load(&d.path().join("cenas/main.tcena")).unwrap();
        assert!(saved.node(&filho).is_some());
        assert!(j.redo_scene(d.path()));
        assert!(j.cena.node(&pai).is_none());
        j.cena.validate().unwrap();

        // adicionar e desfazer também volta
        let marca = j.add_node(NodeKind::Area, None);
        assert!(j.undo_scene(d.path()));
        assert!(j.cena.node(&marca).is_none());
    }

    #[test]
    fn nova_cena_entra_no_projeto_e_carrega() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Jogo3D::new_starter("cenas");
        j.save_as(&d.path().join("jogo.tanima")).unwrap();
        let rel = j.new_scene().unwrap();
        assert_eq!(rel, "cenas/cena1.tcena");
        assert!(j.project.scenes.contains(&rel));
        assert_eq!(j.active_scene, rel);
        j.save(d.path()).unwrap();
        assert!(d.path().join(&rel).is_file());
        let back = Jogo3D::load_project(&d.path().join("jogo.tanima")).unwrap();
        assert!(back.project.scenes.contains(&rel));
        let mut back = back;
        back.load_scene(&rel, d.path()).unwrap();
        assert!(back.cena.node("camera").is_some());
        back.load_scene("cenas/main.tcena", d.path()).unwrap();
        assert_eq!(back.active_scene, "cenas/main.tcena");
    }

    #[test]
    fn euler_e_quaternion_ida_e_volta() {
        for deg in [
            [0.0, 0.0, 0.0],
            [-26.565, 0.0, 0.0],
            [10.0, 20.0, 30.0],
            [-35.0, 15.5, -40.0],
            [90.0, 0.0, 0.0],
        ] {
            let q = euler_deg_to_quat(deg);
            let back = quat_to_euler_deg(q);
            let q2 = euler_deg_to_quat(back);
            // mesma rotação: compara q com q2 (ou -q)
            let dot = q[0] * q2[0] + q[1] * q2[1] + q[2] * q2[2] + q[3] * q2[3];
            assert!(dot.abs() > 0.9999, "{deg:?} -> {back:?} (dot {dot})");
        }
    }

    #[test]
    fn material_referenciado_e_editado_salvo_e_recarregado() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Jogo3D::new_starter("materiais");
        let path = d.path().join("jogo.tanima");
        j.save_as(&path).unwrap();
        {
            let chao = j.cena.nodes.iter_mut().find(|n| n.id == "chao").unwrap();
            chao.material = Some("materiais/chao.tmat".into());
        }
        j.sync_material(d.path(), "chao").unwrap();
        assert!(j.materials["materiais/chao.tmat"].missing);
        let edit = j.materials.get_mut("materiais/chao.tmat").unwrap();
        edit.material.albedo = [0.2, 0.4, 0.6, 1.0];
        edit.material.albedo_texture = Some("texturas/grama.png".into());
        edit.material.metallic = 0.25;
        edit.material.roughness = 0.65;
        edit.material.emission = [0.1, 0.0, 0.0];
        edit.dirty = true;
        j.save(d.path()).unwrap();
        let mat_path = d.path().join("materiais/chao.tmat");
        assert!(mat_path.is_file());
        let disk = Material::load(&mat_path).unwrap();
        assert_eq!(disk.albedo, [0.2, 0.4, 0.6, 1.0]);
        assert_eq!(disk.albedo_texture.as_deref(), Some("texturas/grama.png"));
        assert!((disk.metallic - 0.25).abs() < 1e-6);
        assert!((disk.roughness - 0.65).abs() < 1e-6);
        assert_eq!(disk.emission, [0.1, 0.0, 0.0]);

        let mut back = Jogo3D::load_project(&path).unwrap();
        back.sync_material(d.path(), "chao").unwrap();
        let loaded = &back.materials["materiais/chao.tmat"];
        assert!(!loaded.missing);
        assert_eq!(loaded.material.albedo, [0.2, 0.4, 0.6, 1.0]);
    }

    #[test]
    fn preview_software_e_play_da_cena_starter() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Jogo3D::new_starter("previa");
        let path = d.path().join("jogo.tanima");
        j.save_as(&path).unwrap();
        let root = j.project_dir(d.path());
        let world =
            World::from_project_and_scene(j.project.clone(), j.cena.clone(), &root).unwrap();
        assert!(
            world.missing_assets.is_empty(),
            "{:?}",
            world.missing_assets
        );
        let frame = motor::render_preview(&world, 160, 90);
        assert_eq!(frame.w, 160);
        assert_eq!(frame.h, 90);
        assert_eq!(frame.rgba.len(), 160 * 90 * 4);
        let first = &frame.rgba[0..3];
        assert!(
            frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[..3] != first[..]),
            "a prévia precisa desenhar a cena (não só uma cor)"
        );

        j.play_start(d.path()).unwrap();
        assert!(j.play_running());
        let neutral = PlayerInput::default();
        for _ in 0..30 {
            j.step_play(1.0 / 60.0, &neutral, false);
        }
        let chao_antes = j.cena.clone();
        let frente = PlayerInput {
            frente: 1.0,
            ..PlayerInput::default()
        };
        for _ in 0..60 {
            j.step_play(1.0 / 60.0, &frente, false);
        }
        let pos = j
            .play
            .as_ref()
            .unwrap()
            .world
            .character_pos()
            .expect("personagem vivo");
        assert!(pos.z > 0.5, "andou para frente: z={}", pos.z);
        assert!(pos.y.abs() < 2.0, "ficou perto do chão: y={}", pos.y);
        j.play_toggle_pause();
        assert!(j.play_paused());
        let paused_pos = j.play.as_ref().unwrap().world.character_pos().unwrap();
        j.step_play(1.0 / 60.0, &frente, false);
        let still = j.play.as_ref().unwrap().world.character_pos().unwrap();
        assert_eq!((paused_pos.x, paused_pos.z), (still.x, still.z));
        j.play_stop();
        assert!(!j.play_running());
        assert_eq!(j.cena, chao_antes, "parar não mexe na cena editada");
    }

    #[test]
    fn exporta_e_importa_bundle_anima_game_v2() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Jogo3D::new_starter("bundle");
        let projeto = d.path().join("projeto");
        let path = projeto.join("jogo.tanima");
        j.save_as(&path).unwrap();
        let out = d.path().join("saida");
        let manifest = j.export_bundle(&projeto, &out).unwrap();
        assert_eq!(manifest.format, "anima.game");
        assert_eq!(manifest.version, 2);
        assert_eq!(manifest.engine, "anima-engine-3d");
        assert!(out.join("manifest.json").is_file());
        assert!(out.join("jogo.tanima").is_file());
        let on_disk: GameManifest =
            serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(on_disk, manifest);
        assert!(manifest.missing.is_empty(), "{:?}", manifest.missing);

        let imported = Jogo3D::import_bundle(&out).unwrap();
        assert_eq!(imported.project.name, "bundle");
        assert_eq!(imported.cena.nodes.len(), j.cena.nodes.len());
        assert!(imported.cena.node("camera").is_some());
        assert!(imported.cena.node("chao").is_some());
        assert_eq!(imported.active_scene, "cenas/main.tcena");

        let mut current = Jogo3D::default();
        current.import_bundle_replace(&out).unwrap();
        assert!(current.status.contains("bundle importado"));
        assert_eq!(current.project.name, "bundle");
    }

    #[test]
    fn abrir_tcena_dentro_e_fora_da_pasta_do_projeto() {
        let d = tempfile::tempdir().unwrap();
        let projeto = d.path().join("projeto");
        let mut jogo = Jogo3D::new_starter("abrir cena");
        jogo.save_as(&projeto.join("jogo.tanima")).unwrap();
        let mut extra = starter_cena("extra");
        extra.nodes.retain(|n| n.id != "heroi");
        let extra_path = projeto.join("cenas/extra.tcena");
        extra.save(&extra_path).unwrap();
        jogo.open_scene_file(&extra_path).unwrap();
        assert_eq!(jogo.active_scene, "cenas/extra.tcena");
        assert!(jogo.project.scenes.iter().any(|s| s == "cenas/extra.tcena"));
        assert!(jogo.cena.node("heroi").is_none());

        // fora da pasta do projeto vira um projeto novo com essa cena principal
        let solta_dir = d.path().join("solta");
        std::fs::create_dir_all(&solta_dir).unwrap();
        let solta = solta_dir.join("minha.tcena");
        starter_cena("minha").save(&solta).unwrap();
        jogo.open_scene_file(&solta).unwrap();
        assert_eq!(jogo.active_scene, "minha.tcena");
        assert_eq!(jogo.project.main_scene, "minha.tcena");
        assert_eq!(jogo.project.scenes, vec!["minha.tcena".to_string()]);
        assert_eq!(
            jogo.project_path.as_deref(),
            Some(solta_dir.join("projeto.tanima").as_path())
        );
        assert!(jogo.dirty_project);
    }

    #[test]
    fn default_nao_conta_como_nao_salvo_e_new_starter_conta() {
        let d = tempfile::tempdir().unwrap();
        let default = Jogo3D::default();
        assert!(!default.has_unsaved());
        assert!(default.project_path.is_none());

        let mut j = Jogo3D::new_starter("novo");
        assert!(j.has_unsaved());
        j.save_as(&d.path().join("jogo.tanima")).unwrap();
        assert!(!j.has_unsaved());
        j.dirty_project = true;
        assert!(j.has_unsaved());
        j.dirty_project = false;
        j.dirty_scene = true;
        assert!(j.has_unsaved());
        j.dirty_scene = false;
        j.materials.insert(
            "materiais/x.tmat".into(),
            MaterialEdit {
                material: Material::new("x", [1.0, 1.0, 1.0, 1.0]),
                dirty: true,
                missing: true,
            },
        );
        assert!(j.has_unsaved());
    }

    #[test]
    fn trocar_de_cena_salva_tudo_e_desfazer_nao_grava_cena_antiga_na_nova() {
        let d = tempfile::tempdir().unwrap();
        let projeto = d.path().join("proj");
        let path = projeto.join("jogo.tanima");
        let mut j = Jogo3D::new_starter("undo entre cenas");
        j.save_as(&path).unwrap();
        let extra = j.new_scene().unwrap();
        j.save(d.path()).unwrap();
        j.load_scene("cenas/main.tcena", d.path()).unwrap();

        // suja cena, projeto e material na cena principal
        let marca = j.add_node(NodeKind::Marker, None);
        j.cena
            .nodes
            .iter_mut()
            .find(|n| n.id == "chao")
            .unwrap()
            .material = Some("materiais/chao.tmat".into());
        j.sync_material(d.path(), "chao").unwrap();
        {
            let edit = j.materials.get_mut("materiais/chao.tmat").unwrap();
            edit.material.albedo = [0.1, 0.2, 0.3, 1.0];
            edit.dirty = true;
        }
        j.dirty_scene = true;

        // trocar para a outra cena salva tudo antes e limpa o undo
        j.load_scene(&extra, d.path()).unwrap();
        assert!(!j.has_unsaved());
        assert_eq!(j.active_scene, extra);

        let main_saved = Cena::load(&projeto.join("cenas/main.tcena")).unwrap();
        assert!(
            main_saved.node(&marca).is_some(),
            "cena antiga salva antes da troca"
        );
        assert!(projeto.join("materiais/chao.tmat").is_file());

        // desfazer não pode gravar a cena antiga no arquivo da cena nova
        assert!(!j.undo_scene(d.path()));
        let extra_saved = Cena::load(&projeto.join(&extra)).unwrap();
        assert!(extra_saved.node(&marca).is_none());
        assert_eq!(j.active_scene, extra);
    }

    #[test]
    fn troca_nova_cena_importar_e_abrir_recusam_projeto_novo_sujo() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Jogo3D::new_starter("novo sujo");
        let original = j.cena.clone();
        let extra_path = d.path().join("cenas/extra.tcena");
        starter_cena("extra").save(&extra_path).unwrap();

        let err = j.load_scene("cenas/extra.tcena", d.path()).unwrap_err();
        assert!(err.contains("salve o projeto 3D"), "{err}");
        assert_eq!(j.cena, original);
        assert!(j.has_unsaved());

        let err = j.new_scene().unwrap_err();
        assert!(err.contains("salve o projeto 3D"), "{err}");
        assert_eq!(j.cena, original);

        let mut outro = Jogo3D::new_starter("outro");
        let outro_path = d.path().join("outro/jogo.tanima");
        outro.save_as(&outro_path).unwrap();
        let bundle = d.path().join("bundle");
        outro.export_bundle(d.path(), &bundle).unwrap();

        let err = j.import_bundle_replace(&bundle).unwrap_err();
        assert!(err.contains("salve o projeto 3D"), "{err}");
        assert_eq!(j.project.name, "novo sujo");

        let err = j.replace_project_file(&outro_path).unwrap_err();
        assert!(err.contains("salve o projeto 3D"), "{err}");
        assert_eq!(j.project.name, "novo sujo");
    }

    #[test]
    fn nova_cena_salva_mudancas_antes_de_criar() {
        let d = tempfile::tempdir().unwrap();
        let projeto = d.path().join("proj");
        let mut j = Jogo3D::new_starter("salvar antes");
        j.save_as(&projeto.join("jogo.tanima")).unwrap();
        let marca = j.add_node(NodeKind::Marker, None);
        let rel = j.new_scene().unwrap();
        assert_eq!(j.active_scene, rel);
        let saved = Cena::load(&projeto.join("cenas/main.tcena")).unwrap();
        assert!(
            saved.node(&marca).is_some(),
            "a cena anterior foi salva antes"
        );
    }

    #[test]
    fn caminhos_inseguros_sao_rejeitados_sem_panico() {
        let d = tempfile::tempdir().unwrap();
        let projeto = d.path().join("proj");
        let mut j = Jogo3D::new_starter("seguro");
        j.save_as(&projeto.join("jogo.tanima")).unwrap();

        let err = j.scene_path(d.path(), "../fora.tcena").unwrap_err();
        assert!(err.contains("caminho inválido"), "{err}");
        let err = j.scene_path(d.path(), "/abs/fora.tcena").unwrap_err();
        assert!(err.contains("caminho inválido"), "{err}");
        let err = j.load_scene("../fora.tcena", d.path()).unwrap_err();
        assert!(err.contains("caminho inválido"), "{err}");
        assert_eq!(j.active_scene, "cenas/main.tcena");

        j.materials.insert(
            "../fora.tmat".into(),
            MaterialEdit {
                material: Material::new("x", [1.0, 1.0, 1.0, 1.0]),
                dirty: true,
                missing: true,
            },
        );
        let err = j.save_material(d.path(), "../fora.tmat").unwrap_err();
        assert!(err.contains("caminho inválido"), "{err}");
        assert!(!d.path().join("fora.tmat").exists());
        j.materials.clear();

        j.cena
            .nodes
            .iter_mut()
            .find(|n| n.id == "chao")
            .unwrap()
            .material = Some("../fora.tmat".into());
        let err = j.sync_material(d.path(), "chao").unwrap_err();
        assert!(err.contains("caminho inválido"), "{err}");
        assert!(!j.materials.contains_key("../fora.tmat"));

        // campo de texto manual com caminho inseguro: erro na status, sem pânico
        let mut j2 = Jogo3D::new_starter("manual");
        j2.save_as(&projeto.join("manual.tanima")).unwrap();
        j2.cena.nodes[0].mesh = Some("/abs/fora.glb".into());
        j2.dirty_scene = true;
        j2.action_save(d.path());
        assert!(j2.status.contains("não consegui salvar"), "{}", j2.status);
        assert!(j2.status.contains("mesh"), "{}", j2.status);
        assert!(j2.has_unsaved());

        // cena ativa com escape também é barrada com "caminho inválido"
        let mut j3 = Jogo3D::new_starter("ativo");
        j3.save_as(&projeto.join("ativo.tanima")).unwrap();
        j3.active_scene = "../fora.tcena".into();
        j3.dirty_scene = true;
        let err = j3.save(d.path()).unwrap_err();
        assert!(err.contains("caminho inválido"), "{err}");
    }

    #[test]
    fn asset_fora_da_raiz_e_copiado_para_assets_sem_sobrescrever() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("proj");
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::write(root.join("assets/existente.png"), "antigo").unwrap();
        let dentro = root.join("assets/inside.png");
        std::fs::write(&dentro, "dentro").unwrap();

        let fora_dir = d.path().join("fora");
        std::fs::create_dir_all(&fora_dir).unwrap();
        let fora = fora_dir.join("novo.png");
        std::fs::write(&fora, "fora").unwrap();
        let fora2_dir = d.path().join("fora2");
        std::fs::create_dir_all(&fora2_dir).unwrap();
        let fora2 = fora2_dir.join("novo.png");
        std::fs::write(&fora2, "fora2").unwrap();
        let colisao = fora_dir.join("existente.png");
        std::fs::write(&colisao, "novo").unwrap();

        assert_eq!(
            copy_asset_into_project(&root, &dentro).unwrap(),
            "assets/inside.png"
        );
        assert_eq!(
            copy_asset_into_project(&root, &fora).unwrap(),
            "assets/novo.png"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("assets/novo.png")).unwrap(),
            "fora"
        );
        assert_eq!(
            copy_asset_into_project(&root, &fora2).unwrap(),
            "assets/novo-2.png"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("assets/novo.png")).unwrap(),
            "fora"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("assets/novo-2.png")).unwrap(),
            "fora2"
        );
        assert_eq!(
            copy_asset_into_project(&root, &colisao).unwrap(),
            "assets/existente-2.png"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("assets/existente.png")).unwrap(),
            "antigo"
        );
    }

    #[test]
    fn save_as_leva_as_demais_cenas_materiais_e_assets_e_exporta() {
        let d = tempfile::tempdir().unwrap();
        let antigo = d.path().join("antigo");
        let novo = d.path().join("novo");
        let mut j = Jogo3D::new_starter("duas cenas");
        j.save_as(&antigo.join("jogo.tanima")).unwrap();

        let textura = antigo.join("assets/grama.png");
        std::fs::create_dir_all(textura.parent().unwrap()).unwrap();
        std::fs::write(&textura, "textura-original").unwrap();
        j.cena
            .nodes
            .iter_mut()
            .find(|n| n.id == "chao")
            .unwrap()
            .material = Some("materiais/chao.tmat".into());
        j.sync_material(d.path(), "chao").unwrap();
        {
            let edit = j.materials.get_mut("materiais/chao.tmat").unwrap();
            edit.material.albedo = [0.2, 0.2, 0.2, 1.0];
            edit.material.albedo_texture = Some("assets/grama.png".into());
            edit.dirty = true;
        }
        j.dirty_scene = true;
        j.save(d.path()).unwrap();
        let extra = j.new_scene().unwrap();
        j.save(d.path()).unwrap();

        // destino já tem um asset: não pode ser sobrescrito pela cópia
        std::fs::create_dir_all(novo.join("assets")).unwrap();
        std::fs::write(novo.join("assets/grama.png"), "existente").unwrap();

        j.save_as(&novo.join("jogo.tanima")).unwrap();
        assert!(novo.join("cenas/main.tcena").is_file());
        assert!(novo.join(&extra).is_file());
        assert!(novo.join("materiais/chao.tmat").is_file());
        assert_eq!(
            std::fs::read_to_string(novo.join("assets/grama.png")).unwrap(),
            "existente",
            "copiar não sobrescreve arquivo existente"
        );
        let salvo = Project::load(&novo.join("jogo.tanima")).unwrap();
        assert_eq!(salvo.scenes.len(), 2);
        assert!(salvo.scenes.contains(&"cenas/main.tcena".to_string()));
        assert!(salvo.scenes.contains(&extra));

        let bundle = d.path().join("bundle");
        let manifest = j.export_bundle(d.path(), &bundle).unwrap();
        assert_eq!(manifest.scenes.len(), 2);
        assert!(manifest.missing.is_empty(), "{:?}", manifest.missing);
        assert!(manifest
            .materials
            .iter()
            .any(|m| m == "materiais/chao.tmat"));
        assert!(manifest.assets.iter().any(|a| a == "assets/grama.png"));
    }

    #[test]
    fn copia_do_save_as_nao_sobrescreve_arquivo_existente() {
        let d = tempfile::tempdir().unwrap();
        let old_root = d.path().join("velho");
        let new_root = d.path().join("novo");
        std::fs::create_dir_all(old_root.join("cenas")).unwrap();
        std::fs::create_dir_all(new_root.join("cenas")).unwrap();
        std::fs::write(old_root.join("cenas/x.tcena"), "antigo").unwrap();
        std::fs::write(new_root.join("cenas/x.tcena"), "novo").unwrap();
        let old_can = std::fs::canonicalize(&old_root).unwrap();
        copy_project_file(&old_can, &new_root, "assets", "cenas/x.tcena").unwrap();
        assert_eq!(
            std::fs::read_to_string(new_root.join("cenas/x.tcena")).unwrap(),
            "novo"
        );
    }

    #[test]
    fn collision_shape_tem_rotulo_para_todas_as_variantes() {
        for shape in CollisionShape::ALL {
            assert!(!collision_shape_label(shape).is_empty());
        }
        assert_eq!(
            collision_shape_label(CollisionShape::WorldBoundary),
            "limite do mundo"
        );
    }

    #[test]
    fn a_tela_do_jogo_3d_desenha_sem_janela() {
        let d = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let p = Palette::new(&Default::default());
        let mut jogo = Jogo3D::new_starter("ui");
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = techne_gui::testutil::run_ui(&ctx, input, |ui| {
            jogo.ui(ui, d.path(), p);
        });
    }

    #[test]
    fn os_widgets_flutuantes_de_cena_e_inspetor_desenham_sem_janela() {
        let d = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let p = Palette::new(&Default::default());
        let mut jogo = Jogo3D::new_starter("ui widgets");
        jogo.show_tree = true;
        jogo.show_inspector = true;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = techne_gui::testutil::run_ui(&ctx, input, |ui| {
            jogo.ui(ui, d.path(), p);
        });
    }

    #[test]
    fn material_com_caminho_inseguro_mostra_erro_na_status_sem_panico() {
        let d = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let p = Palette::new(&Default::default());
        let mut jogo = Jogo3D::new_starter("ui insegura");
        jogo.cena
            .nodes
            .iter_mut()
            .find(|n| n.id == "chao")
            .unwrap()
            .material = Some("../fora.tmat".into());
        jogo.selected = Some("chao".into());
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = techne_gui::testutil::run_ui(&ctx, input, |ui| {
            jogo.ui(ui, d.path(), p);
        });
        assert!(jogo.status.contains("caminho inválido"), "{}", jogo.status);
        assert!(!jogo.materials.contains_key("../fora.tmat"));
    }

    #[test]
    fn camadas_de_cena_tem_rotulos_e_icones_para_todos_os_kinds() {
        for kind in NodeKind::ALL {
            assert!(!kind_label(kind).is_empty());
            assert!(!kind_icon(kind).is_empty());
        }
        assert_eq!(JogoTab::from_index(0), JogoTab::Cena);
        assert_eq!(JogoTab::from_key("prévia"), Some(JogoTab::Filme));
        assert_eq!(JogoTab::from_index(2), JogoTab::Peel);
        assert_eq!(JogoTab::from_key("peel"), Some(JogoTab::Peel));
        assert_eq!(JogoTab::from_key("texturas"), Some(JogoTab::Peel));
        assert_eq!(JogoTab::Peel.key(), "peel");
        assert_eq!(JogoTab::from_index(3), JogoTab::Synth);
        assert_eq!(JogoTab::from_key("mapsynth"), Some(JogoTab::Synth));
        assert_eq!(JogoTab::from_key("synth"), Some(JogoTab::Synth));
        assert_eq!(JogoTab::from_key("superficies"), Some(JogoTab::Synth));
        assert_eq!(JogoTab::Synth.key(), "mapsynth");
    }

    #[test]
    fn godot_slug_e_pasta_unica() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(slug_arquivo("Lady of Steel — Godot"), "lady-of-steel-godot");
        assert_eq!(slug_arquivo("cidade cenário"), "cidade-cenario");
        assert_eq!(slug_arquivo("  "), "projeto");
        let p = unique_dir(d.path(), "x");
        assert_eq!(p, d.path().join("x"));
        std::fs::create_dir(&p).unwrap();
        assert_eq!(unique_dir(d.path(), "x"), d.path().join("x-2"));
        let bundle = bundle_dir_for(d.path(), "Meu Jogo");
        assert_eq!(bundle, d.path().join("meu-jogo-anima-game"));
        std::fs::create_dir(&bundle).unwrap();
        assert_eq!(
            bundle_dir_for(d.path(), "Meu Jogo"),
            d.path().join("meu-jogo-anima-game-2")
        );
    }

    #[test]
    fn peel_aplica_textura_e_salva_material_no_projeto() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut jogo = Jogo3D::new_starter("peel");
        jogo.project_path = Some(root.join("projeto.tanima"));
        jogo.selected = Some("chao".into());

        let photo_path = root.join("foto-parede.png");
        let mut photo = techne_core::peel::Bitmap::new(64, 64, [120, 80, 50, 255]);
        for y in 0..64 {
            for x in 0..64 {
                if ((x / 8) + (y / 8)) % 2 == 0 {
                    photo.set(x, y, [200, 140, 80, 255]);
                }
            }
        }
        photo.save_png(&photo_path).unwrap();

        let ctx = egui::Context::default();
        jogo.peel.open_photo(&ctx, photo_path).unwrap();
        assert_eq!(jogo.peel.texture_name, "foto-parede");
        jogo.peel.stitch = false;
        jogo.peel.relief = true;
        jogo.peel.extract();
        assert!(jogo.peel.result.is_some());

        let textures = jogo
            .peel
            .write_project_textures(root, "assets", "parede")
            .unwrap();
        assert_eq!(textures.albedo, "assets/texturas/parede.png");
        assert_eq!(
            textures.normal.as_deref(),
            Some("assets/texturas/parede_normal.png")
        );
        let msg = jogo
            .apply_peel(
                root,
                Some("chao"),
                "assets/materiais/parede.tmat",
                &textures,
                "Parede",
            )
            .unwrap();
        assert!(msg.contains("Chão") || msg.contains("chao"), "{msg}");

        let chao = jogo.cena.node("chao").unwrap();
        assert_eq!(
            chao.material.as_deref(),
            Some("assets/materiais/parede.tmat")
        );
        assert!(jogo.materials.contains_key("assets/materiais/parede.tmat"));
        assert!(jogo.dirty_scene);

        let tmat = root.join("assets/materiais/parede.tmat");
        assert!(tmat.is_file());
        let mat = Material::load(&tmat).unwrap();
        assert_eq!(mat.name, "Parede");
        assert_eq!(mat.albedo, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(
            mat.albedo_texture.as_deref(),
            Some("assets/texturas/parede.png")
        );
        assert_eq!(
            mat.normal_texture.as_deref(),
            Some("assets/texturas/parede_normal.png")
        );
        assert_eq!(
            mat.roughness_texture.as_deref(),
            Some("assets/texturas/parede_roughness.png")
        );
        assert_eq!(
            mat.ao_texture.as_deref(),
            Some("assets/texturas/parede_ao.png")
        );
        assert_eq!(
            mat.height_texture.as_deref(),
            Some("assets/texturas/parede_height.png")
        );
        for rel in [
            "assets/texturas/parede.png",
            "assets/texturas/parede_normal.png",
            "assets/texturas/parede_roughness.png",
            "assets/texturas/parede_ao.png",
            "assets/texturas/parede_height.png",
        ] {
            assert!(root.join(rel).is_file(), "faltou {rel}");
        }
    }

    #[test]
    fn a_tela_do_peel_desenha_sem_janela() {
        let d = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let p = Palette::new(&Default::default());
        let mut jogo = Jogo3D::new_starter("ui peel");
        jogo.tab = JogoTab::Peel;
        jogo.selected = Some("chao".into());
        let photo_path = d.path().join("foto.png");
        let mut photo = techne_core::peel::Bitmap::new(48, 48, [90, 90, 90, 255]);
        for x in 0..48 {
            for y in 0..48 {
                if (x + y) % 10 < 5 {
                    photo.set(x, y, [180, 140, 100, 255]);
                }
            }
        }
        photo.save_png(&photo_path).unwrap();
        jogo.peel.open_photo(&ctx, photo_path).unwrap();
        jogo.peel.relief = true;
        for view in [
            peel::PeelView::Foto,
            peel::PeelView::Textura,
            peel::PeelView::Telha,
        ] {
            jogo.peel.view = view;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                ..Default::default()
            };
            let _ = techne_gui::testutil::run_ui(&ctx, input, |ui| {
                jogo.ui(ui, d.path(), p);
            });
        }
        assert!(jogo.peel.result.is_some());
    }

    #[test]
    fn synth_aplica_textura_e_salva_material_no_projeto() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut jogo = Jogo3D::new_starter("mapsynth");
        jogo.project_path = Some(root.join("projeto.tanima"));
        jogo.selected = Some("chao".into());
        jogo.preview_dirty = false;

        let maps = techne_core::synth::grow_maps("forest_floor", 64, 7).unwrap();
        let set = techne_core::synth::save_synth_textures(root, "assets", "musgo", &maps).unwrap();
        assert_eq!(set.albedo, "assets/texturas/musgo.png");
        let textures = peel::TextureSet {
            albedo: set.albedo,
            normal: set.normal,
            roughness: set.roughness,
            ao: set.ao,
            height: set.height,
        };
        let msg = jogo
            .apply_texture_set(
                root,
                Some("chao"),
                "assets/materiais/musgo.tmat",
                &textures,
                "Musgo",
            )
            .unwrap();
        assert!(msg.contains("Chão") || msg.contains("chao"), "{msg}");
        assert!(jogo.dirty_scene);
        assert!(jogo.preview_dirty);
        let chao = jogo.cena.node("chao").unwrap();
        assert_eq!(
            chao.material.as_deref(),
            Some("assets/materiais/musgo.tmat")
        );
        let tmat = root.join("assets/materiais/musgo.tmat");
        assert!(tmat.is_file());
        let mat = Material::load(&tmat).unwrap();
        assert_eq!(mat.name, "Musgo");
        assert_eq!(mat.albedo, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(
            mat.albedo_texture.as_deref(),
            Some("assets/texturas/musgo.png")
        );
        assert_eq!(
            mat.normal_texture.as_deref(),
            Some("assets/texturas/musgo_normal.png")
        );
        assert_eq!(
            mat.roughness_texture.as_deref(),
            Some("assets/texturas/musgo_roughness.png")
        );
        assert_eq!(
            mat.ao_texture.as_deref(),
            Some("assets/texturas/musgo_ao.png")
        );
        assert_eq!(
            mat.height_texture.as_deref(),
            Some("assets/texturas/musgo_height.png")
        );
        for rel in [
            "assets/texturas/musgo.png",
            "assets/texturas/musgo_normal.png",
            "assets/texturas/musgo_roughness.png",
            "assets/texturas/musgo_ao.png",
            "assets/texturas/musgo_height.png",
        ] {
            assert!(root.join(rel).is_file(), "faltou {rel}");
        }

        // O trabalho da aba mapsynth é preservado ao trocar de projeto.
        jogo.synth.seed = 42;
        jogo.synth.texture_name = "Pedra".into();
        jogo.replace_with(Jogo3D::new_starter("outro"));
        assert_eq!(jogo.synth.seed, 42);
        assert_eq!(jogo.synth.texture_name, "Pedra");
    }

    #[test]
    fn poll_bake_abre_a_cena_assada_e_registra_no_projeto() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut jogo = Jogo3D::new_starter("bake");
        jogo.project_path = Some(root.join("projeto.tanima"));
        jogo.project.scenes = vec!["cenas/main.tcena".into()];
        std::fs::create_dir_all(root.join("cenas")).unwrap();
        Cena::new("Assada")
            .save(&root.join("cenas/ferradura_assado.tcena"))
            .unwrap();
        let (tx, rx) = mpsc::channel();
        jogo.godot_bake_rx = Some(rx);
        tx.send(Ok(godot_ponte::RelatorioAssado {
            cena: "cenas/ferradura_assado.tcena".into(),
            nome: "Assada".into(),
            nos: 3,
            ..Default::default()
        }))
        .unwrap();
        let ctx = egui::Context::default();
        jogo.poll_godot_bake(root, &ctx);
        assert_eq!(jogo.active_scene, "cenas/ferradura_assado.tcena");
        assert!(jogo
            .project
            .scenes
            .iter()
            .any(|s| s == "cenas/ferradura_assado.tcena"));
        assert!(jogo.godot_bake_rx.is_none());
        assert!(jogo.status.contains("cena assada"), "{}", jogo.status);
    }

    fn escrever_fixture_godot(base: &Path, rel: &str, texto: &str) {
        let p = base.join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(p, texto).unwrap();
    }

    #[test]
    fn ponte_godot_abre_tscn_reutiliza_projeto_e_preserva_edicao() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let godot = root.join("Godot de Origem");
        escrever_fixture_godot(
            &godot,
            "project.godot",
            "config_version=5\n\n[application]\n\nconfig/name=\"Projeto Ponte\"\nrun/main_scene=\"res://main.tscn\"\n",
        );
        escrever_fixture_godot(
            &godot,
            "main.tscn",
            "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://main.gd\" id=\"1\"]\n\n[node name=\"Main\" type=\"Node3D\"]\nscript = ExtResource(\"1\")\n",
        );
        escrever_fixture_godot(
            &godot,
            "main.gd",
            "extends Node3D\nfunc _ready():\n\tpass\n",
        );
        escrever_fixture_godot(
            &godot,
            "cenas/casa.tscn",
            "[gd_scene load_steps=2 format=3]\n\n[sub_resource type=\"BoxMesh\" id=\"BoxMesh_casa\"]\nsize = Vector3(3, 2, 4)\n\n[node name=\"Casa\" type=\"Node3D\"]\n\n[node name=\"Parede\" type=\"MeshInstance3D\" parent=\".\"]\nmesh = SubResource(\"BoxMesh_casa\")\n",
        );
        let casa = godot.join("cenas/casa.tscn");
        let main = godot.join("main.tscn");

        let mut jogo = Jogo3D::default();
        jogo.open_godot_scene(&casa, root).expect("abrir casa.tscn");
        assert_eq!(jogo.active_scene, "cenas/cenas/casa.tcena");
        assert_eq!(jogo.project.name, "Projeto Ponte");
        assert!(jogo.cena.nodes.iter().any(|n| n.name == "Casa"));
        assert!(jogo.status.contains("ponte"), "{}", jogo.status);
        let projeto_path = jogo.project_path.clone().unwrap();
        assert_eq!(
            projeto_path,
            root.join("Dev/godot/projeto-ponte/projeto.tanima")
        );
        assert_eq!(
            jogo.godot_origem.as_deref(),
            Some(std::fs::canonicalize(&godot).unwrap().as_path())
        );

        // Edita e salva no projeto importado: reabrir o mesmo .tscn reutiliza o
        // projeto e preserva o trabalho (não reimporta por cima).
        jogo.cena.nodes[0].name = "CasaEditada".into();
        jogo.dirty_scene = true;
        jogo.save(root).unwrap();
        jogo.open_godot_scene(&main, root).expect("abrir main.tscn");
        assert_eq!(jogo.active_scene, "cenas/main.tcena");
        assert_eq!(jogo.project_path.as_ref(), Some(&projeto_path));
        assert!(jogo.status.contains("shell"), "{}", jogo.status);
        assert!(jogo.pode_assar_cena_godot());

        jogo.open_godot_scene(&casa, root).expect("reabrir casa");
        assert_eq!(jogo.active_scene, "cenas/cenas/casa.tcena");
        assert_eq!(jogo.project_path.as_ref(), Some(&projeto_path));
        assert!(
            jogo.cena.nodes.iter().any(|n| n.name == "CasaEditada"),
            "a edição salva no .tcena precisa sobreviver"
        );
        assert!(!jogo.pode_assar_cena_godot());
    }

    #[test]
    fn ponte_godot_abre_tscn_isolado_e_erros_nao_panica() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let pasta = root.join("Avulsa com Ação");
        escrever_fixture_godot(
            &pasta,
            "Minha Cena.tscn",
            "[gd_scene format=3]\n\n[node name=\"Raiz\" type=\"Node3D\"]\n\n[node name=\"Caixa\" type=\"MeshInstance3D\" parent=\".\"]\n",
        );
        let tscn = pasta.join("Minha Cena.tscn");
        let mut jogo = Jogo3D::default();
        jogo.open_godot_scene(&tscn, root)
            .expect("abrir cena isolada");
        assert_eq!(jogo.active_scene, "cenas/Minha Cena.tcena");
        assert!(jogo.cena.nodes.iter().any(|n| n.name == "Raiz"));
        assert!(jogo.status.contains("isolado"), "{}", jogo.status);
        assert!(jogo
            .project_path
            .as_ref()
            .unwrap()
            .starts_with(root.join("Dev/godot")));

        let erro = jogo
            .open_godot_scene(&pasta.join("nao-existe.tscn"), root)
            .unwrap_err();
        assert!(erro.contains("não encontrada"), "{erro}");
    }

    #[test]
    fn ponte_godot_exporta_projeto_e_cena_novos_e_reabre_pelos_tscn() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut jogo = Jogo3D::new_starter("Cidade Alta — Ação");
        let projeto_path = root.join("Dev/jogo3d/meu jogo.tanima");
        jogo.save_as(&projeto_path).unwrap();
        let id = jogo.add_node(NodeKind::Marker, None);
        let nome_no = jogo.cena.node(&id).unwrap().name.clone();
        jogo.dirty_scene = true;

        let pai = root.join("Saída com Ação");
        std::fs::create_dir_all(&pai).unwrap();
        let exportado = jogo
            .exportar_godot_para_pasta(root, &pai)
            .expect("exportar projeto pela ponte");
        assert_eq!(
            exportado.file_name().and_then(|n| n.to_str()),
            Some("cidade-alta-acao-godot")
        );
        assert!(exportado.join("project.godot").is_file());
        assert!(exportado.join("main.tscn").is_file());
        assert!(!jogo.has_unsaved(), "exportar salva o projeto antes");

        // Segunda exportação no mesmo pai cria pasta nova, sem sobrescrever.
        let exportado2 = jogo.exportar_godot_para_pasta(root, &pai).unwrap();
        assert_eq!(
            exportado2.file_name().and_then(|n| n.to_str()),
            Some("cidade-alta-acao-godot-2")
        );

        // Escolher pasta dentro do projeto dá erro claro e não grava.
        let erro = jogo
            .exportar_godot_para_pasta(root, &root.join("Dev/jogo3d"))
            .unwrap_err();
        assert!(erro.contains("dentro do projeto"), "{erro}");

        // O .tscn exportado reabre pela ponte preservando nome e nó editado.
        let mut reaberto = Jogo3D::default();
        reaberto
            .open_godot_scene(&exportado.join("main.tscn"), root)
            .expect("reabrir .tscn exportado");
        assert_eq!(reaberto.project.name, "Cidade Alta — Ação");
        assert_eq!(reaberto.cena.nodes.len(), 6);
        assert!(
            reaberto.cena.nodes.iter().any(|n| n.name == nome_no),
            "nó editado antes de exportar precisa estar no .tscn"
        );

        // Exportar só a cena ativa (nova cena) gera um projeto com ela como main.
        let extra = jogo.new_scene().unwrap();
        let so_cena = jogo
            .exportar_godot_cena_para_pasta(root, &pai)
            .expect("exportar cena atual");
        assert_eq!(
            so_cena.file_name().and_then(|n| n.to_str()),
            Some("cidade-alta-acao-cena-godot")
        );
        assert_eq!(extra, "cenas/cena1.tcena");
        assert!(so_cena.join("cena1.tscn").is_file());
        assert!(!so_cena.join("main.tscn").exists());
        let pg = ProjetoGodot::analisar(
            &std::fs::read_to_string(so_cena.join("project.godot")).unwrap(),
        )
        .unwrap();
        assert_eq!(pg.cena_principal().as_deref(), Some("res://cena1.tscn"));
        let mut cena_reaberta = Jogo3D::default();
        cena_reaberta
            .open_godot_scene(&so_cena.join("cena1.tscn"), root)
            .expect("abrir cena1.tscn exportada");
        assert_eq!(cena_reaberta.active_scene, "cenas/cena1.tcena");
    }

    #[test]
    fn ponte_godot_helpers_de_shell_e_origem() {
        let d = tempfile::tempdir().unwrap();
        let godot = d.path().join("origem");
        std::fs::create_dir_all(&godot).unwrap();
        std::fs::write(godot.join("project.godot"), "config_version=5\n").unwrap();
        let mut projeto = Project::new("ponte");
        projeto.meta = serde_json::json!({
            "godot": { "origem": godot.to_string_lossy() }
        });
        assert_eq!(godot_origem_do_projeto(&projeto), Some(godot.clone()));
        projeto.meta = serde_json::json!({});
        assert_eq!(godot_origem_do_projeto(&projeto), None);

        let mut shell = Cena::new("shell");
        let mut no = Node::new("n0", "Main", NodeKind::Node3d);
        no.script = Some("scripts/main.gd".into());
        shell.nodes.push(no);
        shell.meta = serde_json::json!({
            "godot": { "path": "res://main.tscn" }
        });
        assert!(cena_e_shell_godot(&shell));
        shell.nodes[0].script = None;
        assert!(!cena_e_shell_godot(&shell));

        let erro =
            verificar_pasta_pai_fora_do_projeto(&godot, &godot.join("sub/mais")).unwrap_err();
        assert!(erro.contains("dentro do projeto"), "{erro}");
        assert!(verificar_pasta_pai_fora_do_projeto(&godot, d.path()).is_ok());
    }

    #[test]
    fn a_tela_do_synth_desenha_sem_janela() {
        let d = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let p = Palette::new(&Default::default());
        let mut jogo = Jogo3D::new_starter("ui synth");
        jogo.tab = JogoTab::Synth;
        jogo.selected = Some("chao".into());
        jogo.synth.preset = "forest_floor".into();
        jogo.synth.size = 64;
        jogo.synth.seed = 7;
        jogo.synth.start_generation(&ctx);
        let started = std::time::Instant::now();
        while jogo.synth.generating && started.elapsed() < Duration::from_secs(30) {
            jogo.synth.poll_generation();
            if jogo.synth.generating {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert!(jogo.synth.result.is_some(), "{}", jogo.synth.status);
        for view in [synth::SynthView::Textura, synth::SynthView::Telha] {
            jogo.synth.view = view;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                ..Default::default()
            };
            let _ = techne_gui::testutil::run_ui(&ctx, input, |ui| {
                jogo.ui(ui, d.path(), p);
            });
        }
        assert_eq!(jogo.tab, JogoTab::Synth);
    }
}
