//! Mundo jogável 3D: instancia um `.tanima` + `.tcena`, resolve assets e roda
//! física determinística em passo fixo (1/60 s).
//!
//! A física é própria e simples: caixas AABB, esferas e cápsulas verticais;
//! `CharacterBody` é uma cápsula (ou caixa aproximada por cápsula) com
//! andar/correr/pular e gravidade; `StaticBody` é imóvel; `RigidBody` cai por
//! gravidade e assenta nos estáticos; `Area` é gatilho de entrada/saída.
//! `CollisionDef.trigger = true` em `StaticBody`, `RigidBody` e
//! `CollisionShape` avulso também vira volume de gatilho não sólido (eventos
//! com o id do nó); em `CharacterBody` (o controlador do jogador) é ignorado.
//! Rotações de colisor são ignoradas (tudo é alinhado aos eixos do mundo).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::cena::{BodyDef, Cena, CollisionDef, CollisionShape, NodeKind, PrimitiveDef};
use super::material::Material;
use super::math::{v3, M4, V3};
use super::mesh3d::{self, Mesh3d};
use super::project::{resolve_existing, Project};
use super::resource::{ResourceDoc, SubResource};
use super::uid::Uid;
use super::variant::Variant;

pub const FIXED_DT: f32 = 1.0 / 60.0;

/// Entrada do jogador num quadro. `yaw`/`pitch` em radianos; `yaw = 0` olha
/// para +Z. `direita` positiva anda para a direita do personagem (frente × cima).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerInput {
    pub frente: f32,
    pub direita: f32,
    pub pular: bool,
    pub yaw: f32,
    pub pitch: f32,
}

/// Câmera resolvida do mundo (nó `camera` ativo ou acompanhamento).
#[derive(Clone, Copy, Debug)]
pub struct GameCamera {
    pub eye: V3,
    pub target: V3,
    pub up: V3,
    pub fovy: f32,
    pub near: f32,
    pub far: f32,
}

impl GameCamera {
    pub fn view(&self) -> M4 {
        M4::look_at(self.eye, self.target, self.up)
    }

    pub fn projection(&self, aspect: f32) -> M4 {
        M4::perspective(self.fovy, aspect.max(1e-4), self.near, self.far)
    }

    pub fn forward(&self) -> V3 {
        (self.target - self.eye).norm()
    }
}

/// Forma de colisor, centrada em um ponto do mundo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Box { half: V3 },
    Sphere { radius: f32 },
    Capsule { radius: f32, height: f32 },
}

impl Shape {
    pub fn from_collision(col: &CollisionDef) -> Shape {
        match col.shape {
            CollisionShape::Box => {
                let s = col.box_size();
                Shape::Box {
                    half: v3(s[0].abs() * 0.5, s[1].abs() * 0.5, s[2].abs() * 0.5),
                }
            }
            CollisionShape::Sphere => Shape::Sphere {
                radius: col.radius_value().abs(),
            },
            CollisionShape::Capsule | CollisionShape::Cylinder => {
                let r = col.radius_value().abs();
                let h = match col.shape {
                    CollisionShape::Cylinder => col.height.unwrap_or(2.0).abs(),
                    _ => col.height_value().abs(),
                };
                Shape::Capsule {
                    radius: r,
                    height: h.max(2.0 * r),
                }
            }
            CollisionShape::WorldBoundary => {
                // Plano infinito do Godot: aproximação por laje fina e larga.
                Shape::Box {
                    half: v3(50.0, 0.05, 50.0),
                }
            }
            CollisionShape::ConvexPolygon
            | CollisionShape::ConcavePolygon
            | CollisionShape::Unknown => {
                // Sem os vértices no runtime: usa a caixa configurada ou 1 m³.
                let s = col.size.unwrap_or([1.0, 1.0, 1.0]);
                Shape::Box {
                    half: v3(s[0].abs() * 0.5, s[1].abs() * 0.5, s[2].abs() * 0.5),
                }
            }
        }
    }

    /// Cápsula equivalente (para desenhar ou aproximar).
    pub fn as_capsule(self) -> Shape {
        match self {
            Shape::Box { half } => {
                let r = half.x.max(half.z).max(0.01);
                Shape::Capsule {
                    radius: r,
                    height: (2.0 * half.y).max(2.0 * r),
                }
            }
            Shape::Sphere { radius } => Shape::Capsule {
                radius,
                height: 2.0 * radius,
            },
            Shape::Capsule { .. } => self,
        }
    }
}

/// Nó instanciado com transformação de mundo resolvida.
#[derive(Clone, Debug)]
pub struct NodeState {
    pub node: crate::cena::Node,
    pub world: M4,
    pub mesh: Option<usize>,
    pub material: Option<Material>,
}

/// Corpo estático do mundo (imóvel).
#[derive(Clone, Copy, Debug)]
pub struct StaticCollider {
    pub node: usize,
    pub shape: Shape,
    pub center: V3,
}

/// Área gatilho.
#[derive(Clone, Copy, Debug)]
pub struct AreaState {
    pub node: usize,
    pub shape: Shape,
    pub center: V3,
    pub inside: bool,
}

/// Corpo rígido simples movido por gravidade.
#[derive(Clone, Debug)]
pub struct RigidBodyState {
    pub node: usize,
    pub pos: V3,
    pub vel: V3,
    pub shape: Shape,
    pub mass: f32,
    pub gravity: f32,
    pub grounded: bool,
}

/// Controlador do personagem (primeiro `character_body` da cena).
#[derive(Clone, Debug)]
pub struct CharacterController {
    pub node: usize,
    /// Posição dos pés (base da cápsula).
    pub pos: V3,
    pub vel: V3,
    pub yaw: f32,
    pub radius: f32,
    /// Altura total da cápsula.
    pub height: f32,
    pub body: BodyDef,
    pub grounded: bool,
}

/// Evento de gatilho: a área `area` foi entrado/saído pelo nó `node`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerEvent {
    pub area: String,
    pub node: String,
    pub entered: bool,
}

/// Mundo jogável carregado de um projeto.
pub struct World {
    pub project: Project,
    pub cena: Cena,
    pub root: PathBuf,
    pub nodes: Vec<NodeState>,
    pub meshes: Vec<Mesh3d>,
    pub static_colliders: Vec<StaticCollider>,
    pub areas: Vec<AreaState>,
    pub rigid_bodies: Vec<RigidBodyState>,
    pub character: Option<CharacterController>,
    pub events: Vec<TriggerEvent>,
    /// Assets referenciados que não foram encontrados/decodificados (informativo).
    pub missing_assets: Vec<String>,
    pub time: f32,
    pub accumulator: f32,
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    pub gravity: f32,
}

impl World {
    /// Carrega o `.tanima`, a cena principal e os assets relativos à raiz do projeto.
    pub fn from_project(project_path: &Path) -> Result<World, String> {
        let project = Project::load(project_path)?;
        let root = project_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let scene_path = resolve_existing(&root, &project.assets_dir, &project.main_scene)
            .ok_or_else(|| format!("cena principal não encontrada: {}", project.main_scene))?;
        let cena = Cena::load(&scene_path)?;
        World::from_project_and_scene(project, cena, &root)
    }

    /// Alias de `from_project`.
    pub fn load(project_path: &Path) -> Result<World, String> {
        World::from_project(project_path)
    }

    /// Monta o mundo a partir do projeto e da cena já carregados.
    pub fn from_project_and_scene(
        mut project: Project,
        cena: Cena,
        root: &Path,
    ) -> Result<World, String> {
        cena.validate()?;
        let cena = cena.instantiate_in(root)?;
        project.normalize();
        project.validate()?;
        let root = root.to_path_buf();
        let n = cena.nodes.len();

        let mut id_index: HashMap<String, usize> = HashMap::with_capacity(n);
        for (i, node) in cena.nodes.iter().enumerate() {
            id_index.insert(node.id.clone(), i);
        }
        let parents: Vec<Option<usize>> = cena
            .nodes
            .iter()
            .map(|node| node.parent.as_ref().and_then(|p| id_index.get(p).copied()))
            .collect();
        let locals: Vec<M4> = cena
            .nodes
            .iter()
            .map(|node| node.transform.matrix())
            .collect();
        let mut memo: Vec<Option<M4>> = vec![None; n];
        let mut worlds: Vec<M4> = Vec::with_capacity(n);
        for i in 0..n {
            worlds.push(resolve_world(i, &locals, &parents, &mut memo));
        }

        // malhas e materiais referenciados
        let mut meshes: Vec<Mesh3d> = Vec::new();
        let mut mesh_cache: HashMap<String, Option<usize>> = HashMap::new();
        let mut missing_assets: Vec<String> = Vec::new();
        let mut nodes: Vec<NodeState> = Vec::with_capacity(n);
        for (i, node) in cena.nodes.iter().enumerate() {
            let mut mesh_slot = None;
            if let Some(rel) = &node.mesh {
                if let Some(cached) = mesh_cache.get(rel) {
                    mesh_slot = *cached;
                } else {
                    let loaded = if let Some(sub_id) = rel.strip_prefix("sub://") {
                        match cena.sub_resource(sub_id) {
                            Some(sr) => match mesh_from_sub_resource(sr) {
                                Ok(m) if !m.is_empty() => {
                                    let idx = meshes.len();
                                    meshes.push(m);
                                    Some(idx)
                                }
                                Ok(_) => {
                                    missing_assets.push(format!("malha vazia: {rel}"));
                                    None
                                }
                                Err(e) => {
                                    missing_assets.push(e);
                                    None
                                }
                            },
                            None => {
                                missing_assets.push(format!("SubResource não encontrado: {rel}"));
                                None
                            }
                        }
                    } else {
                        match mesh3d::load_mesh_resolved(&root, &project.assets_dir, rel) {
                            Ok(m) if !m.is_empty() => {
                                let idx = meshes.len();
                                meshes.push(m);
                                Some(idx)
                            }
                            Ok(_) => {
                                missing_assets.push(format!("malha vazia: {rel}"));
                                None
                            }
                            Err(e) => {
                                missing_assets.push(e);
                                None
                            }
                        }
                    };
                    mesh_cache.insert(rel.clone(), loaded);
                    mesh_slot = loaded;
                }
            }
            let mut material_slot = None;
            if let Some(rel) = &node.material {
                if let Some(sub_id) = rel.strip_prefix("sub://") {
                    match cena.sub_resource(sub_id) {
                        Some(sr) => match material_from_sub_resource(sr, &cena) {
                            Ok(m) => material_slot = Some(m),
                            Err(e) => missing_assets.push(e),
                        },
                        None => missing_assets.push(format!("SubResource não encontrado: {rel}")),
                    }
                } else {
                    match resolve_existing(&root, &project.assets_dir, rel) {
                        Some(path) => match Material::load(&path) {
                            Ok(m) => material_slot = Some(m),
                            Err(e) => missing_assets.push(e),
                        },
                        None => missing_assets.push(format!("material não encontrado: {rel}")),
                    }
                }
            }
            nodes.push(NodeState {
                node: node.clone(),
                world: worlds[i],
                mesh: mesh_slot,
                material: material_slot,
            });
        }

        // colisores de filhos `collision_shape` (usados quando o corpo não tem `collision`)
        let mut child_shapes: HashMap<usize, (CollisionDef, V3)> = HashMap::new();
        for (i, node) in cena.nodes.iter().enumerate() {
            let (Some(pidx), Some(col)) = (parents[i], &node.collision) else {
                continue;
            };
            if node.kind != NodeKind::CollisionShape || !cena.nodes[pidx].kind.is_body() {
                continue;
            }
            child_shapes
                .entry(pidx)
                .or_insert_with(|| (col.clone(), world_translation(&worlds[i])));
        }

        let mut static_colliders = Vec::new();
        let mut areas = Vec::new();
        let mut rigid_bodies = Vec::new();
        let mut character: Option<CharacterController> = None;

        for (i, node) in cena.nodes.iter().enumerate() {
            let node_center = world_translation(&worlds[i]);
            let (col, col_center) = match (&node.collision, child_shapes.get(&i)) {
                (Some(c), _) => (c.clone(), node_center),
                (None, Some((c, cc))) => (c.clone(), *cc),
                (None, None) => (CollisionDef::default(), node_center),
            };
            match node.kind {
                NodeKind::CharacterBody => {
                    if character.is_none() {
                        let (radius, height) = character_dims(
                            node.collision
                                .as_ref()
                                .or_else(|| child_shapes.get(&i).map(|x| &x.0)),
                        );
                        character = Some(CharacterController {
                            node: i,
                            pos: node_center,
                            vel: v3(0.0, 0.0, 0.0),
                            yaw: 0.0,
                            radius,
                            height,
                            body: node.body.clone().unwrap_or_default(),
                            grounded: false,
                        });
                    }
                }
                NodeKind::StaticBody => {
                    let shape = Shape::from_collision(&col);
                    if col.trigger {
                        // Corpo marcado como gatilho: não é sólido, só dispara eventos.
                        areas.push(AreaState {
                            node: i,
                            shape,
                            center: col_center,
                            inside: false,
                        });
                    } else {
                        static_colliders.push(StaticCollider {
                            node: i,
                            shape,
                            center: col_center,
                        });
                    }
                }
                NodeKind::RigidBody => {
                    let shape = Shape::from_collision(&col);
                    if col.trigger {
                        areas.push(AreaState {
                            node: i,
                            shape,
                            center: col_center,
                            inside: false,
                        });
                    } else {
                        let body = node.body.clone().unwrap_or_default();
                        rigid_bodies.push(RigidBodyState {
                            node: i,
                            pos: col_center,
                            vel: v3(0.0, 0.0, 0.0),
                            shape,
                            mass: body.mass,
                            gravity: body.gravity.unwrap_or(project.physics.gravity),
                            grounded: false,
                        });
                    }
                }
                NodeKind::Area => {
                    areas.push(AreaState {
                        node: i,
                        shape: Shape::from_collision(&col),
                        center: col_center,
                        inside: false,
                    });
                }
                NodeKind::CollisionShape => {
                    let parent_is_body = parents[i]
                        .map(|p| cena.nodes[p].kind.is_body())
                        .unwrap_or(false);
                    if parent_is_body {
                        continue;
                    }
                    if let Some(c) = &node.collision {
                        let shape = Shape::from_collision(c);
                        if c.trigger {
                            areas.push(AreaState {
                                node: i,
                                shape,
                                center: node_center,
                                inside: false,
                            });
                        } else {
                            static_colliders.push(StaticCollider {
                                node: i,
                                shape,
                                center: node_center,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        let mut world = World {
            project,
            cena,
            root,
            nodes,
            meshes,
            static_colliders,
            areas,
            rigid_bodies,
            character,
            events: Vec::new(),
            missing_assets,
            time: 0.0,
            accumulator: 0.0,
            camera_yaw: 0.0,
            camera_pitch: 0.2,
            gravity: 0.0,
        };
        world.gravity = world.project.physics.gravity;
        world.sync_body_nodes();
        Ok(world)
    }

    /// Atualiza a câmera de acompanhamento (ângulos do input).
    pub fn update_camera(&mut self, input: &PlayerInput) {
        self.camera_yaw = finite_angle(input.yaw, self.camera_yaw);
        self.camera_pitch = finite_angle(input.pitch, self.camera_pitch);
    }

    /// Acumula `dt` e roda passos fixos de 1/60 s (no máximo 8 por chamada).
    pub fn update(&mut self, dt: f32, input: &PlayerInput) {
        self.update_running(dt, input, false);
    }

    /// Como `update`, mas permite correr (`body.run`) quando `correr` é verdadeiro.
    pub fn update_running(&mut self, dt: f32, input: &PlayerInput, correr: bool) {
        self.update_camera(input);
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.accumulator += dt.min(0.25);
        let mut steps = 0;
        while self.accumulator >= FIXED_DT && steps < 8 {
            self.accumulator -= FIXED_DT;
            steps += 1;
            self.step_fixed_running(FIXED_DT, input, correr);
        }
        if steps == 8 && self.accumulator >= FIXED_DT {
            self.accumulator = 0.0;
        }
    }

    /// Um passo fixo de física (útil em testes determinísticos).
    pub fn step_fixed(&mut self, dt: f32, input: &PlayerInput) {
        self.step_fixed_running(dt, input, false);
    }

    /// Um passo fixo de física com corrida opcional.
    pub fn step_fixed_running(&mut self, dt: f32, input: &PlayerInput, correr: bool) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.time += dt;
        let yaw = finite_angle(input.yaw, self.camera_yaw);
        let pitch = finite_angle(input.pitch, self.camera_pitch);
        self.camera_yaw = yaw;
        self.camera_pitch = pitch;

        if let Some(mut ch) = self.character.take() {
            let up = v3(0.0, 1.0, 0.0);
            let fwd = v3(yaw.sin(), 0.0, yaw.cos());
            let right = fwd.cross(up);
            let (mut f, mut d) = (input.frente, input.direita);
            if !f.is_finite() {
                f = 0.0;
            }
            if !d.is_finite() {
                d = 0.0;
            }
            let len = (f * f + d * d).sqrt();
            if len > 1.0 {
                f /= len;
                d /= len;
            }
            let speed = if correr { ch.body.run } else { ch.body.speed };
            ch.vel.x = (fwd.x * f + right.x * d) * speed;
            ch.vel.z = (fwd.z * f + right.z * d) * speed;
            if input.pular && ch.grounded {
                ch.vel.y = ch.body.jump;
                ch.grounded = false;
            }
            let g = ch.body.gravity.unwrap_or(self.gravity);
            ch.vel.y -= g * dt;
            ch.vel.y = ch.vel.y.max(-80.0);
            ch.yaw = yaw;
            ch.pos += ch.vel * dt;
            ch.grounded = false;

            let mover = Shape::Capsule {
                radius: ch.radius,
                height: ch.height,
            };
            let mut center = ch.pos + v3(0.0, ch.height * 0.5, 0.0);
            for _ in 0..3 {
                let mut touched = false;
                for c in &self.static_colliders {
                    if let Some(normal) = resolve_mover(mover, &mut center, c.shape, c.center) {
                        touched = true;
                        apply_contact(&mut ch.vel, normal, &mut ch.grounded);
                    }
                }
                for rb in &self.rigid_bodies {
                    if let Some(normal) = resolve_mover(mover, &mut center, rb.shape, rb.pos) {
                        touched = true;
                        apply_contact(&mut ch.vel, normal, &mut ch.grounded);
                    }
                }
                if !touched {
                    break;
                }
            }
            ch.pos = center - v3(0.0, ch.height * 0.5, 0.0);
            self.character = Some(ch);
        }

        for i in 0..self.rigid_bodies.len() {
            let mut rb = self.rigid_bodies[i].clone();
            rb.vel.y -= rb.gravity * dt;
            rb.vel.y = rb.vel.y.max(-80.0);
            rb.pos += rb.vel * dt;
            rb.grounded = false;
            let mut center = rb.pos;
            for _ in 0..4 {
                let mut touched = false;
                for c in &self.static_colliders {
                    if let Some(normal) = resolve_mover(rb.shape, &mut center, c.shape, c.center) {
                        touched = true;
                        apply_contact(&mut rb.vel, normal, &mut rb.grounded);
                    }
                }
                if !touched {
                    break;
                }
            }
            rb.pos = center;
            self.rigid_bodies[i] = rb;
        }

        self.sync_body_nodes();
        self.update_triggers();
    }

    fn sync_body_nodes(&mut self) {
        if let Some(ch) = &self.character {
            let idx = ch.node;
            let (p, yaw) = (ch.pos, ch.yaw);
            let (q, scale) = {
                let local = &self.nodes[idx].node.transform;
                (
                    quat_mul(quat_y(yaw), quat_normalize(local.rotation)),
                    v3(local.scale[0], local.scale[1], local.scale[2]),
                )
            };
            self.nodes[idx].world = M4::trs(p, q, scale);
        }
        for i in 0..self.rigid_bodies.len() {
            let idx = self.rigid_bodies[i].node;
            let p = self.rigid_bodies[i].pos;
            let (q, scale) = {
                let local = &self.nodes[idx].node.transform;
                (
                    quat_normalize(local.rotation),
                    v3(local.scale[0], local.scale[1], local.scale[2]),
                )
            };
            self.nodes[idx].world = M4::trs(p, q, scale);
        }
    }

    fn update_triggers(&mut self) {
        let (char_node, center, mover) = match &self.character {
            Some(ch) => (
                ch.node,
                ch.pos + v3(0.0, ch.height * 0.5, 0.0),
                Shape::Capsule {
                    radius: ch.radius,
                    height: ch.height,
                },
            ),
            None => return,
        };
        let char_id = self.nodes[char_node].node.id.clone();
        for i in 0..self.areas.len() {
            let area = self.areas[i];
            let mut probe = center;
            let hit = resolve_mover(mover, &mut probe, area.shape, area.center).is_some();
            if hit != area.inside {
                self.areas[i].inside = hit;
                let area_id = self.nodes[area.node].node.id.clone();
                self.events.push(TriggerEvent {
                    area: area_id,
                    node: char_id.clone(),
                    entered: hit,
                });
            }
        }
    }

    /// Esvazia e devolve os eventos de gatilho acumulados.
    pub fn take_events(&mut self) -> Vec<TriggerEvent> {
        std::mem::take(&mut self.events)
    }

    /// Índice do nó pelo id.
    pub fn node_index(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|s| s.node.id == id)
    }

    pub fn node_state(&self, id: &str) -> Option<&NodeState> {
        self.nodes.iter().find(|s| s.node.id == id)
    }

    /// Posição de mundo (translação) de um nó.
    pub fn node_position(&self, id: &str) -> Option<V3> {
        self.node_state(id).map(|s| world_translation(&s.world))
    }

    /// Posição dos pés do personagem, se houver.
    pub fn character_pos(&self) -> Option<V3> {
        self.character.as_ref().map(|c| c.pos)
    }

    /// Reposiciona o personagem (zera a velocidade).
    pub fn set_character_pos(&mut self, pos: V3) {
        if let Some(ch) = &mut self.character {
            ch.pos = pos;
            ch.vel = v3(0.0, 0.0, 0.0);
            ch.grounded = false;
        }
        self.sync_body_nodes();
    }

    /// Câmera ativa: primeiro nó `camera` ativo, senão acompanhamento do personagem.
    pub fn camera(&self) -> GameCamera {
        for state in &self.nodes {
            if state.node.kind == NodeKind::Camera {
                let def = state.node.camera.clone().unwrap_or_default();
                if !def.active {
                    continue;
                }
                let eye = world_translation(&state.world);
                let fwd = state.world.dir(v3(0.0, 0.0, -1.0));
                let fwd = if fwd.len() > 1e-6 {
                    fwd.norm()
                } else {
                    v3(0.0, 0.0, -1.0)
                };
                let up = state.world.dir(v3(0.0, 1.0, 0.0));
                let up = if up.len() > 1e-6 {
                    up.norm()
                } else {
                    v3(0.0, 1.0, 0.0)
                };
                return GameCamera {
                    eye,
                    target: eye + fwd,
                    up,
                    fovy: def.fov,
                    near: def.near,
                    far: def.far,
                };
            }
        }
        let focus = self
            .character
            .as_ref()
            .map(|c| c.pos + v3(0.0, 1.4, 0.0))
            .unwrap_or_else(|| v3(0.0, 1.4, 0.0));
        let dist = 6.5f32;
        let yaw = finite_angle(self.camera_yaw, 0.0);
        let pitch = finite_angle(self.camera_pitch, 0.0).clamp(-1.3, 1.3);
        let fwd = v3(yaw.sin(), 0.0, yaw.cos());
        let eye = focus - fwd * (dist * pitch.cos()) + v3(0.0, dist * pitch.sin(), 0.0);
        GameCamera {
            eye,
            target: focus,
            up: v3(0.0, 1.0, 0.0),
            fovy: 60.0,
            near: 0.05,
            far: 500.0,
        }
    }
}

fn character_dims(col: Option<&CollisionDef>) -> (f32, f32) {
    match col {
        Some(c) => match c.shape {
            CollisionShape::Box => {
                let s = c.box_size();
                ((s[0].max(s[2]) * 0.5).max(0.01), s[1].max(0.01))
            }
            CollisionShape::Sphere => {
                let r = c.radius_value().max(0.01);
                (r, 2.0 * r)
            }
            CollisionShape::Capsule => {
                let r = c.radius_value().max(0.01);
                (r, c.height_value().max(2.0 * r))
            }
            CollisionShape::Cylinder => {
                let r = c.radius_value().max(0.01);
                let h = c.height.unwrap_or(2.0).max(2.0 * r);
                (r, h)
            }
            CollisionShape::WorldBoundary
            | CollisionShape::ConvexPolygon
            | CollisionShape::ConcavePolygon
            | CollisionShape::Unknown => (0.35, 1.8),
        },
        None => (0.35, 1.8),
    }
}

fn resolve_world(
    i: usize,
    locals: &[M4],
    parents: &[Option<usize>],
    memo: &mut [Option<M4>],
) -> M4 {
    if let Some(m) = memo[i] {
        return m;
    }
    let mut chain: Vec<usize> = Vec::new();
    let mut cur = Some(i);
    while let Some(c) = cur {
        if let Some(m) = memo[c] {
            let mut w = m;
            for &k in chain.iter().rev() {
                w = w.mul(&locals[k]);
                memo[k] = Some(w);
            }
            return memo[i].unwrap_or(w);
        }
        chain.push(c);
        cur = parents[c];
    }
    let mut w = M4::identity();
    for &k in chain.iter().rev() {
        w = w.mul(&locals[k]);
        memo[k] = Some(w);
    }
    memo[i].unwrap_or(w)
}

fn world_translation(m: &M4) -> V3 {
    v3(m.m[3], m.m[7], m.m[11])
}

/// Mantém o ângulo anterior quando o novo não é finito (NaN/inf).
fn finite_angle(next: f32, previous: f32) -> f32 {
    if next.is_finite() {
        next
    } else if previous.is_finite() {
        previous
    } else {
        0.0
    }
}

fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l > 1e-8 {
        [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn quat_y(yaw: f32) -> [f32; 4] {
    let (s, c) = (yaw * 0.5).sin_cos();
    [0.0, s, 0.0, c]
}

fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (ax, ay, az, aw) = (a[0], a[1], a[2], a[3]);
    let (bx, by, bz, bw) = (b[0], b[1], b[2], b[3]);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

fn apply_contact(vel: &mut V3, normal: V3, grounded: &mut bool) {
    let vn = vel.dot(normal);
    if vn < 0.0 {
        *vel = *vel - normal * vn;
    }
    if normal.y > 0.5 {
        *grounded = true;
        if vel.y < 0.0 {
            vel.y = 0.0;
        }
    }
}

// ── colisão ──────────────────────────────────────────────────────────────

fn clampf(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

fn capsule_half(height: f32, radius: f32) -> f32 {
    (height * 0.5 - radius).max(0.0)
}

/// Empurra `mover` (centro em `*center`) para fora de `against` (centro em
/// `against_center`). Devolve a normal do empurrão (direção em que o mover saiu).
pub fn resolve_mover(
    mover: Shape,
    center: &mut V3,
    against: Shape,
    against_center: V3,
) -> Option<V3> {
    match mover {
        Shape::Sphere { radius } => push_point_out(center, radius, against, against_center),
        Shape::Capsule { radius, height } => {
            let half = capsule_half(height, radius);
            push_capsule_out(center, radius, half, against, against_center)
        }
        Shape::Box { half } => push_box_out(center, half, against, against_center),
    }
}

/// Esfera (centro `*p`, raio `r`) contra uma forma.
fn push_point_out(p: &mut V3, r: f32, against: Shape, ac: V3) -> Option<V3> {
    match against {
        Shape::Box { half } => push_point_box(p, r, ac, half),
        Shape::Sphere { radius } => push_point_sphere(p, r, ac, radius),
        Shape::Capsule { radius, height } => {
            let half = capsule_half(height, radius);
            push_point_capsule(p, r, ac, radius, half)
        }
    }
}

fn push_point_sphere(p: &mut V3, r: f32, c: V3, sr: f32) -> Option<V3> {
    let delta = *p - c;
    let dist = delta.len();
    let overlap = r + sr - dist;
    if overlap <= 0.0 {
        return None;
    }
    let n = if dist > 1e-8 {
        delta * (1.0 / dist)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    *p += n * overlap;
    Some(n)
}

fn push_point_capsule(p: &mut V3, r: f32, c: V3, cr: f32, chalf: f32) -> Option<V3> {
    let y = clampf(p.y, c.y - chalf, c.y + chalf);
    push_point_sphere(p, r, v3(c.x, y, c.z), cr)
}

fn push_point_box(p: &mut V3, r: f32, bc: V3, half: V3) -> Option<V3> {
    let lo = bc - half;
    let hi = bc + half;
    let closest = v3(
        clampf(p.x, lo.x, hi.x),
        clampf(p.y, lo.y, hi.y),
        clampf(p.z, lo.z, hi.z),
    );
    let delta = *p - closest;
    let dist = delta.len();
    if dist > 1e-8 {
        let overlap = r - dist;
        if overlap <= 0.0 {
            return None;
        }
        let n = delta * (1.0 / dist);
        *p += n * overlap;
        return Some(n);
    }
    // centro dentro da caixa: sai pela face mais próxima (já expandida por r)
    let pen = [
        (bc.x + half.x + r - p.x, v3(1.0, 0.0, 0.0)),
        (p.x - (bc.x - half.x - r), v3(-1.0, 0.0, 0.0)),
        (bc.y + half.y + r - p.y, v3(0.0, 1.0, 0.0)),
        (p.y - (bc.y - half.y - r), v3(0.0, -1.0, 0.0)),
        (bc.z + half.z + r - p.z, v3(0.0, 0.0, 1.0)),
        (p.z - (bc.z - half.z - r), v3(0.0, 0.0, -1.0)),
    ];
    let (amount, n) = pen
        .iter()
        .copied()
        .filter(|(a, _)| *a > 0.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    *p += n * amount;
    Some(n)
}

fn push_capsule_out(p: &mut V3, r: f32, half: f32, against: Shape, ac: V3) -> Option<V3> {
    match against {
        Shape::Box { half: bh } => push_capsule_box(p, r, half, ac, bh),
        Shape::Sphere { radius } => {
            let y = clampf(ac.y, p.y - half, p.y + half);
            let axis = v3(p.x, y, p.z);
            let delta = axis - ac;
            let dist = delta.len();
            let overlap = r + radius - dist;
            if overlap <= 0.0 {
                return None;
            }
            let n = if dist > 1e-8 {
                delta * (1.0 / dist)
            } else {
                v3(0.0, 1.0, 0.0)
            };
            *p += n * overlap;
            Some(n)
        }
        Shape::Capsule {
            radius: cr,
            height: ch,
        } => {
            let chalf = capsule_half(ch, cr);
            push_capsule_capsule(p, r, half, ac, cr, chalf)
        }
    }
}

fn push_capsule_capsule(p: &mut V3, r: f32, half: f32, oc: V3, or: f32, ohalf: f32) -> Option<V3> {
    let a0 = p.y - half;
    let a1 = p.y + half;
    let b0 = oc.y - ohalf;
    let b1 = oc.y + ohalf;
    let (y1, y2) = if a1 < b0 {
        (a1, b0)
    } else if b1 < a0 {
        (a0, b1)
    } else {
        let y = (a0.max(b0) + a1.min(b1)) * 0.5;
        (y, y)
    };
    let p1 = v3(p.x, y1, p.z);
    let p2 = v3(oc.x, y2, oc.z);
    let delta = p1 - p2;
    let dist = delta.len();
    let overlap = r + or - dist;
    if overlap <= 0.0 {
        return None;
    }
    let n = if dist > 1e-8 {
        delta * (1.0 / dist)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    *p += n * overlap;
    Some(n)
}

fn push_capsule_box(p: &mut V3, r: f32, half: f32, bc: V3, bh: V3) -> Option<V3> {
    let a0 = p.y - half;
    let a1 = p.y + half;
    let b0 = bc.y - bh.y;
    let b1 = bc.y + bh.y;
    let (ys, yb) = if a1 < b0 {
        (a1, b0)
    } else if a0 > b1 {
        (a0, b1)
    } else {
        let y = (a0.max(b0) + a1.min(b1)) * 0.5;
        (y, y)
    };
    let qx = clampf(p.x, bc.x - bh.x, bc.x + bh.x);
    let qz = clampf(p.z, bc.z - bh.z, bc.z + bh.z);
    let seg = v3(p.x, ys, p.z);
    let box_pt = v3(qx, yb, qz);
    let delta = seg - box_pt;
    let dist = delta.len();
    if dist > 1e-7 {
        let overlap = r - dist;
        if overlap <= 0.0 {
            return None;
        }
        let n = delta * (1.0 / dist);
        *p += n * overlap;
        return Some(n);
    }
    // segmento dentro/tocando a caixa: sai pela face mais próxima
    let pen = [
        (bc.x + bh.x + r - p.x, v3(1.0, 0.0, 0.0)),
        (p.x - (bc.x - bh.x - r), v3(-1.0, 0.0, 0.0)),
        (b1 + half + r - p.y, v3(0.0, 1.0, 0.0)),
        (p.y - (b0 - half - r), v3(0.0, -1.0, 0.0)),
        (bc.z + bh.z + r - p.z, v3(0.0, 0.0, 1.0)),
        (p.z - (bc.z - bh.z - r), v3(0.0, 0.0, -1.0)),
    ];
    let (amount, n) = pen
        .iter()
        .copied()
        .filter(|(a, _)| *a > 0.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    *p += n * amount;
    Some(n)
}

fn push_box_out(p: &mut V3, half: V3, against: Shape, ac: V3) -> Option<V3> {
    match against {
        Shape::Box { half: bh } => push_box_box(p, half, ac, bh),
        Shape::Sphere { radius } => push_box_sphere(p, half, ac, radius),
        Shape::Capsule { radius, height } => {
            let chalf = capsule_half(height, radius);
            push_box_capsule(p, half, ac, radius, chalf)
        }
    }
}

fn push_box_box(p: &mut V3, half: V3, bc: V3, bh: V3) -> Option<V3> {
    let dx = p.x - bc.x;
    let dy = p.y - bc.y;
    let dz = p.z - bc.z;
    let ox = half.x + bh.x - dx.abs();
    let oy = half.y + bh.y - dy.abs();
    let oz = half.z + bh.z - dz.abs();
    if ox <= 0.0 || oy <= 0.0 || oz <= 0.0 {
        return None;
    }
    let (amount, n) = if ox <= oy && ox <= oz {
        (ox, v3(if dx >= 0.0 { 1.0 } else { -1.0 }, 0.0, 0.0))
    } else if oy <= oz {
        (oy, v3(0.0, if dy >= 0.0 { 1.0 } else { -1.0 }, 0.0))
    } else {
        (oz, v3(0.0, 0.0, if dz >= 0.0 { 1.0 } else { -1.0 }))
    };
    *p += n * amount;
    Some(n)
}

fn push_box_sphere(p: &mut V3, half: V3, sc: V3, sr: f32) -> Option<V3> {
    let closest = v3(
        clampf(sc.x, p.x - half.x, p.x + half.x),
        clampf(sc.y, p.y - half.y, p.y + half.y),
        clampf(sc.z, p.z - half.z, p.z + half.z),
    );
    let delta = closest - sc;
    let dist = delta.len();
    if dist > 1e-8 {
        let overlap = sr - dist;
        if overlap <= 0.0 {
            return None;
        }
        let n = delta * (1.0 / dist);
        *p += n * overlap;
        return Some(n);
    }
    push_box_from_inside(p, half, sc, sr)
}

fn push_box_from_inside(p: &mut V3, half: V3, sc: V3, extra: f32) -> Option<V3> {
    let dx = p.x - sc.x;
    let dy = p.y - sc.y;
    let dz = p.z - sc.z;
    let pen = [
        (
            half.x + extra - dx.abs(),
            v3(if dx >= 0.0 { 1.0 } else { -1.0 }, 0.0, 0.0),
        ),
        (
            half.y + extra - dy.abs(),
            v3(0.0, if dy >= 0.0 { 1.0 } else { -1.0 }, 0.0),
        ),
        (
            half.z + extra - dz.abs(),
            v3(0.0, 0.0, if dz >= 0.0 { 1.0 } else { -1.0 }),
        ),
    ];
    let (amount, n) = pen
        .iter()
        .copied()
        .filter(|(a, _)| *a > 0.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    *p += n * amount;
    Some(n)
}

fn v_vec3(v: &Variant) -> Option<[f32; 3]> {
    match v {
        Variant::Vector3(a) => Some(*a),
        Variant::Color(a) | Variant::Vector4(a) => Some([a[0], a[1], a[2]]),
        Variant::Array(items) if items.len() >= 3 => {
            Some([items[0].as_f32()?, items[1].as_f32()?, items[2].as_f32()?])
        }
        _ => None,
    }
}

fn v_vec2(v: &Variant) -> Option<[f32; 2]> {
    match v {
        Variant::Vector2(a) => Some(*a),
        Variant::Array(items) if items.len() >= 2 => Some([items[0].as_f32()?, items[1].as_f32()?]),
        _ => None,
    }
}

fn mesh_from_sub_resource(sr: &SubResource) -> Result<Mesh3d, String> {
    let tipo = sr.type_.to_ascii_lowercase();
    let color = [0.72, 0.73, 0.76, 1.0];
    let prim = match tipo.as_str() {
        "boxmesh" | "box" | "box_mesh" => {
            let size = sr
                .properties
                .get("size")
                .and_then(v_vec3)
                .unwrap_or([1.0, 1.0, 1.0]);
            PrimitiveDef::Box { size }
        }
        "spheremesh" | "sphere" | "sphere_mesh" => {
            let radius = sr
                .properties
                .get("radius")
                .and_then(Variant::as_f32)
                .unwrap_or(0.5);
            PrimitiveDef::Sphere { radius }
        }
        "capsulemesh" | "capsule" | "capsule_mesh" => {
            let radius = sr
                .properties
                .get("radius")
                .and_then(Variant::as_f32)
                .unwrap_or(0.5);
            let height = sr
                .properties
                .get("height")
                .and_then(Variant::as_f32)
                .unwrap_or(1.8);
            PrimitiveDef::Capsule { radius, height }
        }
        "planemesh" | "plane" | "plane_mesh" => {
            let size = sr
                .properties
                .get("size")
                .and_then(v_vec2)
                .unwrap_or([1.0, 1.0]);
            PrimitiveDef::Plane { size }
        }
        outro => {
            return Err(format!(
                "sub_resource \"{}\" de malha não suportado: {outro}",
                sr.id
            ))
        }
    };
    Ok(mesh3d::primitive_mesh(&prim, color))
}

fn material_from_sub_resource(sr: &SubResource, cena: &Cena) -> Result<Material, String> {
    let doc = ResourceDoc {
        uid: sr
            .uid
            .clone()
            .unwrap_or_else(|| Uid::from_seed("subresource", &sr.id)),
        type_: sr.type_.clone(),
        properties: sr.properties.clone(),
        ext_resources: cena.ext_resources.clone(),
        sub_resources: cena.sub_resources.clone(),
        ..ResourceDoc::default()
    };
    Material::from_resource_doc(&doc)
}

fn push_box_capsule(p: &mut V3, half: V3, cc: V3, cr: f32, chalf: f32) -> Option<V3> {
    // segmento da cápsula contra a caixa (mover)
    let a0 = cc.y - chalf;
    let a1 = cc.y + chalf;
    let b0 = p.y - half.y;
    let b1 = p.y + half.y;
    let (ys, yb) = if a1 < b0 {
        (a1, b0)
    } else if a0 > b1 {
        (a0, b1)
    } else {
        let y = (a0.max(b0) + a1.min(b1)) * 0.5;
        (y, y)
    };
    let qx = clampf(cc.x, p.x - half.x, p.x + half.x);
    let qz = clampf(cc.z, p.z - half.z, p.z + half.z);
    let seg = v3(cc.x, ys, cc.z);
    let box_pt = v3(qx, yb, qz);
    let delta = seg - box_pt;
    let dist = delta.len();
    if dist > 1e-7 {
        let overlap = cr - dist;
        if overlap <= 0.0 {
            return None;
        }
        // a cápsula seria empurrada por `delta/dist`; a caixa vai ao contrário
        let n = delta * (-1.0 / dist);
        *p += n * overlap;
        return Some(n);
    }
    let pen = [
        ((cc.x + cr) - (p.x - half.x), v3(1.0, 0.0, 0.0)),
        ((p.x + half.x) - (cc.x - cr), v3(-1.0, 0.0, 0.0)),
        ((cc.y + chalf + cr) - (p.y - half.y), v3(0.0, 1.0, 0.0)),
        ((p.y + half.y) - (cc.y - chalf - cr), v3(0.0, -1.0, 0.0)),
        ((cc.z + cr) - (p.z - half.z), v3(0.0, 0.0, 1.0)),
        ((p.z + half.z) - (cc.z - cr), v3(0.0, 0.0, -1.0)),
    ];
    let (amount, n) = pen
        .iter()
        .copied()
        .filter(|(a, _)| *a > 0.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    *p += n * amount;
    Some(n)
}
