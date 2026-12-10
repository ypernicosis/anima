//! The game project of the dev studio: the scene tree is the source of truth.
//!
//! A node has a kind, a parent, a transform and an optional script path. The
//! 2d workspace draws it, the inspector edits it and the code workspace opens
//! the script it points to. The file (`Dev/jogo.json`) is plain JSON.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum NodeKind {
    #[default]
    #[serde(rename = "node2d")]
    Node2D,
    #[serde(rename = "sprite")]
    Sprite,
    #[serde(rename = "label")]
    Label,
    #[serde(rename = "camera")]
    Camera,
    #[serde(rename = "light")]
    Light,
    #[serde(rename = "collision")]
    Collision,
    #[serde(rename = "area")]
    Area,
    #[serde(rename = "audio")]
    Audio,
    #[serde(rename = "script")]
    Script,
}

impl NodeKind {
    pub const ALL: [NodeKind; 9] = [
        NodeKind::Node2D,
        NodeKind::Sprite,
        NodeKind::Label,
        NodeKind::Camera,
        NodeKind::Light,
        NodeKind::Collision,
        NodeKind::Area,
        NodeKind::Audio,
        NodeKind::Script,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NodeKind::Node2D => "nó 2d",
            NodeKind::Sprite => "sprite",
            NodeKind::Label => "rótulo",
            NodeKind::Camera => "câmera",
            NodeKind::Light => "luz",
            NodeKind::Collision => "colisão",
            NodeKind::Area => "área",
            NodeKind::Audio => "áudio",
            NodeKind::Script => "script",
        }
    }

    /// The default name when a node of this kind is created.
    pub fn stem(self) -> &'static str {
        match self {
            NodeKind::Node2D => "no",
            NodeKind::Sprite => "sprite",
            NodeKind::Label => "rotulo",
            NodeKind::Camera => "camera",
            NodeKind::Light => "luz",
            NodeKind::Collision => "colisao",
            NodeKind::Area => "area",
            NodeKind::Audio => "audio",
            NodeKind::Script => "script",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            NodeKind::Node2D => crate::icons::SHAPES,
            NodeKind::Sprite => crate::icons::IMAGE,
            NodeKind::Label => crate::icons::TYPE,
            NodeKind::Camera => crate::icons::MAXIMIZE,
            NodeKind::Light => crate::icons::SUN,
            NodeKind::Collision => crate::icons::SQUARE,
            NodeKind::Area => crate::icons::CIRCLE,
            NodeKind::Audio => crate::icons::VOLUME_2,
            NodeKind::Script => crate::icons::CODE,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameNode {
    pub id: u64,
    pub name: String,
    pub kind: NodeKind,
    #[serde(default)]
    pub parent: Option<u64>,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "one")]
    pub scale: f32,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub script: Option<String>,
}

fn one() -> f32 {
    1.0
}
fn yes() -> bool {
    true
}

impl GameNode {
    pub fn new(
        id: u64,
        name: String,
        kind: NodeKind,
        parent: Option<u64>,
        x: f32,
        y: f32,
    ) -> GameNode {
        GameNode {
            id,
            name,
            kind,
            parent,
            x,
            y,
            rotation: 0.0,
            scale: 1.0,
            visible: true,
            script: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct GameScene {
    pub name: String,
    pub nodes: Vec<GameNode>,
    #[serde(default)]
    pub next_id: u64,
}

impl GameScene {
    /// The starting point of a new project: a world, a camera, a player with a
    /// script, the floor, a label and a light.
    pub fn demo() -> GameScene {
        let mut s = GameScene {
            name: "cena".into(),
            nodes: Vec::new(),
            next_id: 1,
        };
        let mundo = s.push("mundo", NodeKind::Node2D, None, 0.0, 0.0);
        s.push("camera", NodeKind::Camera, Some(mundo), 480.0, 270.0);
        let player = s.push("player", NodeKind::Sprite, Some(mundo), 360.0, 330.0);
        s.push("chao", NodeKind::Sprite, Some(mundo), 480.0, 430.0);
        s.push("hud", NodeKind::Label, Some(mundo), 120.0, 90.0);
        s.push("luz", NodeKind::Light, Some(mundo), 250.0, 170.0);
        s.push("porta", NodeKind::Area, Some(mundo), 760.0, 330.0);
        if let Some(n) = s.node_mut(player) {
            n.script = Some("Dev/jogo/scripts/player.gd".into());
        }
        s
    }

    pub fn new_scene(name: &str) -> GameScene {
        let mut s = GameScene {
            name: name.into(),
            nodes: Vec::new(),
            next_id: 1,
        };
        s.push(name, NodeKind::Node2D, None, 0.0, 0.0);
        s
    }

    /// A hand-edited file may have lost `next_id`; keep new ids unique.
    pub fn normalize(&mut self) {
        let max = self.nodes.iter().map(|n| n.id).max().unwrap_or(0);
        if self.next_id <= max {
            self.next_id = max + 1;
        }
    }

    fn push(&mut self, name: &str, kind: NodeKind, parent: Option<u64>, x: f32, y: f32) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.nodes
            .push(GameNode::new(id, name.to_string(), kind, parent, x, y));
        id
    }

    pub fn node(&self, id: u64) -> Option<&GameNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: u64) -> Option<&mut GameNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn selected_or_first(&self, sel: Option<u64>) -> Option<u64> {
        sel.filter(|id| self.node(*id).is_some())
            .or_else(|| self.nodes.first().map(|n| n.id))
    }

    /// Every node in tree order, with its depth (0 for a root).
    pub fn ordered(&self) -> Vec<(u64, usize)> {
        fn walk(
            s: &GameScene,
            parent: Option<u64>,
            depth: usize,
            seen: &mut Vec<u64>,
            out: &mut Vec<(u64, usize)>,
        ) {
            for n in &s.nodes {
                if n.parent == parent && !seen.contains(&n.id) {
                    seen.push(n.id);
                    out.push((n.id, depth));
                    walk(s, Some(n.id), depth + 1, seen, out);
                }
            }
        }
        let mut out = Vec::new();
        let mut seen = Vec::new();
        walk(self, None, 0, &mut seen, &mut out);
        // an orphan (a parent that was removed by hand) still shows up
        for n in &self.nodes {
            if !seen.contains(&n.id) {
                out.push((n.id, 0));
                seen.push(n.id);
            }
        }
        out
    }

    pub fn children(&self, parent: Option<u64>) -> Vec<u64> {
        self.nodes
            .iter()
            .filter(|n| n.parent == parent)
            .map(|n| n.id)
            .collect()
    }

    /// The node's position in scene space (parent positions summed).
    pub fn world_pos(&self, id: u64) -> (f32, f32) {
        let mut x = 0.0;
        let mut y = 0.0;
        let mut cur = self.node(id);
        let mut guard = 0;
        while let Some(n) = cur {
            x += n.x;
            y += n.y;
            guard += 1;
            if guard > 64 {
                break;
            }
            cur = n.parent.and_then(|p| self.node(p));
        }
        (x, y)
    }

    pub fn depth(&self, id: u64) -> usize {
        let mut d = 0;
        let mut cur = self.node(id).and_then(|n| n.parent);
        while let Some(id) = cur {
            d += 1;
            if d > 64 {
                break;
            }
            cur = self.node(id).and_then(|n| n.parent);
        }
        d
    }

    pub fn unique_name(&self, parent: Option<u64>, base: &str, except: Option<u64>) -> String {
        let base = base.trim();
        let base = if base.is_empty() { "no" } else { base };
        let taken = |name: &str| {
            self.nodes
                .iter()
                .any(|n| n.parent == parent && n.id != except.unwrap_or(0) && n.name == name)
        };
        if !taken(base) {
            return base.to_string();
        }
        for i in 2..1000 {
            let candidate = format!("{base} {i}");
            if !taken(&candidate) {
                return candidate;
            }
        }
        base.to_string()
    }

    /// Adds a child to `parent` (or a root when `None`) and returns its id.
    pub fn add(&mut self, kind: NodeKind, parent: Option<u64>) -> u64 {
        let parent = parent.filter(|p| self.node(*p).is_some());
        let name = self.unique_name(parent, kind.stem(), None);
        let (x, y) = parent.map(|p| self.world_pos(p)).unwrap_or((480.0, 300.0));
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let (x, y) = if parent.is_some() { (0.0, 0.0) } else { (x, y) };
        self.nodes.push(GameNode::new(id, name, kind, parent, x, y));
        id
    }

    /// Removes a node and everything under it; returns how many went away.
    pub fn remove(&mut self, id: u64) -> usize {
        let mut doomed = vec![id];
        let mut i = 0;
        while i < doomed.len() {
            let parent = doomed[i];
            for n in &self.nodes {
                if n.parent == Some(parent) && !doomed.contains(&n.id) {
                    doomed.push(n.id);
                }
            }
            i += 1;
        }
        let before = self.nodes.len();
        self.nodes.retain(|n| !doomed.contains(&n.id));
        before - self.nodes.len()
    }

    /// Duplicates a node with its whole subtree, next to the original.
    pub fn duplicate(&mut self, id: u64) -> Option<u64> {
        if self.node(id).is_none() {
            return None;
        }
        fn clone_tree(s: &mut GameScene, src: u64, parent: Option<u64>) -> u64 {
            let node = s.node(src).cloned().expect("o nó de origem existe");
            let new_id = s.next_id.max(1);
            s.next_id = new_id + 1;
            let mut copy = node;
            copy.id = new_id;
            copy.parent = parent;
            copy.name = s.unique_name(parent, &copy.name, None);
            s.nodes.push(copy);
            let kids = s.children(Some(src));
            for k in kids {
                clone_tree(s, k, Some(new_id));
            }
            new_id
        }
        Some(clone_tree(self, id, self.node(id).and_then(|n| n.parent)))
    }

    pub fn rename(&mut self, id: u64, name: &str) {
        let parent = self.node(id).and_then(|n| n.parent);
        let unique = self.unique_name(parent, name, Some(id));
        if let Some(n) = self.node_mut(id) {
            n.name = unique;
        }
    }

    pub fn script_nodes(&self) -> Vec<(u64, String)> {
        self.nodes
            .iter()
            .filter_map(|n| n.script.clone().map(|s| (n.id, s)))
            .collect()
    }

    /// Names repeated among siblings are the only structural warning the
    /// model can prove by itself.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen: Vec<(Option<u64>, String)> = Vec::new();
        for n in &self.nodes {
            if n.name.trim().is_empty() {
                out.push(format!("nó {} sem nome", n.id));
            }
            let key = (n.parent, n.name.clone());
            if seen.contains(&key) {
                out.push(format!("{} aparece duas vezes", n.name));
            } else {
                seen.push(key);
            }
            if let Some(s) = &n.script {
                if !s.ends_with(".gd") && !s.ends_with(".rs") && !s.ends_with(".js") {
                    out.push(format!("{}: script sem extensão conhecida", n.name));
                }
            }
        }
        out
    }
}

// ── o play: um runner 2d de verdade ─────────────────────────────────────

/// Pixels per second², px/s and px/s. The demo scene is 960×540, so the
/// player falls the 54 px to the floor in a bit under half a second.
pub const GRAVITY: f32 = 1800.0;
pub const MOVE_SPEED: f32 = 300.0;
pub const JUMP_SPEED: f32 = 640.0;
pub const PLAYER_SIZE: (f32, f32) = (46.0, 64.0);

/// What the keyboard (or the screenshot driver) asks for this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayInput {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
}

/// A solid rectangle the player cannot pass. Centred, like the scene nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub hw: f32,
    pub hh: f32,
}

impl Solid {
    fn overlaps(&self, px: f32, py: f32, hw: f32, hh: f32) -> bool {
        (px - hw) < (self.x + self.hw)
            && (px + hw) > (self.x - self.hw)
            && (py - hh) < (self.y + self.hh)
            && (py + hh) > (self.y - self.hh)
    }
}

/// The collision rectangles of a scene: `chao` is a wide floor, `porta` a
/// door-sized wall, and every `colisao` node its 44×44 box. Positions are in
/// scene space, parents summed, exactly as the viewport draws them.
pub fn solids(scene: &GameScene) -> Vec<Solid> {
    let mut out = Vec::new();
    for n in &scene.nodes {
        if !n.visible {
            continue;
        }
        let name = n.name.to_lowercase().replace('ã', "a").replace('á', "a");
        let (hw, hh) = match (name.as_str(), n.kind) {
            ("chao", _) | ("floor", _) | ("chão", _) => (210.0 * n.scale, 16.0 * n.scale),
            ("porta", _) | ("door", _) => (28.0 * n.scale, 48.0 * n.scale),
            (_, NodeKind::Collision) => (22.0 * n.scale, 22.0 * n.scale),
            _ => continue,
        };
        let (x, y) = scene.world_pos(n.id);
        out.push(Solid {
            name: n.name.clone(),
            x,
            y,
            hw,
            hh,
        });
    }
    out
}

/// Which node is the player: the one named `player`, else the first sprite.
pub fn player_id(scene: &GameScene) -> Option<u64> {
    scene
        .nodes
        .iter()
        .find(|n| n.name.to_lowercase() == "player")
        .or_else(|| scene.nodes.iter().find(|n| n.kind == NodeKind::Sprite))
        .map(|n| n.id)
}

/// What happened in one simulated step, for the output panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepEvents {
    pub jumped: bool,
    pub landed: bool,
    pub blocked: bool,
}

/// The play state of the game workspace. It owns the simulated position; the
/// scene (and `Dev/jogo.json`) is only the starting point, so stopping always
/// brings the player back to where the file put it.
#[derive(Clone, Debug)]
pub struct Runner {
    pub active: bool,
    pub paused: bool,
    pub pos: (f32, f32),
    pub vel: (f32, f32),
    pub start: (f32, f32),
    pub on_ground: bool,
    pub time: f32,
    pub steps: u64,
    pub jumps: u32,
    pub bumps: u32,
    pub message: String,
}

impl Default for Runner {
    fn default() -> Self {
        Runner {
            active: false,
            paused: false,
            pos: (480.0, 240.0),
            vel: (0.0, 0.0),
            start: (480.0, 240.0),
            on_ground: false,
            time: 0.0,
            steps: 0,
            jumps: 0,
            bumps: 0,
            message: String::new(),
        }
    }
}

impl Runner {
    /// Starts at the player node's world position (the scene is untouched).
    pub fn start(scene: &GameScene) -> Runner {
        let pos = player_id(scene)
            .map(|id| scene.world_pos(id))
            .unwrap_or((480.0, 240.0));
        Runner {
            active: true,
            paused: false,
            pos,
            vel: (0.0, 0.0),
            start: pos,
            on_ground: false,
            time: 0.0,
            steps: 0,
            jumps: 0,
            bumps: 0,
            message: "play · começou".into(),
        }
    }

    /// Stops and resets: the player goes back to the scene position.
    pub fn stop(&mut self) {
        self.active = false;
        self.paused = false;
        self.pos = self.start;
        self.vel = (0.0, 0.0);
        self.on_ground = false;
        self.time = 0.0;
        self.steps = 0;
        self.jumps = 0;
        self.bumps = 0;
        self.message = "parado · reset".into();
    }

    pub fn reset(&mut self) {
        self.stop();
    }

    /// One fixed-ish step. `dt` is clamped so a stalled window cannot tunnel
    /// the player through the floor.
    pub fn step(&mut self, scene: &GameScene, dt: f32, input: PlayInput) -> StepEvents {
        let mut ev = StepEvents::default();
        if !self.active || self.paused {
            return ev;
        }
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return ev;
        }
        self.time += dt;
        self.steps += 1;

        let dir = input.right as i32 as f32 - input.left as i32 as f32;
        self.vel.0 = dir * MOVE_SPEED;
        if input.jump && self.on_ground {
            self.vel.1 = -JUMP_SPEED;
            self.on_ground = false;
            self.jumps += 1;
            ev.jumped = true;
        }
        self.vel.1 += GRAVITY * dt;

        let (hw, hh) = (PLAYER_SIZE.0 / 2.0, PLAYER_SIZE.1 / 2.0);
        let solids = solids(scene);
        let was_ground = self.on_ground;

        // horizontal first: a wall stops x, the floor does not block walking
        self.pos.0 += self.vel.0 * dt;
        for s in &solids {
            if s.overlaps(self.pos.0, self.pos.1, hw, hh) {
                if self.vel.0 > 0.0 {
                    self.pos.0 = s.x - s.hw - hw;
                } else if self.vel.0 < 0.0 {
                    self.pos.0 = s.x + s.hw + hw;
                }
                self.vel.0 = 0.0;
                self.bumps += 1;
                ev.blocked = true;
            }
        }

        // then vertical: landing sets on_ground and zeroes the fall
        self.pos.1 += self.vel.1 * dt;
        self.on_ground = false;
        for s in &solids {
            if s.overlaps(self.pos.0, self.pos.1, hw, hh) {
                if self.vel.1 > 0.0 {
                    self.pos.1 = s.y - s.hh - hh;
                    self.on_ground = true;
                } else if self.vel.1 < 0.0 {
                    self.pos.1 = s.y + s.hh + hh;
                }
                self.vel.1 = 0.0;
            }
        }
        if self.on_ground && !was_ground {
            ev.landed = true;
        }
        if ev.jumped {
            self.message = format!("pulo · {:.1}s", self.time);
        } else if ev.landed {
            self.message = format!("pousou · {:.1}s", self.time);
        } else if ev.blocked {
            self.message = format!("colisão · {:.1}s", self.time);
        }
        ev
    }

    /// The line the output panel shows while playing.
    pub fn state(&self) -> String {
        let chao = if self.on_ground { "no chão" } else { "no ar" };
        format!(
            "play · t {:.2}s · player {:.0},{:.0} · vel {:.0},{:.0} · {chao} · {} pulos · {} colisões",
            self.time,
            self.pos.0,
            self.pos.1,
            self.vel.0,
            self.vel.1,
            self.jumps,
            self.bumps
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_arvore_adiciona_e_remove_com_os_filhos() {
        let mut s = GameScene::demo();
        let player = s.nodes.iter().find(|n| n.name == "player").unwrap().id;
        let child = s.add(NodeKind::Sprite, Some(player));
        assert_eq!(s.depth(child), 2);
        assert_eq!(s.children(Some(player)), vec![child]);
        let removed = s.remove(player);
        assert_eq!(removed, 2, "o player e o filho novo saem juntos");
        assert!(s.node(child).is_none());
        assert!(s.node(player).is_none());
        let root = s.nodes.iter().find(|n| n.name == "mundo").unwrap().id;
        assert_eq!(s.ordered().len(), s.nodes.len());
        assert!(s
            .ordered()
            .iter()
            .all(|(id, _)| *id != root || s.depth(*id) == 0));
    }

    #[test]
    fn o_duplicado_leva_o_subarvore_e_nao_repete_o_nome() {
        let mut s = GameScene::demo();
        let player = s.nodes.iter().find(|n| n.name == "player").unwrap().id;
        s.add(NodeKind::Label, Some(player));
        let copy = s.duplicate(player).unwrap();
        assert_ne!(copy, player);
        assert_eq!(s.children(Some(copy)).len(), 1, "o filho veio junto");
        let n = s.node(copy).unwrap();
        assert_eq!(n.parent, s.node(player).unwrap().parent);
        assert_ne!(n.name, "player");
    }

    #[test]
    fn a_posicao_do_mundo_soma_os_pais() {
        let mut s = GameScene::new_scene("mundo");
        let root = s.nodes[0].id;
        s.node_mut(root).unwrap().x = 100.0;
        s.node_mut(root).unwrap().y = 50.0;
        let child = s.add(NodeKind::Sprite, Some(root));
        s.node_mut(child).unwrap().x = 10.0;
        s.node_mut(child).unwrap().y = 20.0;
        assert_eq!(s.world_pos(child), (110.0, 70.0));
    }

    #[test]
    fn renomear_mantem_o_nome_unico_entre_irmaos() {
        let mut s = GameScene::demo();
        let root = s.nodes.iter().find(|n| n.name == "mundo").unwrap().id;
        let a = s.add(NodeKind::Sprite, Some(root));
        let b = s.add(NodeKind::Label, Some(root));
        s.rename(a, "cena");
        s.rename(b, "cena");
        assert_eq!(s.node(a).unwrap().name, "cena");
        assert_eq!(s.node(b).unwrap().name, "cena 2");
    }

    fn run(r: &mut Runner, s: &GameScene, seconds: f32, input: PlayInput) -> StepEvents {
        let dt = 1.0 / 60.0;
        let mut all = StepEvents::default();
        for _ in 0..(seconds / dt).round() as usize {
            let ev = r.step(s, dt, input);
            all.jumped |= ev.jumped;
            all.landed |= ev.landed;
            all.blocked |= ev.blocked;
        }
        all
    }

    #[test]
    fn a_gravidade_pousa_o_player_no_chao() {
        let s = GameScene::demo();
        let mut r = Runner::start(&s);
        assert_eq!(r.pos, (360.0, 330.0), "o player começa onde o nó está");
        let ev = run(&mut r, &s, 1.0, PlayInput::default());
        assert!(ev.landed, "tinha que pousar no chao");
        assert!(r.on_ground);
        assert!((r.pos.1 - 382.0).abs() < 1.0, "pousou em {}", r.pos.1);
        assert!(r.vel.1.abs() < 1.0);
        assert_eq!(r.steps, 60);
    }

    #[test]
    fn as_setas_movem_e_a_porta_bloqueia() {
        let s = GameScene::demo();
        let mut r = Runner::start(&s);
        run(&mut r, &s, 1.0, PlayInput::default()); // land first
        let start_x = r.pos.0;
        let ev = run(
            &mut r,
            &s,
            3.0,
            PlayInput {
                right: true,
                ..Default::default()
            },
        );
        assert!(r.pos.0 > start_x + 100.0, "andou para a direita");
        assert!(ev.blocked, "a porta tem que barrar");
        assert!(r.bumps > 0);
        // a porta fica em x 760, meia largura 28, player meia largura 23
        assert!((r.pos.0 - 709.0).abs() < 2.0, "parou em {}", r.pos.0);
        assert!(r.on_ground, "continuou no chão ao encostar na porta");
    }

    #[test]
    fn o_pulo_so_acontece_no_chao_e_volta() {
        let s = GameScene::demo();
        let mut r = Runner::start(&s);
        run(&mut r, &s, 1.0, PlayInput::default());
        assert!(r.on_ground);
        let jump = PlayInput {
            jump: true,
            ..Default::default()
        };
        let ev = r.step(&s, 1.0 / 60.0, jump);
        assert!(ev.jumped);
        assert!(r.vel.1 < 0.0);
        assert!(!r.on_ground);
        // holding jump in the air does not double-jump
        r.step(&s, 1.0 / 60.0, jump);
        assert_eq!(r.jumps, 1);
        let ev = run(&mut r, &s, 2.0, PlayInput::default());
        assert!(ev.landed);
        assert!(r.on_ground);
        assert!(r.vel.1.abs() < 1.0);
    }

    #[test]
    fn parar_reseta_a_posicao_do_inicio() {
        let s = GameScene::demo();
        let mut r = Runner::start(&s);
        run(
            &mut r,
            &s,
            1.5,
            PlayInput {
                right: true,
                ..Default::default()
            },
        );
        assert_ne!(r.pos, r.start);
        r.stop();
        assert!(!r.active);
        assert_eq!(r.pos, (360.0, 330.0));
        assert_eq!(r.vel, (0.0, 0.0));
        assert_eq!(r.time, 0.0);
        assert_eq!(r.jumps + r.bumps, 0);
    }

    #[test]
    fn pausar_congela_a_simulacao() {
        let s = GameScene::demo();
        let mut r = Runner::start(&s);
        run(&mut r, &s, 0.5, PlayInput::default());
        r.paused = true;
        let before = (r.pos, r.time);
        r.step(
            &s,
            1.0 / 60.0,
            PlayInput {
                right: true,
                jump: true,
                left: false,
            },
        );
        assert_eq!((r.pos, r.time), before);
        r.paused = false;
        let ev = r.step(&s, 1.0 / 60.0, PlayInput::default());
        assert!(!ev.jumped);
        assert!(r.time > before.1);
    }

    #[test]
    fn os_solidos_saem_do_chao_da_porta_e_das_colisoes() {
        let mut s = GameScene::demo();
        let nome: Vec<String> = solids(&s).into_iter().map(|x| x.name).collect();
        assert!(nome.contains(&"chao".to_string()));
        assert!(nome.contains(&"porta".to_string()));
        let root = s.nodes.iter().find(|n| n.name == "mundo").unwrap().id;
        let c = s.add(NodeKind::Collision, Some(root));
        s.node_mut(c).unwrap().x = 100.0;
        s.node_mut(c).unwrap().y = 100.0;
        assert!(solids(&s).iter().any(|x| x.name == "colisao"));
        assert_eq!(player_id(&s), s.nodes.iter().find(|n| n.name == "player").map(|n| n.id));
    }
}
