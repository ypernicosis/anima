//! Physics and collision of the built-in 2d game engine.
//!
//! The runner is a fixed-axis AABB platformer: horizontal sweep first, then
//! vertical, both continuous (slab method), so a fast body stops at the wall
//! or floor instead of tunnelling through it. Solids come from the scene
//! (`chao`/`porta`/`colisao` and `plataforma` nodes); a node with a
//! [`NodeMotion`] moves along a sine and carries whoever stands on it.
//! Platforms named `plataforma`/`platform`/`oneway` are one-way: the body
//! goes up through them and lands on top. `area` nodes are triggers.

use super::{GameScene, NodeKind};
use serde::{Deserialize, Serialize};

/// Pixels per second², px/s and px/s. The demo scene is 960×540, so the
/// player falls the 54 px to the floor in a bit under half a second.
pub const GRAVITY: f32 = 1800.0;
pub const MOVE_SPEED: f32 = 300.0;
pub const JUMP_SPEED: f32 = 640.0;
pub const PLAYER_SIZE: (f32, f32) = (46.0, 64.0);

/// Gap kept between a body and the surface it rests on. Bigger than the
/// shrunken sweep tolerance, so a resting body is never "inside" the floor.
const SKIN: f32 = 0.001;
/// Tolerance subtracted from every collision box: penetration thinner than
/// this is contact noise, not a collision.
const EPS: f32 = 0.01;

/// What the keyboard (or the screenshot driver) asks for this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayInput {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
}

/// A collision rectangle of the scene at one instant. Centred, like nodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solid {
    pub id: u64,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub hw: f32,
    pub hh: f32,
    /// Only solid from above: the body passes through coming from below.
    #[serde(default)]
    pub one_way: bool,
    /// The node has a motion, so its position changes with time.
    #[serde(default)]
    pub moving: bool,
}

/// A trigger area (an `Area` node that is not the `porta`/`door` wall).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trigger {
    pub id: u64,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

fn norm_name(name: &str) -> String {
    name.to_lowercase()
        .replace('ã', "a")
        .replace('á', "a")
        .replace('ç', "c")
}

fn is_door(key: &str) -> bool {
    key == "porta" || key == "door"
}

fn is_platform_name(key: &str) -> bool {
    key.contains("plataforma") || key.contains("platform")
}

fn is_one_way_name(key: &str) -> bool {
    is_platform_name(key)
        || key.contains("oneway")
        || key.contains("one_way")
        || key.contains("atravess")
        || key.contains("through")
}

/// The collision rectangles of a scene at `time`: `chao` is a wide floor,
/// `porta` a door-sized wall, `plataforma`/`platform` a 180×24 platform and
/// every other `colisao` node its 44×44 box. A node with a motion is shifted
/// by its offset at `time`. Positions are in scene space, parents summed.
pub fn solids_at(scene: &GameScene, time: f32) -> Vec<Solid> {
    let mut out = Vec::new();
    for n in &scene.nodes {
        if !n.visible {
            continue;
        }
        let key = norm_name(&n.name);
        let (hw, hh) = match (key.as_str(), n.kind) {
            ("chao", _) | ("floor", _) => (210.0 * n.scale, 16.0 * n.scale),
            ("porta", _) | ("door", _) => (28.0 * n.scale, 48.0 * n.scale),
            _ if is_platform_name(&key) => (90.0 * n.scale, 12.0 * n.scale),
            (_, NodeKind::Collision) => (22.0 * n.scale, 22.0 * n.scale),
            _ => continue,
        };
        let (bx, by) = scene.world_pos(n.id);
        let (mx, my) = n.motion.map(|m| m.offset(time)).unwrap_or((0.0, 0.0));
        out.push(Solid {
            id: n.id,
            name: n.name.clone(),
            x: bx + mx,
            y: by + my,
            hw,
            hh,
            one_way: n.one_way || is_one_way_name(&key),
            moving: n.motion.map(|m| m.is_moving()).unwrap_or(false),
        });
    }
    out
}

/// The collision rectangles of the scene at time zero.
#[allow(dead_code)]
pub fn solids(scene: &GameScene) -> Vec<Solid> {
    solids_at(scene, 0.0)
}

/// The trigger areas of a scene: every visible `Area` node except the door.
pub fn triggers(scene: &GameScene) -> Vec<Trigger> {
    let mut out = Vec::new();
    for n in &scene.nodes {
        if !n.visible || n.kind != NodeKind::Area {
            continue;
        }
        if is_door(&norm_name(&n.name)) {
            continue;
        }
        let (x, y) = scene.world_pos(n.id);
        out.push(Trigger {
            id: n.id,
            name: n.name.clone(),
            x,
            y,
            radius: 30.0 * n.scale,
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

/// Does the circle touch the axis-aligned box? Touching counts.
pub fn circle_hits_aabb(
    cx: f32,
    cy: f32,
    r: f32,
    minx: f32,
    miny: f32,
    maxx: f32,
    maxy: f32,
) -> bool {
    let nx = cx.clamp(minx, maxx);
    let ny = cy.clamp(miny, maxy);
    let (dx, dy) = (cx - nx, cy - ny);
    dx * dx + dy * dy <= r * r
}

/// Which axis a sweep hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// The earliest collision of a swept box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepHit {
    /// Fraction of the displacement (0..=1) where contact happens.
    pub t: f32,
    pub axis: Axis,
    /// Index into the solid slice given to [`sweep_aabb`].
    pub solid: usize,
}

/// Result of moving one frame with [`move_and_collide`].
#[derive(Clone, Debug, PartialEq)]
pub struct MoveResult {
    pub pos: (f32, f32),
    pub vel: (f32, f32),
    pub on_ground: bool,
    pub ground: Option<u64>,
    pub blocked: bool,
    pub ceiling: bool,
    pub bumps: u32,
}

/// Interval of `t` where `p + d*t` is strictly inside `(lo, hi)`.
fn slab(p: f32, lo: f32, hi: f32, d: f32) -> Option<(f32, f32)> {
    if d.abs() < 1e-12 {
        if p > lo && p < hi {
            return Some((f32::NEG_INFINITY, f32::INFINITY));
        }
        return None;
    }
    let mut t1 = (lo - p) / d;
    let mut t2 = (hi - p) / d;
    if t1 > t2 {
        std::mem::swap(&mut t1, &mut t2);
    }
    Some((t1, t2))
}

/// Sweep one box against one solid. One-way solids only stop a body that is
/// falling and whose feet started at or above the platform top.
fn sweep_one(
    pos: (f32, f32),
    delta: (f32, f32),
    hw: f32,
    hh: f32,
    s: &Solid,
) -> Option<(f32, Axis)> {
    if s.one_way {
        // passing through from below or from the side
        if delta.1 <= 0.0 {
            return None;
        }
        let top = s.y - s.hh;
        if pos.1 + hh > top + EPS {
            return None;
        }
    }
    let lo_x = s.x - s.hw - hw + EPS;
    let hi_x = s.x + s.hw + hw - EPS;
    let lo_y = s.y - s.hh - hh + EPS;
    let hi_y = s.y + s.hh + hh - EPS;
    if lo_x >= hi_x || lo_y >= hi_y {
        return None;
    }
    let (tx0, tx1) = slab(pos.0, lo_x, hi_x, delta.0)?;
    let (ty0, ty1) = slab(pos.1, lo_y, hi_y, delta.1)?;
    let entry = tx0.max(ty0);
    let exit = tx1.min(ty1);
    if entry >= exit || entry > 1.0 || exit <= 0.0 {
        return None;
    }
    let axis = if tx0 > ty0 { Axis::X } else { Axis::Y };
    if s.one_way && axis != Axis::Y {
        return None;
    }
    Some((entry.max(0.0), axis))
}

/// The earliest hit of a box centred at `pos` (half extents `hw`, `hh`)
/// moving by `delta` against `solids`, or `None` when the path is free.
pub fn sweep_aabb(
    pos: (f32, f32),
    delta: (f32, f32),
    hw: f32,
    hh: f32,
    solids: &[Solid],
) -> Option<SweepHit> {
    let mut best: Option<SweepHit> = None;
    for (i, s) in solids.iter().enumerate() {
        let Some((t, axis)) = sweep_one(pos, delta, hw, hh, s) else {
            continue;
        };
        let better = match &best {
            None => true,
            Some(b) => t < b.t,
        };
        if better {
            best = Some(SweepHit { t, axis, solid: i });
        }
    }
    best
}

/// Moves a box by `vel * dt` against the solids with continuous collision.
/// Horizontal sweep first (walls), then vertical (floor/ceiling/one-way
/// platforms); each sweep stops exactly on the face, so no speed tunnels.
pub fn move_and_collide(
    mut pos: (f32, f32),
    mut vel: (f32, f32),
    hw: f32,
    hh: f32,
    solids: &[Solid],
    dt: f32,
) -> MoveResult {
    let mut res = MoveResult {
        pos,
        vel,
        on_ground: false,
        ground: None,
        blocked: false,
        ceiling: false,
        bumps: 0,
    };
    if dt <= 0.0 {
        return res;
    }
    // horizontal
    let dx = vel.0 * dt;
    if dx != 0.0 {
        match sweep_aabb(pos, (dx, 0.0), hw, hh, solids) {
            Some(hit) => {
                let s = &solids[hit.solid];
                if dx > 0.0 {
                    pos.0 = s.x - s.hw - hw - SKIN;
                } else {
                    pos.0 = s.x + s.hw + hw + SKIN;
                }
                vel.0 = 0.0;
                res.blocked = true;
                res.bumps += 1;
            }
            None => pos.0 += dx,
        }
    }
    // vertical
    let dy = vel.1 * dt;
    if dy != 0.0 {
        match sweep_aabb(pos, (0.0, dy), hw, hh, solids) {
            Some(hit) => {
                let s = &solids[hit.solid];
                if dy > 0.0 {
                    pos.1 = s.y - s.hh - hh - SKIN;
                    res.on_ground = true;
                    res.ground = Some(s.id);
                } else {
                    pos.1 = s.y + s.hh + hh + SKIN;
                    res.ceiling = true;
                }
                vel.1 = 0.0;
            }
            None => pos.1 += dy,
        }
    }
    res.pos = pos;
    res.vel = vel;
    res
}

/// Pushes a body out of any solid it overlaps (a moving platform that slid
/// into it, or a carried rider pressed against a wall). Returns the solid it
/// was placed on top of, if any.
fn depenetrate(
    pos: &mut (f32, f32),
    vel: &mut (f32, f32),
    hw: f32,
    hh: f32,
    solids: &[Solid],
) -> Option<u64> {
    let mut ground = None;
    for _ in 0..4 {
        let mut pushed = false;
        for s in solids {
            let ox = (hw + s.hw) - (pos.0 - s.x).abs();
            let oy = (hh + s.hh) - (pos.1 - s.y).abs();
            if ox <= EPS || oy <= EPS {
                continue;
            }
            if s.one_way {
                // one-way platforms never push: the body goes through them
                // from below, only the downward sweep lands on top
                continue;
            }
            if oy <= ox {
                if pos.1 < s.y {
                    pos.1 = s.y - s.hh - hh - SKIN;
                    if vel.1 > 0.0 {
                        vel.1 = 0.0;
                    }
                    ground = Some(s.id);
                } else {
                    pos.1 = s.y + s.hh + hh + SKIN;
                    if vel.1 < 0.0 {
                        vel.1 = 0.0;
                    }
                }
            } else if pos.0 < s.x {
                pos.0 = s.x - s.hw - hw - SKIN;
                if vel.0 > 0.0 {
                    vel.0 = 0.0;
                }
            } else {
                pos.0 = s.x + s.hw + hw + SKIN;
                if vel.0 < 0.0 {
                    vel.0 = 0.0;
                }
            }
            pushed = true;
        }
        if !pushed {
            break;
        }
    }
    ground
}

/// What happened in one simulated step, for the output panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepEvents {
    pub jumped: bool,
    pub landed: bool,
    pub blocked: bool,
    /// Trigger areas the player entered this step.
    pub entered: Vec<String>,
    /// Trigger areas the player left this step.
    pub exited: Vec<String>,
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
    /// Node id of the solid under the feet, when grounded.
    pub ground: Option<u64>,
    /// Names of the trigger areas the player is inside right now.
    pub areas: Vec<String>,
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
            ground: None,
            areas: Vec::new(),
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
            ground: None,
            areas: Vec::new(),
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
        self.ground = None;
        self.areas.clear();
        self.time = 0.0;
        self.steps = 0;
        self.jumps = 0;
        self.bumps = 0;
        self.message = "parado · reset".into();
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.stop();
    }

    /// One step. `dt` is clamped so a stalled window cannot teleport the
    /// world, and the sweeps guarantee no tunnelling even at high speed.
    pub fn step(&mut self, scene: &GameScene, dt: f32, input: PlayInput) -> StepEvents {
        let mut ev = StepEvents::default();
        if !self.active || self.paused {
            return ev;
        }
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return ev;
        }
        let old_time = self.time;
        self.time += dt;
        self.steps += 1;

        let (hw, hh) = (PLAYER_SIZE.0 / 2.0, PLAYER_SIZE.1 / 2.0);
        let old_solids = solids_at(scene, old_time);
        let new_solids = solids_at(scene, self.time);

        // A rider moves with the platform it stands on before its own physics.
        if self.on_ground {
            if let Some(gid) = self.ground {
                let before = old_solids.iter().find(|s| s.id == gid);
                let after = new_solids.iter().find(|s| s.id == gid);
                if let (Some(a), Some(b)) = (before, after) {
                    self.pos.0 += b.x - a.x;
                    self.pos.1 += b.y - a.y;
                }
            }
        }

        let dir = input.right as i32 as f32 - input.left as i32 as f32;
        self.vel.0 = dir * MOVE_SPEED;
        if input.jump && self.on_ground {
            self.vel.1 = -JUMP_SPEED;
            self.on_ground = false;
            self.ground = None;
            self.jumps += 1;
            ev.jumped = true;
        }
        self.vel.1 += GRAVITY * dt;

        // A rising one-way platform meets a body that was standing above it
        // (including the very first contact, before `on_ground` is set).
        if self.vel.1 >= 0.0 {
            for s in &new_solids {
                if !s.one_way || !s.moving {
                    continue;
                }
                let Some(old) = old_solids.iter().find(|o| o.id == s.id) else {
                    continue;
                };
                let old_top = old.y - old.hh;
                let new_top = s.y - s.hh;
                if new_top >= old_top - 1e-6 {
                    continue;
                }
                let feet = self.pos.1 + hh;
                let over_x =
                    self.pos.0 + hw > s.x - s.hw + EPS && self.pos.0 - hw < s.x + s.hw - EPS;
                if over_x
                    && feet <= old_top + EPS
                    && feet > new_top - EPS
                    && self.pos.1 - hh < new_top
                {
                    self.pos.1 = new_top - hh - SKIN;
                }
            }
        }

        let was_ground = self.on_ground;
        let mut res = move_and_collide(self.pos, self.vel, hw, hh, &new_solids, dt);
        // A platform can move into the body, or carry it into a wall.
        let pushed = depenetrate(&mut res.pos, &mut res.vel, hw, hh, &new_solids);
        if let Some(gid) = pushed {
            res.on_ground = true;
            if res.ground.is_none() {
                res.ground = Some(gid);
            }
        }
        self.pos = res.pos;
        self.vel = res.vel;
        self.on_ground = res.on_ground;
        self.ground = res.ground;
        if res.blocked {
            self.bumps += res.bumps.max(1);
            ev.blocked = true;
        }
        if self.on_ground && !was_ground {
            ev.landed = true;
        }

        // trigger areas: circle against the player box
        let minx = self.pos.0 - hw;
        let miny = self.pos.1 - hh;
        let maxx = self.pos.0 + hw;
        let maxy = self.pos.1 + hh;
        let mut inside = Vec::new();
        for t in triggers(scene) {
            if circle_hits_aabb(t.x, t.y, t.radius, minx, miny, maxx, maxy) {
                if !self.areas.contains(&t.name) {
                    ev.entered.push(t.name.clone());
                }
                inside.push(t.name);
            }
        }
        for a in &self.areas {
            if !inside.contains(a) {
                ev.exited.push(a.clone());
            }
        }
        self.areas = inside;

        if ev.jumped {
            self.message = format!("pulo · {:.1}s", self.time);
        } else if ev.landed {
            self.message = format!("pousou · {:.1}s", self.time);
        } else if let Some(area) = ev.entered.first() {
            self.message = format!("área {area} · {:.1}s", self.time);
        } else if let Some(area) = ev.exited.first() {
            self.message = format!("saiu de {area} · {:.1}s", self.time);
        } else if ev.blocked {
            self.message = format!("colisão · {:.1}s", self.time);
        }
        ev
    }

    /// The line the output panel shows while playing.
    pub fn state(&self) -> String {
        let chao = if self.on_ground { "no chão" } else { "no ar" };
        let areas = if self.areas.is_empty() {
            String::new()
        } else {
            format!(" · áreas {}", self.areas.join(","))
        };
        format!(
            "play · t {:.2}s · player {:.0},{:.0} · vel {:.0},{:.0} · {chao} · {} pulos · {} colisões{areas}",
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
    use crate::studios::dev::game::{GameScene, NodeKind, NodeMotion};

    fn dt() -> f32 {
        1.0 / 60.0
    }

    fn run(r: &mut Runner, s: &GameScene, seconds: f32, input: PlayInput) -> StepEvents {
        let mut all = StepEvents::default();
        for _ in 0..(seconds / dt()).round() as usize {
            let ev = r.step(s, dt(), input);
            all.jumped |= ev.jumped;
            all.landed |= ev.landed;
            all.blocked |= ev.blocked;
            all.entered.extend(ev.entered);
            all.exited.extend(ev.exited);
        }
        all
    }

    fn scene_with(extra: &[(&str, NodeKind, f32, f32)]) -> (GameScene, Vec<u64>) {
        let mut s = GameScene::demo();
        let root = s.nodes.iter().find(|n| n.name == "mundo").unwrap().id;
        // a clean stage: remove the demo door so tests place their own pieces
        let door = s.nodes.iter().find(|n| n.name == "porta").unwrap().id;
        s.remove(door);
        let mut ids = Vec::new();
        for (name, kind, x, y) in extra {
            let id = s.add(*kind, Some(root));
            let n = s.node_mut(id).unwrap();
            n.name = name.to_string();
            n.x = *x;
            n.y = *y;
            ids.push(id);
        }
        (s, ids)
    }

    #[test]
    fn a_gravidade_pousa_e_fica_estavel_sem_tremor() {
        let s = GameScene::demo();
        let mut r = Runner::start(&s);
        let ev = run(&mut r, &s, 1.0, PlayInput::default());
        assert!(ev.landed);
        assert!(r.on_ground);
        let rest = r.pos.1;
        assert!((rest - 382.0).abs() < 0.05, "pousou em {rest}");
        let ground = r.ground.expect("chão é o solo");
        assert_eq!(
            ground,
            s.nodes.iter().find(|n| n.name == "chao").unwrap().id
        );
        // resting for five more seconds: no jitter, no fall, no extra landing
        let ev = run(&mut r, &s, 5.0, PlayInput::default());
        assert!(!ev.landed, "já estava no chão");
        assert_eq!(r.pos.1, rest);
        assert_eq!(r.vel.1, 0.0);
        assert!(r.on_ground);
    }

    #[test]
    fn o_sweep_nao_atravessa_em_velocidade_alta() {
        let (s, ids) = scene_with(&[("colisao", NodeKind::Collision, 500.0, 382.0)]);
        let solids = solids_at(&s, 0.0);
        let block = solids.iter().find(|x| x.id == ids[0]).unwrap();
        let hw = PLAYER_SIZE.0 / 2.0;
        let hh = PLAYER_SIZE.1 / 2.0;
        // 30 000 px/s for 50 ms = 1500 px in one step, through a 44 px block
        let res = move_and_collide((100.0, 382.0), (30_000.0, 0.0), hw, hh, &solids, 0.05);
        assert!(res.blocked);
        assert!(
            (res.pos.0 - (block.x - block.hw - hw - SKIN)).abs() < 0.01,
            "parou em {}",
            res.pos.0
        );
        assert_eq!(res.vel.0, 0.0);
        // and the same sweep reports the hit fraction
        let hit = sweep_aabb((100.0, 382.0), (1500.0, 0.0), hw, hh, &solids).unwrap();
        assert_eq!(hit.axis, Axis::X);
        let expected = (block.x - block.hw - hw + EPS - 100.0) / 1500.0;
        assert!((hit.t - expected).abs() < 1e-3, "t = {}", hit.t);
    }

    #[test]
    fn o_player_rapido_nao_atravessa_o_teto_nem_a_porta() {
        let mut s = GameScene::demo();
        let root = s.nodes.iter().find(|n| n.name == "mundo").unwrap().id;
        let ceu = s.add(NodeKind::Collision, Some(root));
        s.node_mut(ceu).unwrap().x = 360.0;
        s.node_mut(ceu).unwrap().y = 200.0;
        let mut r = Runner::start(&s);
        run(&mut r, &s, 1.0, PlayInput::default());
        assert!(r.on_ground);
        // a launch far faster than JUMP_SPEED against the ceiling above
        r.vel.1 = -50_000.0;
        let ev = r.step(&s, dt(), PlayInput::default());
        assert!(!ev.jumped);
        assert!(!r.on_ground);
        // ceiling at y 200, half 22, player half 32 -> top of the head stops at 200+22+32
        assert!(
            (r.pos.1 - (200.0 + 22.0 + 32.0 + SKIN)).abs() < 0.01,
            "y = {}",
            r.pos.1
        );
        assert_eq!(r.vel.1, 0.0);
        assert!(r.pos.1 > 250.0, "não passou do teto");
        // and falling back to the floor never tunnels either
        let ev = run(&mut r, &s, 1.5, PlayInput::default());
        assert!(ev.landed);
        assert!((r.pos.1 - 382.0).abs() < 0.05);
    }

    #[test]
    fn a_plataforma_atravessavel_deixa_subir_e_para_em_cima() {
        // platform centred at y 330 -> top at 318, above the floor rest (414)
        let (s, ids) = scene_with(&[("plataforma", NodeKind::Collision, 360.0, 330.0)]);
        let plat = solids(&s);
        let plat_solid = plat.iter().find(|x| x.id == ids[0]).unwrap();
        assert!(plat_solid.one_way);
        assert_eq!((plat_solid.hw, plat_solid.hh), (90.0, 12.0));

        let mut r = Runner::start(&s);
        run(&mut r, &s, 1.0, PlayInput::default());
        assert!(
            (r.pos.1 - 382.0).abs() < 0.05,
            "começa no chão, embaixo da plataforma"
        );
        let jump = PlayInput {
            jump: true,
            ..Default::default()
        };
        r.step(&s, dt(), jump);
        // hold jump for the whole flight: it must pass up through and land on top
        let mut entered_platform = false;
        let mut landed = false;
        for _ in 0..120 {
            let ev = r.step(
                &s,
                dt(),
                PlayInput {
                    jump: false,
                    ..Default::default()
                },
            );
            if r.pos.1 < 318.0 - 32.0 {
                entered_platform = true;
            }
            if ev.landed {
                landed = true;
                break;
            }
        }
        assert!(entered_platform, "passou por cima da plataforma no pulo");
        assert!(landed, "pousou na plataforma");
        assert!(r.on_ground);
        assert_eq!(r.ground, Some(ids[0]));
        // top 318 - player half 32
        assert!(
            (r.pos.1 - (318.0 - 32.0 - SKIN)).abs() < 0.05,
            "y = {}",
            r.pos.1
        );
        // walking on the one-way platform is not blocked horizontally
        let x0 = r.pos.0;
        let ev = run(
            &mut r,
            &s,
            0.3,
            PlayInput {
                right: true,
                ..Default::default()
            },
        );
        assert!(!ev.blocked);
        assert!(r.pos.0 > x0 + 50.0);
        assert!(r.on_ground);
        assert_eq!(r.ground, Some(ids[0]), "continua sobre a plataforma");
    }

    #[test]
    fn a_plataforma_movel_carrega_o_player_no_eixo_x() {
        let (mut s, ids) = scene_with(&[("plataforma", NodeKind::Collision, 400.0, 330.0)]);
        s.node_mut(ids[0]).unwrap().motion = Some(NodeMotion {
            dx: 60.0,
            dy: 0.0,
            period: 2.0,
            phase: 0.0,
        });
        // player starts above the platform so it falls onto it
        let pid = player_id(&s).unwrap();
        s.node_mut(pid).unwrap().x = 400.0;
        s.node_mut(pid).unwrap().y = 250.0;
        let mut r = Runner::start(&s);
        run(&mut r, &s, 0.6, PlayInput::default());
        assert!(r.on_ground);
        assert_eq!(r.ground, Some(ids[0]));
        // the player landed off-centre while the platform was already moving,
        // so it keeps that same offset relative to the platform from then on
        let plat_x = 400.0 + 60.0 * (2.0 * std::f32::consts::PI * 0.3).sin();
        let rel = r.pos.0 - plat_x;
        assert!(rel.abs() < 90.0, "pousou sobre a plataforma (offset {rel})");
        assert!(
            (r.pos.0 - 400.0).abs() > 20.0,
            "já foi carregado: x {}",
            r.pos.0
        );
        // follow it for a full cycle: always on top, never left behind
        let mut ev = StepEvents::default();
        let mut swept = 0.0f32;
        let mut last_x = r.pos.0;
        for _ in 0..120 {
            let e = r.step(&s, dt(), PlayInput::default());
            ev.landed |= e.landed;
            let all = solids_at(&s, r.time);
            let p = all.iter().find(|x| x.id == ids[0]).unwrap();
            assert!(r.on_ground, "continua no chão em t={}", r.time);
            assert_eq!(r.ground, Some(ids[0]));
            assert!(
                (r.pos.0 - p.x - rel).abs() < 0.05,
                "x {} vs {}",
                r.pos.0,
                p.x
            );
            assert!((r.pos.1 - (p.y - p.hh - 32.0 - SKIN)).abs() < 0.05);
            swept += (r.pos.0 - last_x).abs();
            last_x = r.pos.0;
        }
        assert!(!ev.landed, "não precisa pousar de novo");
        assert!(swept > 100.0, "andou junto com a plataforma ({swept})");
    }

    #[test]
    fn a_plataforma_movel_sobe_e_desce_com_o_player_em_cima() {
        let (mut s, ids) = scene_with(&[("plataforma", NodeKind::Collision, 360.0, 380.0)]);
        // dy -40 with positive sine moves up first
        s.node_mut(ids[0]).unwrap().motion = Some(NodeMotion {
            dx: 0.0,
            dy: -40.0,
            period: 2.0,
            phase: 0.0,
        });
        // start on top of the platform: platform top = 368, player half 32
        let pid = player_id(&s).unwrap();
        s.node_mut(pid).unwrap().x = 360.0;
        s.node_mut(pid).unwrap().y = 368.0 - 32.0;
        let mut r = Runner::start(&s);
        // a few frames to settle (gravity hits the platform at t≈0)
        run(&mut r, &s, 0.05, PlayInput::default());
        assert!(r.on_ground);
        assert_eq!(r.ground, Some(ids[0]));
        let mut highest = r.pos.1;
        for _ in 0..70 {
            r.step(&s, dt(), PlayInput::default());
            let p = solids_at(&s, r.time)
                .into_iter()
                .find(|x| x.id == ids[0])
                .unwrap();
            assert!(r.on_ground, "continua grudado em t={}", r.time);
            assert!(
                (r.pos.1 - (p.y - p.hh - 32.0 - SKIN)).abs() < 0.05,
                "y {} vs {}",
                r.pos.1,
                p.y
            );
            highest = highest.min(r.pos.1);
        }
        assert!(
            highest < 368.0 - 32.0 - 30.0,
            "a plataforma levou o player para cima ({highest})"
        );
    }

    #[test]
    fn a_plataforma_movel_empurra_quem_esta_no_caminho() {
        // a SOLID moving platform ("movel", 44x44 box) rising under the player
        let (mut s, ids) = scene_with(&[("movel", NodeKind::Collision, 360.0, 420.0)]);
        s.node_mut(ids[0]).unwrap().motion = Some(NodeMotion {
            dx: 0.0,
            dy: -90.0,
            period: 2.0,
            phase: 0.0,
        });
        let solid = solids(&s).into_iter().find(|x| x.id == ids[0]).unwrap();
        assert!(!solid.one_way && solid.moving);
        assert_eq!((solid.hw, solid.hh), (22.0, 22.0));
        // the player starts in the air and lands on the rising platform
        let mut r = Runner::start(&s);
        run(&mut r, &s, 0.2, PlayInput::default());
        assert!(r.on_ground);
        assert_eq!(r.ground, Some(ids[0]));
        let y_start = r.pos.1;
        let p0 = solids_at(&s, r.time)
            .into_iter()
            .find(|x| x.id == ids[0])
            .unwrap();
        assert!((r.pos.1 - (p0.y - p0.hh - 32.0 - SKIN)).abs() < 0.05);
        // the platform keeps climbing for the next frames and pushes the player
        for _ in 0..25 {
            r.step(&s, dt(), PlayInput::default());
            assert!(r.on_ground, "continua em cima em t={}", r.time);
            assert_eq!(r.ground, Some(ids[0]));
            let p = solids_at(&s, r.time)
                .into_iter()
                .find(|x| x.id == ids[0])
                .unwrap();
            assert!(
                (r.pos.1 - (p.y - p.hh - 32.0 - SKIN)).abs() < 0.05,
                "y {} vs {}",
                r.pos.1,
                p.y
            );
        }
        assert!(
            r.pos.1 < y_start - 30.0,
            "a plataforma levantou o player: {} -> {}",
            y_start,
            r.pos.1
        );
    }

    #[test]
    fn a_area_dispara_entrada_e_saida() {
        let (s, ids) = scene_with(&[("checkpoint", NodeKind::Area, 500.0, 360.0)]);
        assert_eq!(triggers(&s).len(), 1);
        let mut r = Runner::start(&s);
        run(&mut r, &s, 1.0, PlayInput::default());
        assert!(r.areas.is_empty());
        // walk right through the checkpoint at x 500 (radius 30)
        let mut entered = Vec::new();
        let mut exited = Vec::new();
        for _ in 0..120 {
            let ev = r.step(
                &s,
                dt(),
                PlayInput {
                    right: true,
                    ..Default::default()
                },
            );
            entered.extend(ev.entered);
            exited.extend(ev.exited);
            if !exited.is_empty() {
                break;
            }
        }
        assert_eq!(entered, vec!["checkpoint".to_string()]);
        assert_eq!(exited, vec!["checkpoint".to_string()]);
        assert!(r.areas.is_empty(), "saiu da área");
        // the door node is a solid wall, never a trigger
        let (door_scene, _) = scene_with(&[("porta", NodeKind::Area, 760.0, 330.0)]);
        assert!(triggers(&door_scene).is_empty());
        let _ = ids;
    }

    #[test]
    fn a_area_que_contem_o_inicio_dispara_no_primeiro_passo() {
        let (s, _) = scene_with(&[("inicio", NodeKind::Area, 360.0, 330.0)]);
        let mut r = Runner::start(&s);
        let ev = r.step(&s, dt(), PlayInput::default());
        assert_eq!(ev.entered, vec!["inicio".to_string()]);
        assert_eq!(r.areas, vec!["inicio".to_string()]);
        assert!(r.state().contains("inicio"));
    }

    #[test]
    fn o_circulo_contra_a_caixa() {
        assert!(circle_hits_aabb(0.0, 0.0, 5.0, 3.0, 3.0, 10.0, 10.0));
        assert!(
            circle_hits_aabb(-1.0, 5.0, 2.0, 0.0, 0.0, 4.0, 4.0),
            "toca no canto"
        );
        assert!(!circle_hits_aabb(-2.5, 5.0, 2.0, 0.0, 0.0, 4.0, 4.0));
        assert!(!circle_hits_aabb(20.0, 20.0, 5.0, 0.0, 0.0, 4.0, 4.0));
        assert!(
            circle_hits_aabb(2.0, 2.0, 1.0, 0.0, 0.0, 4.0, 4.0),
            "centro dentro"
        );
    }

    #[test]
    fn a_simulacao_e_deterministica() {
        let (mut s, ids) = scene_with(&[
            ("plataforma", NodeKind::Collision, 420.0, 350.0),
            ("checkpoint", NodeKind::Area, 520.0, 360.0),
        ]);
        s.node_mut(ids[0]).unwrap().motion = Some(NodeMotion {
            dx: 50.0,
            dy: -20.0,
            period: 1.7,
            phase: 0.1,
        });
        let inputs = [
            PlayInput::default(),
            PlayInput {
                right: true,
                ..Default::default()
            },
            PlayInput {
                right: true,
                jump: true,
                ..Default::default()
            },
            PlayInput {
                left: true,
                ..Default::default()
            },
            PlayInput {
                jump: true,
                ..Default::default()
            },
        ];
        let sim = |scene: &GameScene| {
            let mut r = Runner::start(scene);
            let mut trace = Vec::new();
            for i in 0..600 {
                let input = inputs[(i / 37) % inputs.len()];
                let ev = r.step(scene, dt(), input);
                trace.push((r.pos, r.vel, r.on_ground, r.ground, r.time, ev));
            }
            (r, trace)
        };
        let (ra, ta) = sim(&s);
        let (rb, tb) = sim(&s);
        assert_eq!(ta, tb, "duas execuções com os mesmos passos são idênticas");
        assert_eq!(ra.pos, rb.pos);
        assert_eq!(ra.vel, rb.vel);
        assert_eq!(ra.time, rb.time);
        assert_eq!(ra.areas, rb.areas);
        assert!(ra.time > 9.9);
    }

    #[test]
    fn encostar_na_porta_para_o_x_e_mantem_o_chao() {
        let s = GameScene::demo();
        let mut r = Runner::start(&s);
        run(&mut r, &s, 1.0, PlayInput::default());
        let ev = run(
            &mut r,
            &s,
            3.0,
            PlayInput {
                right: true,
                ..Default::default()
            },
        );
        assert!(ev.blocked);
        assert!((r.pos.0 - 709.0).abs() < 0.05, "parou em {}", r.pos.0);
        assert_eq!(r.vel.0, 0.0);
        assert!(r.on_ground);
        assert!(r.vel.1.abs() < 1.0);
        // holding right against the door for one more second: no drift, no fall
        let y = r.pos.1;
        run(
            &mut r,
            &s,
            1.0,
            PlayInput {
                right: true,
                ..Default::default()
            },
        );
        assert!((r.pos.0 - 709.0).abs() < 0.05);
        assert_eq!(r.pos.1, y);
        assert!(r.on_ground);
    }

    #[test]
    fn a_classificacao_dos_solidos_e_das_motioes() {
        let (mut s, ids) = scene_with(&[
            ("plataforma", NodeKind::Collision, 300.0, 300.0),
            ("colisao", NodeKind::Collision, 100.0, 100.0),
            ("oneway_extra", NodeKind::Collision, 200.0, 200.0),
        ]);
        let at_zero = solids(&s);
        let plat = at_zero.iter().find(|x| x.id == ids[0]).unwrap();
        assert!(plat.one_way && !plat.moving);
        let block = at_zero.iter().find(|x| x.id == ids[1]).unwrap();
        assert!(!block.one_way && !block.moving);
        assert_eq!((block.hw, block.hh), (22.0, 22.0));
        let ow = at_zero.iter().find(|x| x.id == ids[2]).unwrap();
        assert!(ow.one_way);
        // adding the motion moves the solid at runtime
        s.node_mut(ids[1]).unwrap().motion = Some(NodeMotion {
            dx: 0.0,
            dy: 40.0,
            period: 2.0,
            phase: 0.0,
        });
        let moved = solids_at(&s, 0.5); // sin(π/2) = 1
        let block = moved.iter().find(|x| x.id == ids[1]).unwrap();
        assert!(block.moving);
        assert!((block.y - 140.0).abs() < 0.01);
        // and the time zero view does not
        assert!((solids(&s).iter().find(|x| x.id == ids[1]).unwrap().y - 100.0).abs() < 0.01);
    }

    #[test]
    fn o_dt_e_limitado_e_nao_teleporta() {
        let s = GameScene::demo();
        let mut r = Runner::start(&s);
        r.step(&s, 5.0, PlayInput::default());
        assert!((r.time - 0.05).abs() < 1e-6, "dt limitado a 50 ms");
        // jumping with the dt clamped still only gives a legal jump height
        run(&mut r, &s, 1.0, PlayInput::default());
        r.step(
            &s,
            dt(),
            PlayInput {
                jump: true,
                ..Default::default()
            },
        );
        assert!(r.vel.1 > -JUMP_SPEED);
    }
}
