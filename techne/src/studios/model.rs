//! Modelagem: the Blender-shaped half of the visual studio.
//!
//! Two modes, one object at a time, a left tool rail, a viewport, an outliner
//! and a properties stack. Object mode edits transforms and modifiers; edit
//! mode edits the BMesh cage with vertex/edge/face selection. The engine lives
//! in `techne_core::model`; this file is the hand.

use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use eframe::egui;
use egui::{Color32, RichText, Sense};
use motor::math::{v3, V3};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use techne_core::character::{self as lowpoly, HairSpec, HeadSpec};
use techne_core::lace::{self, Fabric, LaceDoc, Material as LaceMaterial, Style};
use techne_core::model::anim::Interp;
use techne_core::model::bmesh::{BMesh, Element};
use techne_core::model::gltf;
use techne_core::model::io;
use techne_core::model::materials::{LibMaterial, MaterialLibrary};
use techne_core::model::modifiers::Modifier;
use techne_core::model::render::{self, Camera, MeshView, Options};
use techne_core::model::scene::{Main, ObjectKind, ObjectMode, Primitive, Scene};
use techne_core::model::sculpt::{self, SculptBrush, SculptSettings};
use techne_core::model::uv::UvProjection;
use techne_core::model::BooleanOp;

/// Timeline frame rate and the last frame of the ruler.
pub const FPS: f32 = 24.0;
pub const LAST_FRAME: i32 = 250;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Move,
    Rotate,
    Scale,
    Extrude,
    Inset,
    LoopCut,
    Knife,
    Measure,
}

impl Tool {
    pub const ALL: [Tool; 9] = [
        Tool::Select,
        Tool::Move,
        Tool::Rotate,
        Tool::Scale,
        Tool::Extrude,
        Tool::Inset,
        Tool::LoopCut,
        Tool::Knife,
        Tool::Measure,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "selecionar",
            Tool::Move => "mover",
            Tool::Rotate => "girar",
            Tool::Scale => "escalar",
            Tool::Extrude => "extrudar",
            Tool::Inset => "inset",
            Tool::LoopCut => "corte em anel",
            Tool::Knife => "faca",
            Tool::Measure => "medir",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Tool::Select => icons::SQUARE_DASHED,
            Tool::Move => icons::MOVE,
            Tool::Rotate => icons::ROTATE_CCW,
            Tool::Scale => icons::MAXIMIZE_2,
            Tool::Extrude => icons::ARROW_UP,
            Tool::Inset => icons::SQUARE,
            Tool::LoopCut => icons::SPLIT,
            Tool::Knife => icons::SLASH,
            Tool::Measure => icons::RULER,
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Tool::Select => "Selecionar. Shift soma; clique no vazio tira a seleção",
            Tool::Move => "Mover (G). Arraste a seleção ou use X/Y/Z para prender a um eixo",
            Tool::Rotate => "Girar (R). Arraste em volta do centro; X/Y/Z escolhe o eixo",
            Tool::Scale => "Escalar (S). Arraste para longe ou perto; X/Y/Z escolhe o eixo",
            Tool::Extrude => "Extrudar (E). Arraste para cima para levantar a face",
            Tool::Inset => "Inset (I). Arraste para dentro para encolher a face",
            Tool::LoopCut => "Corte em anel (Ctrl+R). Clique numa aresta de quads",
            Tool::Knife => "Faca (K). Arraste uma linha sobre a malha: corta pelo plano da linha",
            Tool::Measure => "Medir. Clique em dois pontos da superfície para ver a distância",
        }
    }
}

/// The workspaces of the top bar. Every tab is available: layout, modelagem,
/// escultura, uv, sombreamento, animação and render (software rasterizer).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Workspace {
    Layout,
    #[default]
    Model,
    Sculpt,
    Uv,
    Shading,
    Animation,
    Render,
}

impl Workspace {
    pub const ALL: [Workspace; 7] = [
        Workspace::Layout,
        Workspace::Model,
        Workspace::Sculpt,
        Workspace::Uv,
        Workspace::Shading,
        Workspace::Animation,
        Workspace::Render,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Workspace::Layout => "layout",
            Workspace::Model => "modelagem",
            Workspace::Sculpt => "escultura",
            Workspace::Uv => "uv",
            Workspace::Shading => "sombreamento",
            Workspace::Animation => "animação",
            Workspace::Render => "render",
        }
    }

    /// Every workspace has a real screen behind it; render is the software
    /// rasterizer's still/AA preview, not a path tracer.
    pub fn available(self) -> bool {
        true
    }
}

/// How the viewport shades the surfaces.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Shade {
    /// One colour per object, with the studio light rig.
    #[default]
    Solid,
    /// Edges only.
    Wire,
    /// The material base colours per face.
    Material,
}

impl Shade {
    pub fn label(self) -> &'static str {
        match self {
            Shade::Solid => "sólido",
            Shade::Wire => "fios",
            Shade::Material => "material",
        }
    }

    pub fn next(self) -> Shade {
        match self {
            Shade::Solid => Shade::Wire,
            Shade::Wire => Shade::Material,
            Shade::Material => Shade::Solid,
        }
    }
}

/// What sits behind the rendered still. `Transparent` keeps the RGBA alpha
/// so the PNG can be composited over another image.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum RenderBackground {
    #[default]
    Dark,
    Light,
    Transparent,
}

impl RenderBackground {
    pub const ALL: [RenderBackground; 3] = [
        RenderBackground::Dark,
        RenderBackground::Light,
        RenderBackground::Transparent,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RenderBackground::Dark => "escuro",
            RenderBackground::Light => "claro",
            RenderBackground::Transparent => "transparente",
        }
    }

    pub fn rgba(self) -> [f32; 4] {
        match self {
            RenderBackground::Dark => [0.058, 0.062, 0.072, 1.0],
            RenderBackground::Light => [0.97, 0.96, 0.93, 1.0],
            RenderBackground::Transparent => [0.0, 0.0, 0.0, 0.0],
        }
    }
}

/// Settings of the render workspace's still frame. The preview is limited to
/// a small copy; the saved PNG uses these dimensions exactly with box-filtered
/// supersampling (`width × aa`, `height × aa` rasterized then reduced).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    pub aa: u8,
    pub background: RenderBackground,
}

impl Default for RenderSettings {
    fn default() -> Self {
        RenderSettings {
            width: 1920,
            height: 1080,
            aa: 2,
            background: RenderBackground::Dark,
        }
    }
}

impl RenderSettings {
    pub const PRESETS: [(u32, u32); 4] = [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)];
    pub const AA_CHOICES: [u8; 3] = [1, 2, 4];

    pub fn clamped(&self) -> RenderSettings {
        RenderSettings {
            width: self.width.clamp(1, 8192),
            height: self.height.clamp(1, 8192),
            aa: self.aa.clamp(1, 4),
            background: self.background,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Panel {
    #[default]
    Object,
    Modifier,
    Material,
    Scene,
    Render,
}

/// Where the person asked to go while the model had unsaved work. The exit
/// dialog decides between saving, discarding or staying; the intent waits in
/// `Model::pending_leave`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leave {
    Hub,
    Notes,
    Vault,
    Studio(crate::studios::Kind),
    Close,
}

/// The three answers of the exit dialog.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeaveChoice {
    Save,
    Discard,
    Cancel,
}

/// A reference picture drawn behind the viewport. The image library (and the
/// Pinterest import behind it) feeds this, so both visual modes use it.
pub struct Reference {
    pub name: String,
    pub path: PathBuf,
    pub tex: egui::TextureHandle,
    pub w: u32,
    pub h: u32,
}

enum DragKind {
    Transform {
        object: bool,
        elem: Element,
        mode: Tool,
        orig_verts: Vec<(u32, V3)>,
        orig_objs: Vec<(u32, techne_core::model::Transform)>,
        center: V3,
    },
    Extrude {
        obj: u32,
        orig: BMesh,
    },
    Inset {
        obj: u32,
        orig: BMesh,
    },
}

struct Drag {
    kind: DragKind,
    start: egui::Pos2,
    axis: Option<usize>,
    value: f32,
    /// Started by a key (G/R/S/E/I) instead of a mouse drag: the pointer
    /// follows every frame, Enter or a click confirms, Esc cancels.
    keyboard: bool,
}

/// A modal operation asked for by the keyboard, started once the viewport
/// rectangle is known.
enum Pending {
    Transform(Tool),
    Extrude,
    Inset,
}

/// A background render of the small preview frame of the render workspace.
struct PreviewJob {
    key: u64,
    w: u32,
    h: u32,
    rx: std::sync::mpsc::Receiver<Result<Vec<u8>, String>>,
}

/// A background full-resolution render + PNG write (`salvar PNG…`).
struct SaveJob {
    rx: std::sync::mpsc::Receiver<Result<String, String>>,
}

pub struct Model {
    pub scene: Scene,
    pub tool: Tool,
    pub workspace: Workspace,
    pub shade: Shade,
    pub camera: Camera,
    pub panel: Panel,
    pub prim_size: f32,
    pub bevel_width: f32,
    pub inset_amount: f32,
    pub wire: bool,
    pub show_grid: bool,
    pub show_axes: bool,
    pub show_rail: bool,
    pub show_side: bool,
    pub show_timeline: bool,
    pub snap: bool,
    /// The timeline's playhead (1-based frame at 24 fps). Scrubing or playing
    /// evaluates the objects' keyframe tracks into their transforms.
    pub frame: i32,
    pub playing: bool,
    /// Interpolation written by the next inserted key.
    pub anim_interp: Interp,
    /// The active sculpt brush and its radius/strength.
    pub sculpt: SculptSettings,
    /// The render workspace's resolution, anti-aliasing and background.
    pub render: RenderSettings,
    /// The vault's material library (`Modelos/materiais.json`).
    pub library: MaterialLibrary,
    /// Name typed in the "new library material" field.
    pub new_lib_name: String,
    /// Mirrors the palette's dark flag for the rasterizer's grid colours.
    pub dark: bool,
    pub reference: Option<Reference>,
    pub show_reference: bool,
    pub ref_opacity: f32,
    pub status: String,
    pub error: Option<String>,
    pub help: bool,
    pub name: String,
    /// The last `.tmodel` written or opened, as a vault-relative path.
    pub rel: Option<String>,
    /// The document changed since it was last saved or opened. Drives the
    /// asterisk in the title and the exit dialog; never auto-saved.
    pub dirty: bool,
    /// A leave asked for while dirty; `None` when nothing is waiting.
    pub pending_leave: Option<Leave>,
    /// The undo step of the pointer gesture in course, so a drag is one step.
    gesture: Option<String>,
    pub hover_edge: Option<usize>,
    pub character_report: Option<String>,
    /// The two points of the measure tool; the second is empty while the
    /// first is waiting.
    pub measure: Option<(V3, Option<V3>)>,
    /// The Shift+A menu's anchor.
    pub add_menu: Option<egui::Pos2>,
    view_tex: Option<(u64, egui::TextureHandle)>,
    selection_rev: u64,
    drag: Option<Drag>,
    pending: Option<Pending>,
    play_accum: f32,
    renaming: Option<u32>,
    rename_buf: String,
    rename_fresh: bool,
    /// The vault root the library was loaded from, so switching vaults reloads it.
    library_root: Option<PathBuf>,
    /// Vertex index being dragged in the UV editor.
    uv_drag: Option<u32>,
    /// Pointer position of the previous sculpt dab in the current stroke.
    sculpt_last: Option<egui::Pos2>,
    sculpt_active: bool,
    /// Knife drag in the viewport (screen-space endpoints, painted as an
    /// overlay until the button is released and the plane is cut).
    knife_start: Option<egui::Pos2>,
    knife_end: Option<egui::Pos2>,
    render_tex: Option<(u64, egui::TextureHandle)>,
    preview_job: Option<PreviewJob>,
    save_job: Option<SaveJob>,
    /// A transient success message the host turns into a toast.
    notice: Option<String>,
}

impl Default for Model {
    fn default() -> Self {
        let mut scene = Scene::default();
        let cube = scene.main.add_primitive(Primitive::Cube, 2.0);
        scene.main.select_only(cube);
        let demo = std::env::var("TECHNE_MODEL_DEMO").is_ok();
        if demo {
            scene.main.delete_object(cube);
            let torus = scene.main.add_primitive(Primitive::Torus, 2.6);
            scene
                .main
                .add_modifier(torus, Modifier::Subsurf { levels: 1 });
            scene.main.select_only(torus);
            scene.main.clear_history();
        }
        scene.edit_object = None;
        // A screenshot/dev hook: start in edit mode with one face selected.
        if matches!(
            std::env::var("TECHNE_MODEL_MODE").as_deref(),
            Ok("editar") | Ok("edit")
        ) {
            if let Some(id) = scene.main.active_object_id() {
                scene.enter_edit(id);
                if let Some(bm) = scene.edit_mesh_mut() {
                    if let Some(f) = bm.faces.get_mut(2) {
                        f.sel = true;
                    }
                }
            }
        }
        let mut model = Model {
            scene,
            tool: Tool::Select,
            workspace: Workspace::Model,
            shade: Shade::Solid,
            camera: Camera {
                distance: 7.0,
                ..Camera::default()
            },
            panel: if demo { Panel::Modifier } else { Panel::Object },
            prim_size: 2.0,
            bevel_width: 0.12,
            inset_amount: 0.2,
            wire: false,
            show_grid: true,
            show_axes: true,
            show_rail: true,
            show_side: true,
            show_timeline: true,
            snap: false,
            frame: 1,
            playing: false,
            dark: true,
            reference: None,
            show_reference: true,
            ref_opacity: 0.35,
            status: String::new(),
            error: None,
            help: false,
            name: "modelo".into(),
            rel: None,
            dirty: false,
            pending_leave: None,
            gesture: None,
            hover_edge: None,
            character_report: None,
            measure: None,
            add_menu: None,
            view_tex: None,
            selection_rev: 1,
            drag: None,
            pending: None,
            play_accum: 0.0,
            renaming: None,
            rename_buf: String::new(),
            rename_fresh: false,
            anim_interp: Interp::Linear,
            sculpt: SculptSettings::default(),
            render: RenderSettings::default(),
            library: MaterialLibrary::default(),
            new_lib_name: String::new(),
            library_root: None,
            uv_drag: None,
            sculpt_last: None,
            sculpt_active: false,
            knife_start: None,
            knife_end: None,
            render_tex: None,
            preview_job: None,
            save_job: None,
            notice: None,
        };
        // A screenshot/dev hook: show the exit dialog on the first frame.
        if std::env::var("TECHNE_MODEL_LEAVE").is_ok() {
            model.dirty = true;
            model.pending_leave = Some(Leave::Hub);
        }
        model
    }
}

impl Model {
    fn touch(&mut self, geometry: bool) {
        if geometry {
            self.scene.main.touch_geometry();
        } else {
            self.scene.main.touch_transform();
        }
        self.selection_rev += 1;
        self.view_tex = None;
    }

    fn touch_select(&mut self) {
        self.selection_rev += 1;
        self.view_tex = None;
    }

    /// A document change: one snapshot and the dirty flag. Every operation
    /// that can be undone calls this instead of `push_undo` directly, so the
    /// asterisk and the exit dialog can trust `dirty`.
    fn edit(&mut self, label: impl Into<String>) {
        self.scene.main.push_undo(label);
        self.dirty = true;
    }

    /// One snapshot per pointer gesture: the first change pushes, the rest of
    /// the drag reuses it (a slider drag is one undo step, not sixty).
    fn begin_gesture(&mut self, key: impl Into<String>, label: impl Into<String>) {
        let key = key.into();
        if self.gesture.as_deref() == Some(key.as_str()) {
            return;
        }
        self.edit(label);
        self.gesture = Some(key);
    }

    fn end_gesture(&mut self) {
        self.gesture = None;
    }

    // ── histórico unificado (ganchos para `studios::history`) ───────────

    /// O que a pilha local do `Main` conta ao histórico unificado.
    pub(crate) fn history_probe(&self) -> crate::studios::history::Probe {
        let m = &self.scene.main;
        crate::studios::history::Probe::from_parts(
            m.history_epoch(),
            m.history_pushes(),
            m.history_undone(),
            m.history_redone(),
            m.history_labels(),
        )
    }

    /// Desfaz pelo histórico unificado (o mesmo passo do botão local).
    pub(crate) fn undo_history(&mut self) -> bool {
        let ok = self.scene.main.undo();
        if ok {
            self.touch(true);
        }
        ok
    }

    /// Refaz pelo histórico unificado.
    pub(crate) fn redo_history(&mut self) -> bool {
        let ok = self.scene.main.redo();
        if ok {
            self.touch(true);
        }
        ok
    }

    /// Limpa a pilha local (botão "limpar" do histórico unificado).
    pub(crate) fn clear_undo(&mut self) {
        self.scene.main.clear_history();
        self.gesture = None;
    }

    /// Asks to leave the screen. True when it may go now; false when the exit
    /// dialog has to answer first (the model is dirty).
    pub fn request_leave(&mut self, to: Leave) -> bool {
        if !self.dirty {
            return true;
        }
        if self.pending_leave.is_none() {
            self.pending_leave = Some(to);
        }
        false
    }

    /// Applies the dialog's answer. `Ok(Some(leave))` means the screen may go;
    /// `Ok(None)` means stay (cancel); `Err` is a save failure that keeps both
    /// the work and the dialog open.
    pub fn resolve_leave(
        &mut self,
        choice: LeaveChoice,
        root: Option<&Path>,
    ) -> Result<Option<Leave>, String> {
        let Some(to) = self.pending_leave else {
            return Ok(None);
        };
        match choice {
            LeaveChoice::Cancel => {
                self.pending_leave = None;
                Ok(None)
            }
            LeaveChoice::Discard => {
                self.dirty = false;
                self.pending_leave = None;
                Ok(Some(to))
            }
            LeaveChoice::Save => {
                let Some(root) = root else {
                    return Err("sem cofre para salvar o modelo".into());
                };
                let Some(rel) = self.rel.clone() else {
                    return Err(
                        "este modelo nunca foi salvo: arquivo › salvar .tmodel antes de sair"
                            .into(),
                    );
                };
                self.save(&root.join(rel))?;
                self.pending_leave = None;
                Ok(Some(to))
            }
        }
    }

    /// Takes the pending leave after a Save As from the dialog (the write
    /// already happened, so the door may open).
    pub fn take_leave(&mut self) -> Option<Leave> {
        self.pending_leave.take()
    }

    /// Blender's "General" startup: a cube, a camera and a light, with the
    /// cube selected and the view framed on it.
    pub fn new_scene(&mut self) {
        self.scene = Scene::default();
        let cube = self
            .scene
            .main
            .add_primitive(Primitive::Cube, self.prim_size);
        let camera = self.add_camera_at(v3(3.6, -3.6, 2.6));
        let light = self.add_light_at(v3(-2.6, -2.2, 4.0));
        let _ = (camera, light);
        self.scene.main.select_only(cube);
        self.frame();
        self.scene.main.clear_history();
        self.dirty = true;
        self.pending_leave = None;
        self.status = "nova cena: cubo, câmera, luz".into();
        self.touch(false);
    }

    pub fn add_camera(&mut self) {
        let id = self.add_camera_at(v3(3.6, -3.6, 2.6));
        self.scene.main.select_only(id);
        self.dirty = true;
        self.status = "câmera adicionada".into();
        self.touch(false);
    }

    pub fn add_light(&mut self) {
        let id = self.add_light_at(v3(-2.6, -2.2, 4.0));
        self.scene.main.select_only(id);
        self.dirty = true;
        self.status = "luz adicionada".into();
        self.touch(false);
    }

    fn add_camera_at(&mut self, at: V3) -> u32 {
        let id = self.scene.main.add_empty("câmera", at);
        if let Some(o) = self.scene.main.object_mut(id) {
            o.kind = ObjectKind::Camera;
            o.color = [0.56, 0.64, 0.76];
        }
        id
    }

    fn add_light_at(&mut self, at: V3) -> u32 {
        let id = self.scene.main.add_empty("luz", at);
        if let Some(o) = self.scene.main.object_mut(id) {
            o.kind = ObjectKind::Light;
            o.color = [0.92, 0.78, 0.42];
        }
        id
    }

    pub fn set_workspace(&mut self, ws: Workspace) {
        if !ws.available() {
            self.status = format!("{}: em breve", ws.label());
            return;
        }
        self.workspace = ws;
        match ws {
            Workspace::Layout => {
                self.show_rail = true;
                self.show_side = true;
                self.shade = Shade::Solid;
                self.panel = Panel::Object;
            }
            Workspace::Model => {
                self.show_rail = true;
                self.show_side = true;
                self.shade = Shade::Solid;
                self.panel = Panel::Modifier;
            }
            Workspace::Shading => {
                self.show_rail = true;
                self.show_side = true;
                self.shade = Shade::Material;
                self.panel = Panel::Material;
            }
            Workspace::Sculpt => {
                self.show_rail = true;
                self.show_side = true;
                self.panel = Panel::Object;
                self.scene.leave_edit();
                self.status = format!(
                    "escultura · {} · arraste sobre a malha",
                    self.sculpt.brush.label()
                );
            }
            Workspace::Uv => {
                self.show_rail = true;
                self.show_side = true;
                self.panel = Panel::Object;
                self.scene.leave_edit();
                self.status = "uv · projete e arraste os vértices no quadrado".into();
            }
            Workspace::Animation => {
                self.show_rail = true;
                self.show_side = true;
                self.show_timeline = true;
                self.panel = Panel::Object;
                self.scene.leave_edit();
                self.status = "animação · posicione o playhead, transforme e insira chaves".into();
            }
            Workspace::Render => {
                self.show_rail = false;
                self.show_side = true;
                self.shade = Shade::Solid;
                self.panel = Panel::Render;
                self.scene.leave_edit();
                self.tool = Tool::Select;
                self.status = "render · configure a resolução e salve o quadro".into();
            }
        }
        self.sculpt_active = false;
        self.sculpt_last = None;
        self.uv_drag = None;
        self.knife_start = None;
        self.knife_end = None;
        self.touch(false);
    }

    /// Seconds of the current playhead frame (frame 1 = 0 s, 24 fps).
    pub fn frame_time(&self) -> f32 {
        (self.frame - 1).max(0) as f32 / FPS
    }

    /// Evaluates the scene's keyframe tracks at the playhead and writes the
    /// result into the animated objects' transforms.
    pub fn apply_frame(&mut self) {
        let t = self.frame_time();
        if self.scene.main.apply_animation(t) > 0 {
            self.touch(false);
        }
    }

    /// Inserts a key at the playhead with the active object's current
    /// transform (or replaces the key already at that time).
    pub fn key_active(&mut self) -> bool {
        let Some(id) = self.active() else {
            self.status = "selecione um objeto para inserir uma chave".into();
            return false;
        };
        if self.scene.main.object(id).is_none() {
            return false;
        }
        let t = self.frame_time();
        let interp = self.anim_interp;
        self.edit("inserir chave");
        let ok = self.scene.main.key_object(id, t, interp);
        if ok {
            self.dirty = true;
            self.status = format!(
                "chave em {:.2} s · quadro {} · {}",
                t,
                self.frame,
                interp.label()
            );
        }
        self.touch(false);
        ok
    }

    /// Removes the key at the playhead from the active object's track.
    pub fn remove_key_active(&mut self) -> bool {
        let Some(id) = self.active() else {
            return false;
        };
        let t = self.frame_time();
        if !self
            .scene
            .main
            .object(id)
            .is_some_and(|o| o.anim.key_at(t).is_some())
        {
            self.status = format!("nenhuma chave em {:.2} s", t);
            return false;
        }
        self.edit("remover chave");
        let ok = self.scene.main.remove_key(id, t);
        if ok {
            self.dirty = true;
            self.status = format!("chave removida de {:.2} s", t);
        }
        self.touch(false);
        ok
    }

    /// Clears every key of the active object.
    pub fn clear_animation_active(&mut self) -> bool {
        let Some(id) = self.active() else {
            return false;
        };
        if !self
            .scene
            .main
            .object(id)
            .is_some_and(|o| !o.anim.is_empty())
        {
            return false;
        }
        self.edit("limpar animação");
        let ok = self.scene.main.clear_animation(id);
        if ok {
            self.dirty = true;
            self.status = "animação limpa".into();
        }
        self.touch(false);
        ok
    }

    /// Projects UVs onto the active object's mesh with the chosen projection.
    /// Returns how many vertices got a UV.
    pub fn uv_project_active(&mut self, proj: UvProjection) -> usize {
        let Some(id) = self.active() else {
            self.status = "selecione um objeto para projetar uv".into();
            return 0;
        };
        let has_mesh = self.scene.main.object_mesh(id).is_some();
        if !has_mesh {
            return 0;
        }
        self.edit("projeção uv");
        let n = if self.scene.mode == ObjectMode::Edit {
            self.scene
                .edit_mesh_mut()
                .map(|bm| bm.uv_project(proj))
                .unwrap_or(0)
        } else {
            self.scene
                .main
                .object_mesh_mut(id)
                .map(|bm| bm.uv_project(proj))
                .unwrap_or(0)
        };
        self.scene.main.touch_geometry();
        self.dirty = true;
        self.touch_select();
        self.status = format!("uv · {} · {n} vértices", proj.label());
        n
    }

    /// The base mesh the UV editor is looking at (edit mesh in edit mode,
    /// otherwise the active object's mesh).
    fn uv_mesh(&self) -> Option<&BMesh> {
        let id = self.active()?;
        self.scene.main.object_mesh(id)
    }

    fn uv_mesh_mut(&mut self) -> Option<&mut BMesh> {
        let id = self.active()?;
        self.scene.main.object_mesh_mut(id)
    }

    /// Screen drag (pixels) → world displacement on the camera plane.
    fn screen_delta(&self, d: egui::Vec2, rect: egui::Rect) -> V3 {
        let inv = self.camera.view().inv_rigid();
        let right = inv.dir(v3(1.0, 0.0, 0.0)).norm();
        let up = inv.dir(v3(0.0, 1.0, 0.0)).norm();
        let scale = 2.0 * self.camera.distance * (self.camera.fov.to_radians() * 0.5).tan()
            / rect.height().max(1.0);
        right * (d.x * scale) + up * (-d.y * scale)
    }

    /// One sculpt dab under the pointer on the active mesh. `drag_world` is
    /// the pointer drag in world units (used by the grab brush); `first`
    /// opens the undo gesture for a new stroke.
    pub fn sculpt_dab(
        &mut self,
        pos: egui::Pos2,
        rect: egui::Rect,
        drag_world: V3,
        first: bool,
    ) -> usize {
        if self.scene.mode != ObjectMode::Object {
            return 0;
        }
        let Some(id) = self.scene.main.active_object_id() else {
            return 0;
        };
        let Some(obj) = self.scene.main.object(id) else {
            return 0;
        };
        if obj.kind != ObjectKind::Mesh {
            self.status = "escultura: selecione um objeto de malha".into();
            return 0;
        }
        let (inv, center) = {
            let inv = obj.transform.matrix().inverse();
            let Some(world) = self.pick_world_point(pos, rect) else {
                if first {
                    self.status = "escultura: arraste sobre a superfície da malha".into();
                }
                return 0;
            };
            (inv, inv.point(world))
        };
        let local_drag = inv.dir(drag_world);
        if first {
            self.begin_gesture("sculpt/stroke", "escultura");
        }
        let settings = self.sculpt.clone();
        let Some(bm) = self.scene.main.object_mesh_mut(id) else {
            return 0;
        };
        let n = sculpt::apply_brush(
            bm,
            settings.brush,
            center,
            settings.radius,
            settings.strength,
            local_drag,
        );
        if n > 0 {
            self.dirty = true;
            self.scene.main.touch_geometry();
            self.touch_select();
            self.status = format!(
                "{} · {n} vértices · raio {:.2} · força {:.2}",
                settings.brush.label(),
                settings.radius,
                settings.strength
            );
        }
        n
    }

    // ── material library ─────────────────────────────────────────────────

    /// Loads the vault's material library once per vault root.
    pub fn sync_library(&mut self, root: &Path) {
        if self.library_root.as_deref() != Some(root) {
            self.library = MaterialLibrary::load_or_default(root);
            self.library_root = Some(root.to_path_buf());
        }
    }

    fn save_library(&mut self) {
        if let Some(root) = self.library_root.clone() {
            if let Err(e) = self.library.save(&root) {
                self.error = Some(e);
            }
        }
    }

    /// Applies a library material to the active object (one undo step).
    pub fn library_apply(&mut self, name: &str) -> bool {
        let Some(id) = self.active() else {
            self.status = "selecione um objeto para aplicar o material".into();
            return false;
        };
        if !self.library.get(name).is_some() || self.scene.main.object(id).is_none() {
            return false;
        }
        self.edit("aplicar material da biblioteca");
        let ok = self.library.apply(&mut self.scene.main, id, name);
        if ok {
            self.dirty = true;
            self.status = format!("material da biblioteca: {name}");
        }
        self.end_gesture();
        self.touch(false);
        ok
    }

    /// Saves the active object's first material into the library (under
    /// `name` when given, otherwise under the material's own name).
    pub fn library_save_current(&mut self, name: &str) -> bool {
        let Some(id) = self.active() else {
            return false;
        };
        let Some(mid) = self
            .scene
            .main
            .object(id)
            .and_then(|o| o.materials.first().copied())
        else {
            self.status = "o objeto não tem material para salvar".into();
            return false;
        };
        let Some(mat) = self.scene.main.materials.iter().find(|m| m.id == mid) else {
            return false;
        };
        let mut entry = LibMaterial::from_material(mat);
        let typed = name.trim();
        if !typed.is_empty() {
            entry.name = typed.to_string();
        }
        if entry.name.is_empty() {
            return false;
        }
        let entry_name = entry.name.clone();
        self.library.insert(entry);
        self.save_library();
        self.status = format!("biblioteca: «{entry_name}» salvo");
        true
    }

    /// Creates (or replaces) a named library entry and writes the library.
    pub fn library_create(
        &mut self,
        name: &str,
        color: [f32; 3],
        metallic: f32,
        roughness: f32,
    ) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        self.library
            .insert(LibMaterial::new(name, color).with_pbr(metallic, roughness));
        self.save_library();
        self.status = format!("biblioteca: «{name}» criado");
        true
    }

    /// Deletes a library entry and writes the library.
    pub fn library_remove(&mut self, name: &str) -> bool {
        let ok = self.library.remove(name);
        if ok {
            self.save_library();
            self.status = format!("biblioteca: «{name}» excluído");
        }
        ok
    }

    /// Imports a `.gltf`/`.glb` file: meshes and their materials land in the
    /// scene as new objects, selected and framed. A malformed file pushes no
    /// undo step and leaves the scene untouched.
    pub fn add_from_gltf(&mut self, path: &Path) -> Result<usize, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let scene = gltf::parse_bytes(&bytes, path.parent())?;
        self.edit("importar glTF");
        let ids = gltf::import_scene(&mut self.scene.main, &scene);
        if ids.is_empty() {
            self.scene.main.undo();
            return Err("o arquivo glTF não tem malhas triangulares para importar".into());
        }
        self.scene.leave_edit();
        self.scene.mode = ObjectMode::Object;
        if let Some(last) = ids.last() {
            self.scene.main.select_only(*last);
        }
        self.dirty = true;
        let mats = scene.materials.len();
        self.status = format!(
            "glTF: {} objeto(s) · {mats} material(is) importado(s)",
            ids.len()
        );
        self.touch(false);
        self.frame();
        Ok(ids.len())
    }

    fn reset_layout(&mut self) {
        self.workspace = Workspace::Model;
        self.show_rail = true;
        self.show_side = true;
        self.show_timeline = true;
        self.shade = Shade::Solid;
        self.status = "layout reiniciado".into();
        self.touch(false);
    }

    /// Renders the scene without grid, axes, selection or wireframe. In the
    /// render workspace this uses the configured resolution, supersampling and
    /// background; outside it keeps the old 1600×900 still with the theme
    /// background (solid shading). This is the software rasterizer, not a
    /// physically based renderer.
    pub fn save_png(&mut self, path: &Path) -> Result<(), String> {
        let (settings, shade) = if self.workspace == Workspace::Render {
            (self.render.clamped(), self.shade)
        } else {
            (
                RenderSettings {
                    width: 1600,
                    height: 900,
                    aa: 1,
                    background: if self.dark {
                        RenderBackground::Dark
                    } else {
                        RenderBackground::Light
                    },
                },
                Shade::Solid,
            )
        };
        let views = self.build_render_views(shade);
        let img = render_frame_views(&views, &self.camera, &settings);
        save_png_rgba(path, settings.width, settings.height, &img)
    }

    /// Pure still render at the given settings (used by the preview worker,
    /// the save worker and tests). Dimensions of the output are exactly
    /// `settings.width × settings.height`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn render_still(&self, settings: &RenderSettings) -> Vec<u8> {
        let views = self.build_render_views(self.shade);
        render_frame_views(&views, &self.camera, settings)
    }

    fn render_preview_key(&self, pw: u32, ph: u32) -> u64 {
        let mut s = std::collections::hash_map::DefaultHasher::new();
        self.view_key(pw, ph).hash(&mut s);
        self.render.width.hash(&mut s);
        self.render.height.hash(&mut s);
        self.render.aa.hash(&mut s);
        self.render.background.hash(&mut s);
        self.shade.hash(&mut s);
        s.finish()
    }

    /// Starts one background preview render when the current render settings
    /// or scene have no matching texture yet. Preview pixels are limited to
    /// 960 px on the largest side; the final PNG keeps the full resolution.
    fn ensure_render_preview(&mut self) {
        let (pw, ph) = preview_size(self.render.width, self.render.height);
        let key = self.render_preview_key(pw, ph);
        if self.render_tex.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        // Wait for the in-flight preview instead of piling threads when a
        // slider is dragged; the next frame starts the current key.
        if self.preview_job.is_some() {
            return;
        }
        let views = self.build_render_views(self.shade);
        let cam = self.camera;
        let settings = RenderSettings {
            width: pw,
            height: ph,
            aa: self.render.aa,
            background: self.render.background,
        }
        .clamped();
        let (tx, rx) = std::sync::mpsc::channel();
        self.preview_job = Some(PreviewJob {
            key,
            w: settings.width,
            h: settings.height,
            rx,
        });
        std::thread::spawn(move || {
            let img = render_frame_views(&views, &cam, &settings);
            let _ = tx.send(Ok(img));
        });
    }

    /// Polls the preview and full-resolution save workers; called once per
    /// frame from the UI thread (where egui textures can be uploaded).
    fn poll_render_jobs(&mut self, ctx: &egui::Context) {
        if let Some(job) = self.preview_job.take() {
            match job.rx.try_recv() {
                Ok(Ok(img)) => {
                    let tex = ctx.load_texture(
                        format!("model-render-preview-{}", job.key),
                        egui::ColorImage::from_rgba_unmultiplied(
                            [job.w as usize, job.h as usize],
                            &img,
                        ),
                        egui::TextureOptions::LINEAR,
                    );
                    self.render_tex = Some((job.key, tex));
                }
                Ok(Err(e)) => {
                    self.error = Some(e);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.preview_job = Some(job);
                    ctx.request_repaint_after(std::time::Duration::from_millis(40));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.error = Some("a prévia do render parou sem resultado".into());
                }
            }
        }
        if let Some(job) = self.save_job.take() {
            match job.rx.try_recv() {
                Ok(Ok(path)) => {
                    self.status = format!("PNG salvo: {path}");
                    self.notice = Some(format!("quadro salvo: {path}"));
                }
                Ok(Err(e)) => {
                    self.status = "falha ao salvar o PNG".into();
                    self.error = Some(e);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.save_job = Some(job);
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.error = Some("o render do quadro parou sem salvar".into());
                }
            }
        }
    }

    /// Full-resolution render + PNG write on a worker thread. The file lands
    /// atomically (temp beside destination + rename via `io::write_atomic`).
    pub fn start_save_png(&mut self, path: &Path) -> bool {
        if self.save_job.is_some() {
            self.status = "render: já há um PNG sendo salvo".into();
            return false;
        }
        let settings = self.render.clamped();
        let views = self.build_render_views(self.shade);
        let cam = self.camera;
        let dest = path.to_path_buf();
        let (tx, rx) = std::sync::mpsc::channel();
        self.save_job = Some(SaveJob { rx });
        self.status = format!(
            "renderizando {}×{} · AA {}x → {}",
            settings.width,
            settings.height,
            settings.aa,
            dest.display()
        );
        std::thread::spawn(move || {
            let img = render_frame_views(&views, &cam, &settings);
            let res = save_png_rgba(&dest, settings.width, settings.height, &img)
                .map(|()| dest.display().to_string());
            let _ = tx.send(res);
        });
        true
    }

    fn modal_active(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.keyboard)
    }

    fn active(&self) -> Option<u32> {
        self.scene
            .edit_object
            .or_else(|| self.scene.main.active_object_id())
    }

    fn elem(&self) -> Element {
        self.scene.elem
    }

    fn selection_center(&self) -> Option<(V3, V3)> {
        // (local, world)
        if self.scene.mode == ObjectMode::Edit {
            let id = self.scene.edit_object?;
            let obj = self.scene.main.object(id)?;
            let bm = self.scene.main.object_mesh(id)?;
            let verts = bm.selected_vertices_for(self.elem());
            let mut c = V3::default();
            let n = if verts.is_empty() {
                if bm.verts.is_empty() {
                    return None;
                }
                for v in &bm.verts {
                    c += v.co;
                }
                bm.verts.len()
            } else {
                for v in &verts {
                    c += bm.verts[*v as usize].co;
                }
                verts.len()
            };
            let local = c * (1.0 / n as f32);
            Some((local, obj.transform.matrix().point(local)))
        } else {
            let ids = if self.scene.main.selected_objects().is_empty() {
                self.scene
                    .main
                    .active_object_id()
                    .into_iter()
                    .collect::<Vec<_>>()
            } else {
                self.scene.main.selected_objects()
            };
            if ids.is_empty() {
                return None;
            }
            let mut c = V3::default();
            for id in &ids {
                if let Some(o) = self.scene.main.object(*id) {
                    c += o.transform.location;
                }
            }
            let world = c * (1.0 / ids.len() as f32);
            let local = if let Some(id) = self.scene.main.active_object_id() {
                if let Some(o) = self.scene.main.object(id) {
                    o.transform.matrix().inverse().point(world)
                } else {
                    world
                }
            } else {
                world
            };
            Some((local, world))
        }
    }

    pub fn frame(&mut self) {
        let (lo, hi) = if self.scene.mode == ObjectMode::Edit {
            if let Some(bm) = self.scene.edit_mesh() {
                bm.bounds()
            } else {
                (v3(-1.0, -1.0, -1.0), v3(1.0, 1.0, 1.0))
            }
        } else if let Some(id) = self.scene.main.active_object_id() {
            if let Some(bm) = self.scene.main.eval_mesh(id) {
                let m = self
                    .scene
                    .main
                    .object(id)
                    .map(|o| o.transform.matrix())
                    .unwrap_or_default();
                let mut lo = v3(f32::MAX, f32::MAX, f32::MAX);
                let mut hi = v3(f32::MIN, f32::MIN, f32::MIN);
                for v in &bm.verts {
                    let p = m.point(v.co);
                    lo = v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
                    hi = v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
                }
                (lo, hi)
            } else {
                (v3(-1.0, -1.0, -1.0), v3(1.0, 1.0, 1.0))
            }
        } else {
            (v3(-2.0, -2.0, -2.0), v3(2.0, 2.0, 2.0))
        };
        if !lo.x.is_finite() || !hi.x.is_finite() {
            return;
        }
        let c = (lo + hi) * 0.5;
        let r = (hi - lo).len() * 0.5;
        self.camera.target = c;
        self.camera.distance = (r * 2.8).max(1.0);
        self.touch(false);
    }

    pub fn enter_edit(&mut self) {
        if let Some(id) = self.scene.main.active_object_id() {
            if self
                .scene
                .main
                .object(id)
                .is_some_and(|o| o.kind == ObjectKind::Mesh)
            {
                self.scene.enter_edit(id);
                self.tool = Tool::Select;
                self.touch(false);
            }
        }
    }

    pub fn leave_edit(&mut self) {
        self.scene.leave_edit();
        self.touch(false);
    }

    pub fn set_reference(&mut self, ctx: &egui::Context, path: &Path) -> Result<(), String> {
        let img = image::open(path).map_err(|e| e.to_string())?;
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 {
            return Err("imagem vazia".into());
        }
        let tex = ctx.load_texture(
            format!("model-ref:{}", path.display()),
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw()),
            egui::TextureOptions::LINEAR,
        );
        self.reference = Some(Reference {
            name: path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "referência".into()),
            path: path.to_path_buf(),
            tex,
            w,
            h,
        });
        self.show_reference = true;
        self.status = format!("referência: {w} × {h}");
        Ok(())
    }

    pub fn use_texture(&mut self, path: &Path) {
        let Some(id) = self.active() else { return };
        let mat_id = self
            .scene
            .main
            .object(id)
            .and_then(|o| o.materials.first().copied());
        let Some(mat_id) = mat_id else { return };
        let mut name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "textura".into());
        if name.is_empty() {
            name = "textura".into();
        }
        self.edit("textura");
        if let Some(m) = self
            .scene
            .main
            .materials
            .iter_mut()
            .find(|m| m.id == mat_id)
        {
            m.image = Some(path.to_string_lossy().into_owned());
            m.name = name;
        }
        self.end_gesture();
        self.status = format!("textura no material: {}", path.display());
        self.touch(false);
    }

    /// Turn a generated lace document into a mesh object, with one material
    /// per thread kind. This is the same herramienta the painting mode uses;
    /// here it lands as geometry.
    pub fn insert_lace(&mut self, doc: &LaceDoc, name: &str) {
        let model = doc.model();
        let mut slot_of: Vec<(LaceMaterial, u16)> = Vec::new();
        let mut face_mat: Vec<u16> = Vec::with_capacity(model.face_mat.len());
        for m in &model.face_mat {
            let slot = if let Some((_, s)) = slot_of.iter().find(|(k, _)| k == m) {
                *s
            } else {
                let s = slot_of.len() as u16;
                slot_of.push((*m, s));
                s
            };
            face_mat.push(slot);
        }
        let verts: Vec<V3> = model
            .mesh
            .verts
            .iter()
            .map(|v| v3(v.x * 0.01, v.y * 0.01, v.z * 0.01))
            .collect();
        let faces: Vec<Vec<u32>> = model.mesh.faces.to_vec();
        let mut bm = BMesh::from_parts(verts, faces, Some(face_mat));
        bm.recalc_normals();
        self.edit("inserir renda");
        let mut mats = Vec::new();
        for (m, _) in &slot_of {
            let c = lace::material_color(&model.spec, *m);
            mats.push(self.scene.main.add_material(m.label(), c));
        }
        if mats.is_empty() {
            mats.push(self.scene.main.default_material());
        }
        let id = self
            .scene
            .main
            .add_mesh_object_with_materials(name.to_string(), bm, mats);
        self.scene.main.select_only(id);
        self.scene.leave_edit();
        self.scene.mode = ObjectMode::Object;
        self.tool = Tool::Select;
        self.status = format!(
            "renda: {} faces · {} fios",
            model.mesh.faces.len(),
            model.spec.style.label()
        );
        self.frame();
    }

    /// Cria o pano dobrado e a malha de renda que o veste, usando a receita
    /// da aba renda. É a ferramenta "tecido" do modelador: o pano e os fios
    /// nascem juntos e alinhados, e o usuário pode continuar modelando.
    pub fn insert_cloth_with_lace(&mut self, doc: &LaceDoc, name: &str) {
        let verts: Vec<V3> = doc
            .cloth
            .verts
            .iter()
            .map(|v| v3(v.x * 0.01, v.y * 0.01, v.z * 0.01))
            .collect();
        let faces: Vec<Vec<u32>> = doc.cloth.faces.iter().map(|f| f.to_vec()).collect();
        let mut bm = BMesh::from_parts(verts, faces, None);
        bm.recalc_normals();
        self.edit("tecido com renda");
        let c = doc.spec.cloth_color;
        let mat = self.scene.main.add_material(
            "tecido",
            [
                c[0] as f32 / 255.0,
                c[1] as f32 / 255.0,
                c[2] as f32 / 255.0,
            ],
        );
        let cloth = self.scene.main.add_mesh_object_with_materials(
            format!("{name} · tecido"),
            bm,
            vec![mat],
        );
        let mut only = doc.spec.clone();
        only.show_cloth = false;
        let only = LaceDoc::build(&only);
        self.insert_lace(&only, name);
        self.scene.main.select_only(cloth);
        self.status = format!(
            "tecido com renda · {} faces de pano · {}",
            only.model().mesh.faces.len(),
            doc.spec.fabric.label()
        );
        self.frame();
    }

    pub fn add_primitive(&mut self, kind: Primitive) {
        let id = self.scene.main.add_primitive(kind, self.prim_size);
        self.scene.main.select_only(id);
        self.scene.leave_edit();
        self.dirty = true;
        self.status = format!(
            "{}: {} faces",
            kind.label(),
            self.scene
                .main
                .object_mesh(id)
                .map(|m| m.faces.len())
                .unwrap_or(0)
        );
        self.touch(false);
    }

    pub fn add_from_obj(&mut self, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let bm = BMesh::from_obj(&text)?;
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "objeto".into());
        self.edit("importar OBJ");
        let id = self.scene.main.add_mesh_object(name, bm);
        self.scene.main.select_only(id);
        self.scene.leave_edit();
        self.touch(false);
        self.frame();
        Ok(())
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        io::save(&self.scene.main, path)?;
        self.name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "modelo".into());
        self.dirty = false;
        self.status = format!("salvo em {}", path.display());
        Ok(())
    }

    pub fn open(&mut self, path: &Path) -> Result<(), String> {
        io::load(&mut self.scene.main, path)?;
        self.name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "modelo".into());
        self.scene.leave_edit();
        self.scene.mode = ObjectMode::Object;
        self.scene.elem = Element::Face;
        self.dirty = false;
        self.pending_leave = None;
        self.touch(false);
        self.frame();
        self.status = format!("aberto {}", path.display());
        Ok(())
    }

    fn object_palette(&self, id: u32) -> Vec<[f32; 3]> {
        self.scene
            .main
            .object(id)
            .map(|o| {
                o.materials
                    .iter()
                    .map(|mid| {
                        self.scene
                            .main
                            .materials
                            .iter()
                            .find(|m| m.id == *mid)
                            .map(|m| m.base_color)
                            .unwrap_or(o.color)
                    })
                    .collect()
            })
            .unwrap_or_else(|| vec![[0.64, 0.68, 0.74]])
    }

    fn build_views(&self) -> Vec<MeshView> {
        let mut views = Vec::new();
        let edit = self.scene.mode == ObjectMode::Edit;
        let edit_id = self.scene.edit_object;
        for o in &self.scene.main.objects {
            if !o.visible || o.kind != ObjectKind::Mesh {
                continue;
            }
            if self
                .scene
                .main
                .collections
                .iter()
                .any(|c| c.id == o.collection && !c.visible)
            {
                continue;
            }
            let is_edit = edit && edit_id == Some(o.id);
            let Some(bm) = (if is_edit {
                self.scene.main.object_mesh(o.id).cloned()
            } else {
                self.scene.main.eval_mesh(o.id)
            }) else {
                continue;
            };
            let palette = if self.shade == Shade::Material {
                self.object_palette(o.id)
            } else {
                vec![o.color]
            };
            let selected: HashSet<usize> = if is_edit {
                bm.faces
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.sel)
                    .map(|(i, _)| i)
                    .collect()
            } else {
                HashSet::new()
            };
            let mut v = MeshView::from_bmesh(
                &bm,
                &palette,
                &selected,
                [0.96, 0.62, 0.18],
                o.transform.matrix(),
            );
            v.selected = !is_edit && o.selected;
            v.wire = is_edit || (!is_edit && o.selected);
            views.push(v);
        }
        views
    }

    /// Final-render views: every visible evaluated mesh, no selection, no
    /// wire overlay, no edit cage. `Wire` shading is rendered as solid (there
    /// is no wireframe in the still), `Material` uses the material palette.
    fn build_render_views(&self, shade: Shade) -> Vec<MeshView> {
        let mut views = Vec::new();
        let empty = HashSet::new();
        for o in &self.scene.main.objects {
            if !o.visible || o.kind != ObjectKind::Mesh {
                continue;
            }
            if self
                .scene
                .main
                .collections
                .iter()
                .any(|c| c.id == o.collection && !c.visible)
            {
                continue;
            }
            let Some(bm) = self.scene.main.eval_mesh(o.id) else {
                continue;
            };
            let palette = if shade == Shade::Material {
                self.object_palette(o.id)
            } else {
                vec![o.color]
            };
            let mut v = MeshView::from_bmesh(
                &bm,
                &palette,
                &empty,
                [0.96, 0.62, 0.18],
                o.transform.matrix(),
            );
            v.selected = false;
            v.wire = false;
            views.push(v);
        }
        views
    }

    fn render_viewport(&self, w: u32, h: u32) -> Vec<u8> {
        let views = self.build_views();
        let opts = Options {
            background: [0.0, 0.0, 0.0, 0.0],
            grid: self.show_grid,
            axes: self.show_axes,
            wireframe: self.wire,
            wire_only: self.shade == Shade::Wire,
            dim_unselected: self.scene.mode == ObjectMode::Edit,
            dark: self.dark,
        };
        render::render(&views, &self.camera, w, h, &opts)
    }

    fn view_key(&self, w: u32, h: u32) -> u64 {
        let mut s = std::collections::hash_map::DefaultHasher::new();
        self.scene.main.revision.hash(&mut s);
        self.selection_rev.hash(&mut s);
        self.camera.yaw.to_bits().hash(&mut s);
        self.camera.pitch.to_bits().hash(&mut s);
        self.camera.distance.to_bits().hash(&mut s);
        self.camera.fov.to_bits().hash(&mut s);
        self.camera.target.x.to_bits().hash(&mut s);
        self.camera.target.y.to_bits().hash(&mut s);
        self.camera.target.z.to_bits().hash(&mut s);
        self.camera.ortho.hash(&mut s);
        self.wire.hash(&mut s);
        self.shade.hash(&mut s);
        self.show_grid.hash(&mut s);
        self.show_axes.hash(&mut s);
        self.dark.hash(&mut s);
        (w, h, self.scene.mode as u8, self.scene.elem as u8).hash(&mut s);
        s.finish()
    }

    // ── picking and maths ───────────────────────────────────────────────

    fn world_on_plane(&self, pos: egui::Pos2, rect: egui::Rect, center: V3) -> V3 {
        let (o, d) = self.camera.ray(
            pos.x - rect.left(),
            pos.y - rect.top(),
            rect.width(),
            rect.height(),
        );
        let n = (self.camera.target - self.camera.eye()).norm();
        let denom = d.dot(n);
        if denom.abs() < 1e-6 {
            return center;
        }
        let t = (center - o).dot(n) / denom;
        o + d * t
    }

    fn axis_vec(i: usize) -> V3 {
        match i {
            0 => v3(1.0, 0.0, 0.0),
            1 => v3(0.0, 1.0, 0.0),
            _ => v3(0.0, 0.0, 1.0),
        }
    }

    fn pick_object(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<(u32, usize)> {
        let (o, d) = self.camera.ray(
            pos.x - rect.left(),
            pos.y - rect.top(),
            rect.width(),
            rect.height(),
        );
        let mut best: Option<(f32, u32, usize)> = None;
        for obj in &self.scene.main.objects {
            if !obj.visible || obj.kind != ObjectKind::Mesh {
                continue;
            }
            let Some(bm) = self.scene.main.eval_mesh(obj.id) else {
                continue;
            };
            let inv = obj.transform.matrix().inverse();
            let lo = inv.point(o);
            let ld = inv.dir(d).norm();
            for (fi, f) in bm.faces.iter().enumerate() {
                if f.verts.len() < 3 {
                    continue;
                }
                let a = bm.verts[f.verts[0] as usize].co;
                for k in 1..f.verts.len() - 1 {
                    let b = bm.verts[f.verts[k] as usize].co;
                    let c = bm.verts[f.verts[k + 1] as usize].co;
                    if let Some(t) = render::ray_triangle(lo, ld, a, b, c) {
                        if best.is_none_or(|(bt, _, _)| t < bt) {
                            best = Some((t, obj.id, fi));
                        }
                    }
                }
            }
        }
        best.map(|(_, id, fi)| (id, fi))
    }

    fn pick_edit(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<(Element, u32, usize)> {
        let id = self.scene.edit_object?;
        let obj = self.scene.main.object(id)?;
        let bm = self.scene.main.object_mesh(id)?;
        let world = obj.transform.matrix();
        let proj = |p: V3| {
            self.camera
                .project(world.point(p), rect.width(), rect.height())
                .map(|q| egui::pos2(rect.left() + q[0], rect.top() + q[1]))
        };
        let elem = self.elem();
        if elem == Element::Vertex {
            let mut best: Option<(f32, u32)> = None;
            for (i, v) in bm.verts.iter().enumerate() {
                if let Some(q) = proj(v.co) {
                    let dd = q.distance(pos);
                    if dd < 10.0 && best.is_none_or(|(bd, _)| dd < bd) {
                        best = Some((dd, i as u32));
                    }
                }
            }
            if let Some((_, i)) = best {
                return Some((Element::Vertex, id, i as usize));
            }
        }
        if elem == Element::Edge {
            let mut best: Option<(f32, usize)> = None;
            for (i, e) in bm.edges.iter().enumerate() {
                if let (Some(a), Some(b)) = (
                    proj(bm.verts[e.a as usize].co),
                    proj(bm.verts[e.b as usize].co),
                ) {
                    let dd = dist_to_segment(pos, a, b);
                    if dd < 8.0 && best.is_none_or(|(bd, _)| dd < bd) {
                        best = Some((dd, i));
                    }
                }
            }
            if let Some((_, i)) = best {
                return Some((Element::Edge, id, i));
            }
        }
        // face by ray
        let (o, d) = self.camera.ray(
            pos.x - rect.left(),
            pos.y - rect.top(),
            rect.width(),
            rect.height(),
        );
        let inv = world.inverse();
        let lo = inv.point(o);
        let ld = inv.dir(d).norm();
        let mut best: Option<(f32, usize)> = None;
        for (fi, f) in bm.faces.iter().enumerate() {
            if f.verts.len() < 3 {
                continue;
            }
            let a = bm.verts[f.verts[0] as usize].co;
            for k in 1..f.verts.len() - 1 {
                let b = bm.verts[f.verts[k] as usize].co;
                let c = bm.verts[f.verts[k + 1] as usize].co;
                if let Some(t) = render::ray_triangle(lo, ld, a, b, c) {
                    if best.is_none_or(|(bt, _)| t < bt) {
                        best = Some((t, fi));
                    }
                }
            }
        }
        best.map(|(_, fi)| (Element::Face, id, fi))
    }

    fn select_at(&mut self, pos: egui::Pos2, rect: egui::Rect, additive: bool) {
        if self.scene.mode == ObjectMode::Edit {
            let pick = self.pick_edit(pos, rect);
            if let Some(bm) = self.scene.edit_mesh_mut() {
                if !additive {
                    bm.clear_selection();
                }
                match pick {
                    Some((Element::Vertex, _, i)) => {
                        if let Some(v) = bm.verts.get_mut(i) {
                            v.sel = if additive { !v.sel } else { true };
                        }
                    }
                    Some((Element::Edge, _, i)) => {
                        if let Some(e) = bm.edges.get_mut(i) {
                            e.sel = if additive { !e.sel } else { true };
                        }
                    }
                    Some((Element::Face, _, i)) => {
                        if let Some(f) = bm.faces.get_mut(i) {
                            f.sel = if additive { !f.sel } else { true };
                        }
                    }
                    _ => {}
                }
            }
        } else if let Some((id, _)) = self.pick_object(pos, rect) {
            if additive {
                self.scene.main.toggle_select(id);
            } else {
                self.scene.main.select_only(id);
            }
        } else if !additive {
            for o in &mut self.scene.main.objects {
                o.selected = false;
            }
            self.scene.main.revision += 1;
        }
        self.touch_select();
    }

    fn start_transform(
        &mut self,
        tool: Tool,
        start: egui::Pos2,
        axis: Option<usize>,
        rect: egui::Rect,
    ) {
        let Some((local, world)) = self.selection_center() else {
            return;
        };
        if self.scene.mode == ObjectMode::Edit {
            let Some(bm) = self.scene.edit_mesh() else {
                return;
            };
            let verts = bm.selected_vertices_for(self.elem());
            if verts.is_empty() {
                return;
            }
            let orig: Vec<(u32, V3)> = verts
                .iter()
                .map(|v| (*v, bm.verts[*v as usize].co))
                .collect();
            let id = self.scene.edit_object.unwrap_or(0);
            self.edit(tool.label());
            self.drag = Some(Drag {
                kind: DragKind::Transform {
                    object: false,
                    elem: self.elem(),
                    mode: tool,
                    orig_verts: orig,
                    orig_objs: Vec::new(),
                    center: local,
                },
                start,
                axis,
                value: 0.0,
                keyboard: false,
            });
            let _ = (world, rect, id);
        } else {
            let ids = self.scene.main.selected_objects();
            if ids.is_empty() {
                return;
            }
            let orig: Vec<(u32, techne_core::model::Transform)> = ids
                .iter()
                .filter_map(|id| {
                    self.scene
                        .main
                        .object(*id)
                        .map(|o| (*id, o.transform.clone()))
                })
                .collect();
            self.edit(tool.label());
            self.drag = Some(Drag {
                kind: DragKind::Transform {
                    object: true,
                    elem: Element::Face,
                    mode: tool,
                    orig_verts: Vec::new(),
                    orig_objs: orig,
                    center: world,
                },
                start,
                axis,
                value: 0.0,
                keyboard: false,
            });
        }
        // rect is part of the signature so the caller reads naturally; the
        // actual plane maths happens on each update
        let _ = rect;
    }

    fn update_drag(&mut self, pos: egui::Pos2, rect: egui::Rect) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        let dx = pos.x - drag.start.x;
        let dy = pos.y - drag.start.y;
        let scale = 2.0 * self.camera.distance * (self.camera.fov.to_radians() * 0.5).tan()
            / rect.height().max(1.0);
        match &mut drag.kind {
            DragKind::Transform {
                object,
                elem,
                mode,
                orig_verts,
                orig_objs,
                center,
            } => {
                match mode {
                    Tool::Move => {
                        let a = self.world_on_plane(drag.start, rect, *center);
                        let b = self.world_on_plane(pos, rect, *center);
                        let mut delta = b - a;
                        if let Some(ax) = drag.axis {
                            let av = Self::axis_vec(ax);
                            delta = av * delta.dot(av);
                        }
                        if self.snap {
                            delta = v3(
                                (delta.x * 10.0).round() / 10.0,
                                (delta.y * 10.0).round() / 10.0,
                                (delta.z * 10.0).round() / 10.0,
                            );
                        }
                        drag.value = delta.len();
                        if *object {
                            for (id, orig) in orig_objs.iter() {
                                if let Some(o) = self.scene.main.object_mut(*id) {
                                    o.transform.location = orig.location + delta;
                                }
                            }
                            self.scene.main.touch_transform();
                        } else {
                            let inv = self
                                .scene
                                .edit_object
                                .and_then(|id| self.scene.main.object(id))
                                .map(|o| o.transform.matrix().inverse());
                            let local = inv.map(|m| m.dir(delta)).unwrap_or(delta);
                            if let Some(bm) = self.scene.edit_mesh_mut() {
                                for (v, p) in orig_verts.iter() {
                                    if let Some(v) = bm.verts.get_mut(*v as usize) {
                                        v.co = *p + local;
                                    }
                                }
                                self.scene.main.touch_geometry();
                            }
                        }
                    }
                    Tool::Rotate => {
                        let axis = drag.axis.unwrap_or(2);
                        let angle = if drag.axis.is_some() {
                            dx * 0.01
                        } else {
                            (dx + dy) * 0.006
                        };
                        drag.value = angle.to_degrees();
                        let av = Self::axis_vec(axis);
                        if *object {
                            for (id, orig) in orig_objs.iter() {
                                if let Some(o) = self.scene.main.object_mut(*id) {
                                    o.transform = orig.clone();
                                    let deg = angle.to_degrees();
                                    match axis {
                                        0 => o.transform.rotation.x += deg,
                                        1 => o.transform.rotation.y += deg,
                                        _ => o.transform.rotation.z += deg,
                                    }
                                }
                            }
                            self.scene.main.touch_transform();
                        } else {
                            let inv = self
                                .scene
                                .edit_object
                                .and_then(|id| self.scene.main.object(id))
                                .map(|o| o.transform.matrix().inverse());
                            let local_axis = inv.map(|m| m.dir(av).norm()).unwrap_or(av);
                            if let Some(bm) = self.scene.edit_mesh_mut() {
                                for (v, p) in orig_verts.iter() {
                                    if let Some(v) = bm.verts.get_mut(*v as usize) {
                                        v.co = *p;
                                    }
                                }
                                bm.rotate_sel(*center, local_axis, angle, *elem);
                                self.scene.main.touch_geometry();
                            }
                        }
                    }
                    Tool::Scale => {
                        let f = (1.0 + (dx - dy) / 160.0).clamp(0.02, 20.0);
                        drag.value = f;
                        if *object {
                            for (id, orig) in orig_objs.iter() {
                                if let Some(o) = self.scene.main.object_mut(*id) {
                                    o.transform = orig.clone();
                                    o.transform.scale = match drag.axis {
                                        Some(0) => v3(orig.scale.x * f, orig.scale.y, orig.scale.z),
                                        Some(1) => v3(orig.scale.x, orig.scale.y * f, orig.scale.z),
                                        Some(2) => v3(orig.scale.x, orig.scale.y, orig.scale.z * f),
                                        _ => orig.scale * f,
                                    };
                                }
                            }
                            self.scene.main.touch_transform();
                        } else if let Some(bm) = self.scene.edit_mesh_mut() {
                            for (v, p) in orig_verts.iter() {
                                if let Some(v) = bm.verts.get_mut(*v as usize) {
                                    v.co = *p;
                                }
                            }
                            bm.scale_sel(*center, f, *elem);
                            self.scene.main.touch_geometry();
                        }
                    }
                    _ => {}
                }
                self.selection_rev += 1;
                self.view_tex = None;
            }
            DragKind::Extrude { obj, orig } => {
                let offset = (drag.start.y - pos.y) * scale * if self.snap { 0.1 } else { 1.0 };
                drag.value = offset;
                let mut bm = orig.clone();
                bm.extrude_region(offset);
                let mesh_id = self.scene.main.object(*obj).and_then(|o| o.mesh);
                if let Some(mid) = mesh_id {
                    if let Some(m) = self.scene.main.mesh_mut(mid) {
                        m.bm = bm;
                    }
                }
                self.scene.main.touch_geometry();
                self.selection_rev += 1;
                self.view_tex = None;
            }
            DragKind::Inset { obj, orig } => {
                let amount = (pos.x - drag.start.x) * scale;
                let depth = (drag.start.y - pos.y) * scale;
                drag.value = amount;
                let mut bm = orig.clone();
                bm.inset_selected_faces(amount.max(0.0), depth * 0.15);
                let mesh_id = self.scene.main.object(*obj).and_then(|o| o.mesh);
                if let Some(mid) = mesh_id {
                    if let Some(m) = self.scene.main.mesh_mut(mid) {
                        m.bm = bm;
                    }
                }
                self.scene.main.touch_geometry();
                self.selection_rev += 1;
                self.view_tex = None;
            }
        }
        self.drag = Some(drag);
        ui_repaint();
    }

    fn start_extrude(&mut self, start: egui::Pos2, rect: egui::Rect) {
        let Some(id) = self.scene.edit_object else {
            return;
        };
        let Some(orig) = self.scene.edit_mesh().cloned() else {
            return;
        };
        if orig.selected_faces().is_empty() {
            self.status = "selecione uma face para extrudar".into();
            return;
        }
        self.edit("extrudar");
        self.drag = Some(Drag {
            kind: DragKind::Extrude { obj: id, orig },
            start,
            axis: None,
            value: 0.0,
            keyboard: false,
        });
        let _ = rect;
    }

    fn start_inset(&mut self, start: egui::Pos2, rect: egui::Rect) {
        let Some(id) = self.scene.edit_object else {
            return;
        };
        let Some(orig) = self.scene.edit_mesh().cloned() else {
            return;
        };
        if orig.selected_faces().is_empty() {
            self.status = "selecione uma face para o inset".into();
            return;
        }
        self.edit("inset");
        self.drag = Some(Drag {
            kind: DragKind::Inset { obj: id, orig },
            start,
            axis: None,
            value: 0.0,
            keyboard: false,
        });
        let _ = rect;
    }

    fn finish_drag(&mut self) {
        if let Some(d) = self.drag.take() {
            match &d.kind {
                DragKind::Transform { mode, .. } => {
                    self.status = format!("{}: {:.2}", mode.label(), d.value)
                }
                DragKind::Extrude { .. } => self.status = format!("extrusão: {:.2}", d.value),
                DragKind::Inset { .. } => self.status = format!("inset: {:.2}", d.value),
            }
            self.touch(false);
        }
    }

    /// Starts the operation the keyboard asked for, now that the viewport
    /// rectangle (and therefore the pointer plane) is known.
    fn begin_pending(&mut self, pointer: egui::Pos2, rect: egui::Rect) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        match pending {
            Pending::Transform(tool) => {
                self.start_transform(tool, pointer, None, rect);
                if self.drag.is_none() {
                    self.status = "selecione algo para transformar".into();
                }
            }
            Pending::Extrude => self.start_extrude(pointer, rect),
            Pending::Inset => self.start_inset(pointer, rect),
        }
        if let Some(d) = self.drag.as_mut() {
            d.keyboard = true;
            if let DragKind::Transform { mode, .. } = &d.kind {
                self.status = format!(
                    "{} · mova o mouse · X/Y/Z eixo · Enter confirma · Esc cancela",
                    mode.label()
                );
            }
        }
    }

    /// The nearest surface point under the cursor, in world space. Used by
    /// the measure tool; there is no snap to geometry yet.
    fn pick_world_point(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<V3> {
        let (o, d) = self.camera.ray(
            pos.x - rect.left(),
            pos.y - rect.top(),
            rect.width(),
            rect.height(),
        );
        let mut best: Option<f32> = None;
        for obj in &self.scene.main.objects {
            if !obj.visible || obj.kind != ObjectKind::Mesh {
                continue;
            }
            if self
                .scene
                .main
                .collections
                .iter()
                .any(|c| c.id == obj.collection && !c.visible)
            {
                continue;
            }
            let Some(bm) = self.scene.main.eval_mesh(obj.id) else {
                continue;
            };
            let m = obj.transform.matrix();
            for f in &bm.faces {
                if f.verts.len() < 3 {
                    continue;
                }
                let a = m.point(bm.verts[f.verts[0] as usize].co);
                for k in 1..f.verts.len() - 1 {
                    let b = m.point(bm.verts[f.verts[k] as usize].co);
                    let c = m.point(bm.verts[f.verts[k + 1] as usize].co);
                    if let Some(t) = render::ray_triangle(o, d, a, b, c) {
                        if best.is_none_or(|bt| t < bt) {
                            best = Some(t);
                        }
                    }
                }
            }
        }
        best.map(|t| o + d * t)
    }

    fn measure_click(&mut self, pos: egui::Pos2, rect: egui::Rect) {
        let Some(p) = self.pick_world_point(pos, rect) else {
            self.status = "medir: clique sobre a superfície de um objeto".into();
            return;
        };
        match self.measure {
            None => {
                self.measure = Some((p, None));
                self.status = "medir: clique no segundo ponto".into();
            }
            Some((a, None)) => {
                self.measure = Some((a, Some(p)));
                let d = (p - a).len();
                self.status = format!("distância: {:.3} m", d).replace('.', ",");
            }
            Some(_) => {
                self.measure = Some((p, None));
                self.status = "medir: clique no segundo ponto".into();
            }
        }
        self.touch_select();
    }

    /// Cuts the active mesh along the plane defined by the dragged screen
    /// line and the camera. When in object mode with an active mesh, enters
    /// edit mode automatically (Blender's knife only lives in edit mode, but
    /// the drag itself is the clearest way to ask for it). One cut is one
    /// undo step; a line that misses leaves the mesh and the undo stack
    /// untouched. Returns how many faces were split.
    fn knife_cut(&mut self, start: egui::Pos2, end: egui::Pos2, rect: egui::Rect) -> usize {
        // Object mode is allowed: probe the active mesh first and only enter
        // edit mode when the dragged line really cuts something.
        let (id, enter_edit) = if self.scene.mode == ObjectMode::Object {
            let Some(id) = self.scene.main.active_object_id() else {
                self.status = "faca: selecione um objeto de malha".into();
                return 0;
            };
            if self
                .scene
                .main
                .object(id)
                .is_none_or(|o| o.kind != ObjectKind::Mesh)
            {
                self.status = "faca: o objeto ativo não é uma malha".into();
                return 0;
            }
            (id, true)
        } else {
            let Some(id) = self.scene.edit_object else {
                self.status = "faca: selecione uma malha no modo editar".into();
                return 0;
            };
            (id, false)
        };
        let Some((world_point, world_normal)) = knife_plane(&self.camera, rect, start, end) else {
            self.status = "faca: arraste uma linha válida sobre a malha".into();
            return 0;
        };
        let Some(obj) = self.scene.main.object(id) else {
            return 0;
        };
        let inv = obj.transform.matrix().inverse();
        let point = inv.point(world_point);
        let normal = inv.dir(world_normal);
        let probe = self
            .scene
            .main
            .object_mesh(id)
            .map(|bm| bm.clone().bisect_plane(point, normal))
            .unwrap_or(0);
        if probe == 0 {
            self.status = "faca: nenhuma face cortada (a linha não cruza a malha)".into();
            return 0;
        }
        if enter_edit {
            self.scene.enter_edit(id);
            self.scene.elem = Element::Face;
            self.tool = Tool::Knife;
        }
        self.begin_gesture("knife/cut", "faca");
        let n = self
            .scene
            .main
            .object_mesh_mut(id)
            .map(|bm| bm.bisect_plane(point, normal))
            .unwrap_or(0);
        self.scene.main.touch_geometry();
        self.dirty = true;
        self.touch_select();
        self.end_gesture();
        self.status = format!("faca: {n} face(s) cortada(s)");
        n
    }

    fn nav_origin(rect: egui::Rect) -> egui::Pos2 {
        egui::pos2(rect.right() - 46.0, rect.top() + 54.0)
    }

    /// The screen endpoints of the navigation gizmo's three axes.
    fn nav_ends(&self, rect: egui::Rect) -> [Option<(usize, egui::Pos2)>; 3] {
        let origin = Self::nav_origin(rect);
        let inv = self.camera.view().inv_rigid();
        let mut out = [None, None, None];
        for (i, slot) in out.iter_mut().enumerate() {
            let d = inv.dir(Self::axis_vec(i)).norm();
            let e = origin + egui::vec2(d.x, -d.y) * 24.0;
            if e.distance(origin) > 5.0 {
                *slot = Some((i, e));
            }
        }
        out
    }

    fn nav_axis_at(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<usize> {
        for e in self.nav_ends(rect).into_iter().flatten() {
            if pos.distance(e.1) < 10.0 {
                return Some(e.0);
            }
        }
        None
    }

    fn snap_view(&mut self, axis: usize) {
        use std::f32::consts::FRAC_PI_2;
        match axis {
            0 => {
                self.camera.yaw = FRAC_PI_2;
                self.camera.pitch = 0.0;
            }
            1 => {
                self.camera.yaw = 0.0;
                self.camera.pitch = 0.0;
            }
            _ => {
                self.camera.yaw = 0.0;
                self.camera.pitch = 1.45;
            }
        }
        self.status = format!(
            "vista {}",
            ["de frente para x", "de frente para y", "de cima"][axis]
        );
        self.touch(false);
    }

    fn shortcut(&mut self, ui: &egui::Ui) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let take = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let cmd = |key| {
            ui.input_mut(|i| {
                i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, key))
            })
        };
        if ui.input_mut(|i| {
            i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            ))
        }) {
            self.scene.main.redo();
            self.touch(true);
            return;
        }
        if cmd(egui::Key::Z) {
            self.scene.main.undo();
            self.touch(true);
            return;
        }
        // A keyboard transform owns the keys until it is confirmed or cancelled.
        if self.modal_active() {
            let (esc, enter, axis) = ui.input_mut(|i| {
                let esc = i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                let enter = i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                let axis = if i.consume_key(egui::Modifiers::NONE, egui::Key::X) {
                    Some(0)
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Y) {
                    Some(1)
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Z) {
                    Some(2)
                } else {
                    None
                };
                (esc, enter, axis)
            });
            if esc {
                self.cancel_drag();
            } else if enter {
                self.finish_drag();
            } else if let Some(axis) = axis {
                if let Some(d) = self.drag.as_mut() {
                    d.axis = Some(axis);
                }
                self.status = format!(
                    "eixo {} · Enter confirma · Esc cancela",
                    ["x", "y", "z"][axis].to_uppercase()
                );
            }
            return;
        }
        if self.knife_start.is_some()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.knife_start = None;
            self.knife_end = None;
            self.status = "faca cancelada".into();
        }
        let shift = ui.input(|i| i.modifiers.shift);
        // Shift+A opens the add menu, then plain A selects all.
        if shift && take(egui::Key::A) {
            self.add_menu = Some(
                ui.input(|i| i.pointer.hover_pos())
                    .unwrap_or(egui::pos2(160.0, 160.0)),
            );
            return;
        }
        if take(egui::Key::Tab) {
            if self.scene.mode == ObjectMode::Object {
                self.enter_edit();
            } else {
                self.leave_edit();
            }
        }
        if take(egui::Key::T) {
            self.show_rail = !self.show_rail;
        }
        if take(egui::Key::N) {
            self.show_side = !self.show_side;
        }
        if take(egui::Key::Z) {
            self.shade = self.shade.next();
            self.status = format!("sombreamento: {}", self.shade.label());
            self.touch(false);
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::R))
            && self.scene.mode == ObjectMode::Edit
        {
            self.tool = Tool::LoopCut;
            self.status = "corte em anel: clique numa aresta".into();
        }
        if take(egui::Key::K) {
            self.tool = Tool::Knife;
            self.knife_start = None;
            self.knife_end = None;
            self.status = "faca: arraste uma linha sobre a malha".into();
        }
        // Transform modals work in both modes; Blender's G/R/S.
        if take(egui::Key::G) {
            self.pending = Some(Pending::Transform(Tool::Move));
        }
        if take(egui::Key::R) {
            self.pending = Some(Pending::Transform(Tool::Rotate));
        }
        if take(egui::Key::S) {
            self.pending = Some(Pending::Transform(Tool::Scale));
        }
        if self.scene.mode == ObjectMode::Edit {
            if take(egui::Key::Num1) {
                self.scene.elem = Element::Vertex;
                self.touch_select();
            }
            if take(egui::Key::Num2) {
                self.scene.elem = Element::Edge;
                self.touch_select();
            }
            if take(egui::Key::Num3) {
                self.scene.elem = Element::Face;
                self.touch_select();
            }
            if take(egui::Key::E) {
                self.tool = Tool::Extrude;
                self.pending = Some(Pending::Extrude);
            }
            if take(egui::Key::I) {
                self.tool = Tool::Inset;
                self.pending = Some(Pending::Inset);
            }
            if take(egui::Key::A) {
                if let Some(bm) = self.scene.edit_mesh_mut() {
                    bm.select_all(true);
                }
                self.touch_select();
            }
            if take(egui::Key::X) || take(egui::Key::Delete) {
                self.delete_selected();
            }
            if take(egui::Key::M) {
                self.merge_selected();
            }
            if take(egui::Key::F) {
                self.fill_selected();
            }
        } else {
            if take(egui::Key::X) || take(egui::Key::Delete) {
                self.delete_objects();
            }
            if take(egui::Key::A) {
                for o in &mut self.scene.main.objects {
                    o.selected = true;
                }
                self.scene.main.revision += 1;
                self.touch_select();
            }
        }
        if take(egui::Key::Home) || take(egui::Key::Num0) {
            self.frame();
        }
    }

    fn cancel_drag(&mut self) {
        if self.drag.take().is_some() {
            // Every modal pushed a snapshot before touching anything.
            self.scene.main.undo();
            self.touch(true);
            self.status = "cancelado".into();
        }
    }

    fn delete_selected(&mut self) {
        if self.scene.mode != ObjectMode::Edit {
            self.delete_objects();
            return;
        }
        let has = self
            .scene
            .edit_mesh()
            .map(|bm| !bm.selected_vertices_for(self.elem()).is_empty())
            .unwrap_or(false);
        if !has {
            self.status = "nada selecionado para apagar".into();
            return;
        }
        self.edit("excluir");
        let elem = self.elem();
        if let Some(bm) = self.scene.edit_mesh_mut() {
            bm.delete_selected(elem);
        }
        self.scene.main.touch_geometry();
        self.touch_select();
        self.status = "excluído".into();
    }

    fn delete_objects(&mut self) {
        let ids = self.scene.main.selected_objects();
        if ids.is_empty() {
            return;
        }
        self.scene.main.delete_objects(&ids);
        self.dirty = true;
        self.touch(false);
        self.status = "objeto excluído".into();
    }

    fn merge_selected(&mut self) {
        if self.scene.mode != ObjectMode::Edit {
            return;
        }
        self.edit("juntar vértices");
        if let Some(bm) = self.scene.edit_mesh_mut() {
            bm.merge_selected_verts();
            self.scene.main.touch_geometry();
            self.touch_select();
            self.status = "vértices juntados".into();
        }
    }

    fn fill_selected(&mut self) {
        if self.scene.mode != ObjectMode::Edit {
            return;
        }
        self.edit("preencher");
        let ok = if let Some(bm) = self.scene.edit_mesh_mut() {
            let ok = bm.fill_selected_edges();
            self.scene.main.touch_geometry();
            self.touch_select();
            ok
        } else {
            false
        };
        self.status = if ok {
            "face criada".into()
        } else {
            "selecione um anel de arestas fechado".into()
        };
    }

    fn gizmo(&self, rect: egui::Rect) -> Option<(V3, egui::Pos2, [Option<egui::Pos2>; 3])> {
        let (_, center) = self.selection_center()?;
        let c = self.camera.project(center, rect.width(), rect.height())?;
        let cpos = egui::pos2(rect.left() + c[0], rect.top() + c[1]);
        let len = (self.camera.distance * 0.12).max(0.2);
        let mut ends = [None, None, None];
        for (i, e) in ends.iter_mut().enumerate() {
            let p = center + Self::axis_vec(i) * len;
            if let Some(q) = self.camera.project(p, rect.width(), rect.height()) {
                *e = Some(egui::pos2(rect.left() + q[0], rect.top() + q[1]));
            }
        }
        Some((center, cpos, ends))
    }

    fn gizmo_axis(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<usize> {
        let (_, c, ends) = self.gizmo(rect)?;
        let mut best: Option<(f32, usize)> = None;
        for (i, e) in ends.iter().enumerate() {
            if let Some(e) = e {
                let d = dist_to_segment(pos, c, *e);
                if d < 7.0 && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, i));
                }
            }
        }
        best.map(|(_, i)| i)
    }
}

fn axis_color(axis: usize) -> Color32 {
    match axis {
        0 => Color32::from_rgb(220, 90, 80),
        1 => Color32::from_rgb(90, 190, 110),
        _ => Color32::from_rgb(90, 140, 230),
    }
}

fn prim_glyph(p: Primitive) -> &'static str {
    match p {
        Primitive::Cube | Primitive::Cylinder | Primitive::Cone => icons::SHAPES,
        Primitive::Plane | Primitive::Grid => icons::GRID_2X2,
        Primitive::Sphere | Primitive::Torus | Primitive::Circle => icons::CIRCLE,
    }
}

fn dist_to_segment(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = b - a;
    let ap = p - a;
    let l2 = ab.length_sq();
    if l2 <= 1e-6 {
        return p.distance(a);
    }
    let t = (ap.dot(ab) / l2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

thread_local! {
    static REPAINT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn ui_repaint() {
    REPAINT.with(|r| r.set(true));
}

impl App {
    pub(crate) fn model_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        st.model.dark = p.dark;
        st.model.sync_library(&root);
        st.model.shortcut(ui);
        st.model.poll_render_jobs(ui.ctx());

        // ── a barra de menus do Blender ─────────────────────────────────
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            ui.add_space(2.0);
            crate::studios::chrome::menu(ui, "arquivo", p, |ui| {
                self.model_file_menu(st, ui, p, &root)
            });
            crate::studios::chrome::menu(ui, "editar", p, |ui| self.model_edit_menu(st, ui, p));
            crate::studios::chrome::menu(ui, "adicionar", p, |ui| {
                self.model_add_items(st, ui, p, &root);
            });
            crate::studios::chrome::menu(ui, "render", p, |ui| {
                self.model_render_menu(st, ui, p, &root)
            });
            crate::studios::chrome::menu(ui, "janela", p, |ui| self.model_window_menu(st, ui, p));
            crate::studios::chrome::menu(ui, "ajuda", p, |ui| self.model_help_menu(st, ui, p));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(2.0);
                if kit::icon_button_sized(ui, icons::REDO_2, "Refazer", false, p, 24.0, 13.0)
                    .clicked()
                {
                    st.model.scene.main.redo();
                    st.model.touch(true);
                }
                if kit::icon_button_sized(
                    ui,
                    icons::UNDO_2,
                    "Desfazer (Cmd+Z)",
                    false,
                    p,
                    24.0,
                    13.0,
                )
                .clicked()
                {
                    st.model.scene.main.undo();
                    st.model.touch(true);
                }
                let title = if st.model.dirty {
                    format!("{} *", st.model.name)
                } else {
                    st.model.name.clone()
                };
                ui.label(RichText::new(title).size(10.5).color(p.faint))
                    .on_hover_text(if st.model.dirty {
                        "trabalho não salvo · arquivo › salvar .tmodel"
                    } else {
                        "sem mudanças desde o último save"
                    });
            });
        });

        // ── as abas de workspace ────────────────────────────────────────
        self.model_workspaces(st, ui, p);

        crate::kit::hairline(ui, p);

        // ── o corpo: rail, viewport, outliner + propriedades ─────────────
        let full = ui.available_rect_before_wrap();
        let status_h = 20.0;
        let timeline_h = if st.model.show_timeline { 28.0 } else { 0.0 };
        let body_bottom = (full.max.y - status_h - timeline_h).max(full.min.y + 120.0);
        let rail_w = if st.model.show_rail { 44.0 } else { 0.0 };
        let right_w = if st.model.show_side { 300.0 } else { 0.0 };
        let left = egui::Rect::from_min_max(full.min, egui::pos2(full.min.x + rail_w, body_bottom));
        let right = egui::Rect::from_min_max(
            egui::pos2(full.max.x - right_w, full.min.y),
            egui::pos2(full.max.x, body_bottom),
        );
        let center = egui::Rect::from_min_max(
            egui::pos2(left.max.x, full.min.y),
            egui::pos2(right.min.x, body_bottom),
        );
        if rail_w > 0.0 {
            ui.painter().vline(
                left.max.x + 0.5,
                left.y_range(),
                egui::Stroke::new(1.0_f32, p.border),
            );
        }
        if right_w > 0.0 {
            ui.painter().vline(
                right.min.x - 0.5,
                right.y_range(),
                egui::Stroke::new(1.0_f32, p.border),
            );
        }
        if rail_w > 0.0 {
            self.model_rail(st, ui, left, p);
        }
        if right_w > 0.0 {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(right.shrink2(egui::vec2(10.0, 5.0))),
                |ui| {
                    self.model_panels(st, ui, p, &root);
                },
            );
        }
        self.model_viewport_header(st, ui, center, p);
        let header_h = 32.0;
        let view = egui::Rect::from_min_max(
            egui::pos2(
                center.min.x,
                (center.min.y + header_h).min(center.max.y - 10.0),
            ),
            center.max,
        );
        if st.model.workspace == Workspace::Uv {
            self.model_uv_editor(st, ui, view, p);
        } else if st.model.workspace == Workspace::Render {
            self.model_render_preview(st, ui, view, p);
        } else if st.model.scene.main.objects.is_empty() {
            let shell = ui.interact(
                view,
                egui::Id::unique("model-viewport"),
                Sense::click_and_drag(),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(view), |ui| {
                self.model_viewport(st, ui, view, &shell, p);
            });
            self.model_empty_state(st, ui, view, p, &root);
        } else {
            let shell = ui.interact(
                view,
                egui::Id::unique("model-viewport"),
                Sense::click_and_drag(),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(view), |ui| {
                self.model_viewport(st, ui, view, &shell, p);
            });
        }

        // ── a linha do tempo ────────────────────────────────────────────
        if timeline_h > 0.0 {
            let timeline = egui::Rect::from_min_max(
                egui::pos2(full.min.x, body_bottom),
                egui::pos2(full.max.x, full.max.y - status_h),
            );
            self.model_timeline(st, ui, timeline, p);
        }

        // ── a barra de estado ───────────────────────────────────────────
        let status =
            egui::Rect::from_min_max(egui::pos2(full.min.x, full.max.y - status_h), full.max);
        ui.painter().rect_filled(status, 0.0, p.bg_secondary);
        ui.painter().hline(
            status.x_range(),
            status.top(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(status.shrink2(egui::vec2(8.0, 2.0))),
            |ui| {
                ui.horizontal(|ui| {
                    let mode_label = if st.model.scene.mode == ObjectMode::Edit {
                        format!("editar · {}", st.model.scene.elem.label())
                    } else {
                        "objeto".to_string()
                    };
                    ui.label(RichText::new(mode_label).size(10.5).color(p.faint));
                    if let Some(id) = st.model.active() {
                        if let Some(obj) = st.model.scene.main.object(id) {
                            ui.label(
                                RichText::new(format!("· {}", obj.name))
                                    .size(10.5)
                                    .color(p.muted),
                            );
                        }
                    }
                    let (v, e, f) = st
                        .model
                        .scene
                        .edit_mesh()
                        .or_else(|| {
                            st.model
                                .scene
                                .main
                                .active_object_id()
                                .and_then(|id| st.model.scene.main.object_mesh(id))
                        })
                        .map(|bm| (bm.verts.len(), bm.edges.len(), bm.faces.len()))
                        .unwrap_or((0, 0, 0));
                    ui.label(
                        RichText::new(format!(
                            "· {v} v · {e} a · {f} f · {}",
                            st.model.shade.label()
                        ))
                        .size(10.5)
                        .color(p.faint),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !st.model.status.is_empty() {
                            ui.label(RichText::new(&st.model.status).size(10.5).color(p.muted));
                        }
                        if st.model.scene.main.can_undo() {
                            ui.label(
                                RichText::new(format!(
                                    "desfazer: {}",
                                    st.model.scene.main.undo_label().unwrap_or("")
                                ))
                                .size(10.0)
                                .color(p.faint),
                            );
                        }
                    });
                });
            },
        );
        // errors
        if let Some(e) = st.model.error.take() {
            st.toast = Some(e);
        }
        if let Some(msg) = st.model.notice.take() {
            st.toast = Some(msg);
        }
        if st.model.help {
            egui::Window::new("modelagem · atalhos").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ui.ctx(), |ui| {
                ui.label(
                    RichText::new(
                        "Tab objeto ↔ editar · 1/2/3 vértice/aresta/face\n\
                     G/R/S mover/girar/escalar (X/Y/Z prende o eixo, Enter confirma, Esc cancela)\n\
                     E extrudar · I inset · Ctrl+R corte em anel · K faca (arraste uma linha) · Shift+A adicionar\n\
                     A selecionar tudo · X excluir · M juntar · F preencher · Home enquadrar\n\
                     T barra de ferramentas · N painel lateral · Z sombreamento\n\
                     botão do meio orbita · Shift+botão do meio move a vista · roda aproxima\n\
                     escultura: arraste o pincel sobre a malha (6 pincéis) · uv: projete e arraste os vértices\n\
                     animação: playhead + inserir chave grava posição/rotação/escala no quadro\n\
                     render: configure resolução/AA/fundo, renderize a prévia e salve o PNG",
                    )
                    .size(12.0)
                    .color(p.text),
                );
                ui.add_space(6.0);
                ui.label(RichText::new("A linha do tempo avalia as chaves de transform de cada objeto (24 fps).").size(10.5).color(p.faint));
                if ui.button("fechar").clicked() {
                    st.model.help = false;
                }
            });
        }
        if st.model.add_menu.is_some() {
            self.model_add_popup(st, ui, p, &root);
        }
        // A drag is one undo step: close the gate when the hand (and the
        // field) let go. While a slider is held or a field keeps focus, the
        // gesture stays open and no new snapshot is pushed.
        let holding =
            ui.input(|i| i.pointer.any_down()) || ui.ctx().memory(|m| m.focused().is_some());
        if !holding {
            st.model.end_gesture();
        }
        // repaint while a drag is live or the playhead is running
        let touched = REPAINT.with(|r| r.replace(false));
        if st.model.drag.is_some()
            || touched
            || st.model.playing
            || st.model.knife_start.is_some()
            || st.model.preview_job.is_some()
            || st.model.save_job.is_some()
        {
            ui.ctx().request_repaint();
        }
    }

    /// The workspace tabs: the ones the engine honours are ink; the rest are
    /// faint and say "em breve" instead of opening a hollow screen.
    fn model_workspaces(&mut self, st: &mut Studio, ui: &mut egui::Ui, p: crate::theme::Palette) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.add_space(2.0);
            for ws in Workspace::ALL {
                let on = st.model.workspace == ws;
                let available = ws.available();
                let job = egui::text::LayoutJob::single_section(
                    ws.label().to_string(),
                    egui::TextFormat {
                        font_id: if on {
                            kit::medium(12.0)
                        } else {
                            egui::FontId::proportional(12.0)
                        },
                        color: if on {
                            p.text
                        } else if available {
                            p.muted
                        } else {
                            p.faint
                        },
                        ..Default::default()
                    },
                );
                let g = ui.fonts_mut(|f| f.layout_job(job));
                let (rect, r) = ui.allocate_exact_size(
                    egui::vec2(g.size().x + 22.0, 30.0),
                    if available {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                if on {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            rect.min + egui::vec2(0.0, 4.0),
                            rect.max - egui::vec2(0.0, 4.0),
                        ),
                        7.0,
                        p.bg_hover,
                    );
                    ui.painter().hline(
                        rect.x_range().shrink(7.0),
                        rect.bottom() - 1.0,
                        egui::Stroke::new(1.5_f32, p.accent),
                    );
                } else if r.hovered() && available {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            rect.min + egui::vec2(0.0, 4.0),
                            rect.max - egui::vec2(0.0, 4.0),
                        ),
                        7.0,
                        p.bg_secondary,
                    );
                }
                ui.painter()
                    .galley(rect.center() - g.size() / 2.0, g, p.text);
                if !available {
                    r.on_hover_text(format!("{} · em breve", ws.label()));
                } else if r.clicked() && !on {
                    st.model.set_workspace(ws);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                let n = st.model.scene.main.objects.len();
                ui.label(
                    RichText::new(format!(
                        "cena · {n} objeto{}",
                        if n == 1 { "" } else { "s" }
                    ))
                    .size(10.0)
                    .color(p.faint),
                );
            });
        });
    }

    /// The left tool rail: Blender's working tools, including the knife
    /// (plane cut by a dragged screen line), plus the measure tool.
    fn model_rail(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        p: crate::theme::Palette,
    ) {
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(3.0, 6.0))),
            |ui| {
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.add_space(2.0);
                    for t in Tool::ALL {
                        let sel = st.model.tool == t;
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(36.0, 32.0), Sense::click());
                        if sel {
                            ui.painter().rect_filled(r, 7.0, p.bg_hover);
                            ui.painter().rect_stroke(
                                r,
                                7.0,
                                egui::Stroke::new(1.0_f32, p.border_strong),
                                egui::StrokeKind::Inside,
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 7.0, p.bg_secondary);
                        }
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            t.glyph(),
                            kit::icon_font(15.0),
                            if sel { p.text } else { p.muted },
                        );
                        if resp.on_hover_text(t.tip()).clicked() {
                            st.model.tool = t;
                            if t == Tool::Measure {
                                st.model.measure = None;
                                st.model.status =
                                    "medir: clique em dois pontos da superfície".into();
                            }
                        }
                    }
                    ui.add_space(5.0);
                    ui.separator();
                    ui.add_space(4.0);
                    if kit::icon_button_sized(
                        ui,
                        icons::PLUS,
                        "Adicionar (Shift+A)",
                        false,
                        p,
                        32.0,
                        15.0,
                    )
                    .clicked()
                    {
                        st.model.add_menu = Some(ui.next_widget_position());
                    }
                    if kit::icon_button_sized(
                        ui,
                        icons::TRASH_2,
                        "Excluir (X)",
                        false,
                        p,
                        32.0,
                        15.0,
                    )
                    .clicked()
                    {
                        st.model.delete_selected();
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        ui.add_space(4.0);
                        if kit::icon_button_sized(
                            ui,
                            icons::CIRCLE_HELP,
                            "Atalhos",
                            false,
                            p,
                            30.0,
                            14.0,
                        )
                        .clicked()
                        {
                            st.model.help = !st.model.help;
                        }
                        if kit::icon_button_sized(
                            ui,
                            icons::FOCUS,
                            "Enquadrar (Home)",
                            false,
                            p,
                            30.0,
                            14.0,
                        )
                        .clicked()
                        {
                            st.model.frame();
                        }
                    });
                });
            },
        );
    }

    /// The viewport strip: object/edit mode, the mesh menu, snapping, the
    /// shading selector and the camera/light shortcuts.
    fn model_viewport_header(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        center: egui::Rect,
        p: crate::theme::Palette,
    ) {
        let header = egui::Rect::from_min_max(
            center.min,
            egui::pos2(center.max.x, (center.min.y + 32.0).min(center.max.y)),
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(header.shrink2(egui::vec2(6.0, 3.0))),
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let sel = if st.model.scene.mode == ObjectMode::Edit {
                        1
                    } else {
                        0
                    };
                    if let Some(i) = kit::segmented(ui, &[("", "objeto"), ("", "editar")], sel, p) {
                        if i == 1 && sel == 0 {
                            st.model.enter_edit();
                        } else if i == 0 && sel == 1 {
                            st.model.leave_edit();
                        }
                    }
                    if st.model.scene.mode == ObjectMode::Edit {
                        let elems = [("", "vértice"), ("", "aresta"), ("", "face")];
                        let es = match st.model.scene.elem {
                            Element::Vertex => 0,
                            Element::Edge => 1,
                            Element::Face => 2,
                        };
                        if let Some(i) = kit::segmented(ui, &elems, es, p) {
                            let e = [Element::Vertex, Element::Edge, Element::Face][i];
                            if e != st.model.scene.elem {
                                if let Some(bm) = st.model.scene.edit_mesh_mut() {
                                    bm.promote_selection(e);
                                }
                                st.model.scene.elem = e;
                                st.model.touch_select();
                            }
                        }
                    }
                    if st.model.workspace == Workspace::Sculpt {
                        for b in SculptBrush::ALL {
                            if kit::chip(ui, None, b.label(), st.model.sculpt.brush == b, p)
                                .clicked()
                            {
                                st.model.sculpt.brush = b;
                                st.model.status = format!(
                                    "escultura · {} · raio {:.2} · força {:.2}",
                                    b.label(),
                                    st.model.sculpt.radius,
                                    st.model.sculpt.strength
                                );
                            }
                        }
                        ui.add(
                            egui::Slider::new(&mut st.model.sculpt.radius, 0.05..=3.0)
                                .show_value(false)
                                .text("raio"),
                        );
                        ui.add(
                            egui::Slider::new(&mut st.model.sculpt.strength, 0.05..=1.0)
                                .show_value(false)
                                .text("força"),
                        );
                    }
                    crate::studios::chrome::menu(ui, "malha", p, |ui| {
                        self.model_mesh_menu(st, ui, p)
                    });
                    if kit::chip(ui, None, "snap", st.model.snap, p).clicked() {
                        st.model.snap = !st.model.snap;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(2.0);
                        if kit::icon_button_sized(
                            ui,
                            icons::SUN,
                            "Adicionar luz",
                            false,
                            p,
                            24.0,
                            13.0,
                        )
                        .clicked()
                        {
                            st.model.add_light();
                        }
                        if kit::icon_button_sized(
                            ui,
                            icons::IMAGE,
                            "Adicionar câmera",
                            false,
                            p,
                            24.0,
                            13.0,
                        )
                        .clicked()
                        {
                            st.model.add_camera();
                        }
                        if kit::icon_button_sized(
                            ui,
                            icons::GRID_2X2,
                            "Grade",
                            st.model.show_grid,
                            p,
                            24.0,
                            13.0,
                        )
                        .clicked()
                        {
                            st.model.show_grid = !st.model.show_grid;
                            st.model.touch(false);
                        }
                        let shade_sel = match st.model.shade {
                            Shade::Solid => 0,
                            Shade::Wire => 1,
                            Shade::Material => 2,
                        };
                        // right-to-left layout reverses the row: build it
                        // backwards so the eye reads sólido · wireframe · material.
                        if let Some(i) = kit::segmented(
                            ui,
                            &[("", "material"), ("", "wireframe"), ("", "sólido")],
                            2 - shade_sel,
                            p,
                        ) {
                            st.model.shade = [Shade::Material, Shade::Wire, Shade::Solid][i];
                            st.model.touch(false);
                        }
                    });
                });
            },
        );
        ui.painter().hline(
            header.x_range(),
            header.bottom() + 0.5,
            egui::Stroke::new(1.0_f32, p.border),
        );
    }

    /// The empty scene's start card: a real "General" (cube, camera, light),
    /// a file, and the primitives one by one.
    fn model_empty_state(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        view: egui::Rect,
        p: crate::theme::Palette,
        root: &Path,
    ) {
        let card = egui::Rect::from_center_size(view.center(), egui::vec2(500.0, 306.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(card), |ui| {
            egui::Frame::new()
                .fill(p.bg)
                .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
                .corner_radius(12.0)
                .inner_margin(18.0)
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("nova cena")
                                .font(kit::serif(24.0))
                                .color(p.text),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("o cubo, a câmera e a luz do começo — ou uma primitiva.")
                                .size(11.5)
                                .color(p.muted),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let w = 430.0;
                            ui.add_space((ui.available_width() - w).max(0.0) * 0.5);
                            if kit::primary(ui, "nova cena", p).clicked() {
                                st.model.new_scene();
                            }
                            if kit::button(ui, Some(icons::FOLDER_OPEN), "abrir .tmodel…", p)
                                .clicked()
                            {
                                if let Some(f) = rfd::FileDialog::new()
                                    .add_filter("techne model", &["tmodel"])
                                    .set_directory(root)
                                    .pick_file()
                                {
                                    match st.model.open(&f) {
                                        Ok(()) => {
                                            st.model.rel = f
                                                .strip_prefix(root)
                                                .ok()
                                                .map(|p| p.to_string_lossy().replace('\\', "/"));
                                            st.toast =
                                                Some(format!("modelo aberto: {}", f.display()));
                                        }
                                        Err(e) => st.model.error = Some(e),
                                    }
                                }
                            }
                        });
                        ui.add_space(12.0);
                        kit::hairline(ui, p);
                        ui.add_space(10.0);
                        ui.label(RichText::new("primitivas").size(10.5).color(p.faint));
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            for prim in [
                                Primitive::Cube,
                                Primitive::Sphere,
                                Primitive::Plane,
                                Primitive::Cylinder,
                                Primitive::Cone,
                                Primitive::Torus,
                            ] {
                                if kit::button(ui, Some(prim_glyph(prim)), prim.label(), p)
                                    .clicked()
                                {
                                    st.model.add_primitive(prim);
                                }
                            }
                        });
                    });
                });
        });
    }

    /// The timeline: a real playhead over a 250-frame ruler. There is no
    /// keyframe evaluation yet, so moving it changes the frame number only —
    /// the gap is written down instead of faked.
    /// The timeline: a 250-frame ruler at 24 fps whose playhead evaluates the
    /// objects' keyframe tracks into their transforms. The diamond button
    /// inserts a key for the active object at the playhead; the diamonds on
    /// the ruler are its keys (click one to jump there).
    fn model_timeline(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        p: crate::theme::Palette,
    ) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, p.bg_secondary);
        painter.hline(
            rect.x_range(),
            rect.top(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        if st.model.playing {
            let dt = ui.ctx().input(|i| i.stable_dt).min(0.1);
            st.model.play_accum += dt * FPS;
            let step = st.model.play_accum.floor() as i32;
            if step > 0 {
                st.model.play_accum -= step as f32;
                st.model.frame = (st.model.frame - 1 + step) % LAST_FRAME + 1;
                st.model.apply_frame();
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        let play = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 8.0, rect.center().y - 9.0),
            egui::vec2(18.0, 18.0),
        );
        let pr = ui.interact(play, egui::Id::unique("model-play"), Sense::click());
        painter.rect_filled(
            play,
            5.0,
            if pr.hovered() {
                p.bg_hover
            } else {
                Color32::TRANSPARENT
            },
        );
        painter.text(
            play.center(),
            egui::Align2::CENTER_CENTER,
            if st.model.playing {
                icons::PAUSE
            } else {
                icons::PLAY
            },
            kit::icon_font(13.0),
            p.text,
        );
        if pr
            .on_hover_text(if st.model.playing {
                "Pausar"
            } else {
                "Tocar a animação (24 fps)"
            })
            .clicked()
        {
            st.model.playing = !st.model.playing;
            st.model.play_accum = 0.0;
        }
        painter.text(
            egui::pos2(rect.left() + 32.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            format!("quadro {}", st.model.frame),
            egui::FontId::monospace(10.0),
            p.muted,
        );
        // key button: insert (or replace) the active object's key at the playhead
        let keyb = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 102.0, rect.center().y - 9.0),
            egui::vec2(18.0, 18.0),
        );
        let kr = ui.interact(keyb, egui::Id::unique("model-key"), Sense::click());
        let has_key = st
            .model
            .active()
            .and_then(|id| st.model.scene.main.object(id))
            .is_some_and(|o| o.anim.key_at(st.model.frame_time()).is_some());
        painter.rect_filled(
            keyb,
            5.0,
            if kr.hovered() {
                p.bg_hover
            } else {
                Color32::TRANSPARENT
            },
        );
        painter.text(
            keyb.center(),
            egui::Align2::CENTER_CENTER,
            icons::DIAMOND,
            kit::icon_font(11.0),
            if has_key { p.accent_strong } else { p.muted },
        );
        if kr
            .on_hover_text(if has_key {
                "chave neste quadro · clique para substituir"
            } else {
                "inserir chave do objeto ativo neste quadro"
            })
            .clicked()
        {
            st.model.key_active();
        }
        let ruler = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 130.0, rect.top() + 7.0),
            egui::pos2(rect.right() - 168.0, rect.bottom() - 7.0),
        );
        painter.rect_filled(ruler, 3.0, p.code_bg);
        for k in 0..=10 {
            let t = k as f32 / 10.0;
            let x = egui::lerp(ruler.x_range(), t);
            let major = k % 5 == 0;
            painter.vline(
                x,
                egui::Rangef::new(
                    ruler.top() + 2.0,
                    ruler.top() + if major { 8.0 } else { 5.0 },
                ),
                egui::Stroke::new(1.0_f32, p.faint),
            );
            if major {
                let f = 1 + (t * (LAST_FRAME - 1) as f32) as i32;
                painter.text(
                    egui::pos2(x + 3.0, ruler.top() + 2.0),
                    egui::Align2::LEFT_TOP,
                    f.to_string(),
                    egui::FontId::monospace(8.0),
                    p.faint,
                );
            }
        }
        let tick = |t: f32| egui::lerp(ruler.x_range(), t.clamp(0.0, 1.0));
        let to_t = |time: f32| (time * FPS / (LAST_FRAME - 1) as f32).clamp(0.0, 1.0);
        let keys: Vec<(f32, Interp)> = st
            .model
            .active()
            .and_then(|id| st.model.scene.main.object(id))
            .map(|o| o.anim.keys.iter().map(|k| (k.time, k.interp)).collect())
            .unwrap_or_default();
        let rr = ui.interact(
            ruler,
            egui::Id::unique("model-ruler"),
            Sense::click_and_drag(),
        );
        if let Some(pos) = ui.ctx().input(|i| i.pointer.interact_pos()) {
            if rr.dragged() || rr.clicked() {
                // a click near a diamond jumps to that key; a drag scrubs
                let near = keys
                    .iter()
                    .find(|(time, _)| (tick(to_t(*time)) - pos.x).abs() < 7.0)
                    .map(|(time, _)| *time);
                let new_frame = match near {
                    Some(time) if !rr.dragged() => 1 + (time * FPS).round() as i32,
                    _ => {
                        1 + (((pos.x - ruler.left()) / ruler.width().max(1.0)).clamp(0.0, 1.0)
                            * (LAST_FRAME - 1) as f32)
                            .round() as i32
                    }
                };
                let new_frame = new_frame.clamp(1, LAST_FRAME);
                if new_frame != st.model.frame {
                    st.model.frame = new_frame;
                    st.model.playing = false;
                    st.model.apply_frame();
                }
            }
        }
        rr.on_hover_text(
            "a régua navega quadros e avalia as chaves; clique num losango para ir à chave",
        );
        for (time, interp) in &keys {
            let c = egui::pos2(tick(to_t(*time)), ruler.center().y);
            let r = 4.0;
            let col = match interp {
                Interp::Linear => p.accent_strong,
                Interp::Ease => Color32::from_rgb(230, 170, 80),
                Interp::Constant => p.muted,
                Interp::Bezier => Color32::from_rgb(180, 120, 230),
            };
            let fill = if (st.model.frame_time() - *time).abs() < 0.5 / FPS {
                p.text
            } else {
                col
            };
            painter.add(egui::Shape::convex_polygon(
                vec![
                    c + egui::vec2(0.0, -r),
                    c + egui::vec2(r, 0.0),
                    c + egui::vec2(0.0, r),
                    c + egui::vec2(-r, 0.0),
                ],
                fill,
                egui::Stroke::NONE,
            ));
        }
        let x = tick((st.model.frame - 1) as f32 / (LAST_FRAME - 1) as f32);
        painter.vline(
            x,
            ruler.y_range(),
            egui::Stroke::new(1.5_f32, p.accent_strong),
        );
        painter.circle_filled(egui::pos2(x, ruler.top()), 3.0, p.accent_strong);
        let total = st.model.scene.main.key_count();
        let label = if keys.is_empty() {
            format!("24 fps · sem chaves · {total} na cena")
        } else {
            format!("24 fps · {} chave(s) · {total} na cena", keys.len())
        };
        painter.text(
            egui::pos2(rect.right() - 8.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            label,
            egui::FontId::proportional(9.5),
            p.faint,
        );
    }

    // ── menus ────────────────────────────────────────────────────────────

    fn model_file_menu(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
        root: &Path,
    ) {
        if kit::menu_item(ui, icons::FILE_PLUS, "novo modelo", p) {
            st.model.new_scene();
        }
        if kit::menu_item(ui, icons::FOLDER_OPEN, "abrir .tmodel…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("techne model", &["tmodel"])
                .set_directory(root)
                .pick_file()
            {
                match st.model.open(&f) {
                    Ok(()) => {
                        st.model.rel = f
                            .strip_prefix(root)
                            .ok()
                            .map(|p| p.to_string_lossy().replace('\\', "/"));
                        st.toast = Some(format!("modelo aberto: {}", f.display()));
                    }
                    Err(e) => st.model.error = Some(e),
                }
            }
        }
        if kit::menu_item(ui, icons::UPLOAD, "importar glTF/GLB…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("glTF", &["gltf", "glb"])
                .set_directory(root)
                .pick_file()
            {
                match st.model.add_from_gltf(&f) {
                    Ok(n) => {
                        st.toast = Some(format!("glTF importado: {n} objeto(s) · {}", f.display()))
                    }
                    Err(e) => st.model.error = Some(e),
                }
            }
        }
        if kit::menu_item(ui, icons::SAVE, "salvar .tmodel…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("techne model", &["tmodel"])
                .set_directory(root.join("Modelos"))
                .set_file_name(format!("{}.tmodel", st.model.name))
                .save_file()
            {
                match st.model.save(&f) {
                    Ok(()) => {
                        st.model.rel = f
                            .strip_prefix(root)
                            .ok()
                            .map(|p| p.to_string_lossy().replace('\\', "/"));
                        st.toast = Some(format!("modelo salvo: {}", f.display()));
                    }
                    Err(e) => st.model.error = Some(e),
                }
            }
        }
        kit::menu_sep(ui, p);
        if kit::menu_item(ui, icons::DOWNLOAD, "exportar OBJ…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("Wavefront OBJ", &["obj"])
                .set_directory(root.join("Modelos"))
                .set_file_name(format!("{}.obj", st.model.name))
                .save_file()
            {
                match io::export_obj(&st.model.scene.main, &f) {
                    Ok(()) => st.toast = Some(format!("OBJ salvo: {}", f.display())),
                    Err(e) => st.model.error = Some(e),
                }
            }
        }
        if kit::menu_item(ui, icons::DOWNLOAD, "exportar STL…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("STL", &["stl"])
                .set_directory(root.join("Modelos"))
                .set_file_name(format!("{}.stl", st.model.name))
                .save_file()
            {
                match io::export_stl(&st.model.scene.main, &f, false) {
                    Ok(()) => st.toast = Some(format!("STL salvo: {}", f.display())),
                    Err(e) => st.model.error = Some(e),
                }
            }
        }
        if kit::menu_item(ui, icons::DOWNLOAD, "exportar GLB…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("glTF Binary", &["glb"])
                .set_directory(root.join("Modelos"))
                .set_file_name(format!("{}.glb", st.model.name))
                .save_file()
            {
                match gltf::export_glb(&st.model.scene.main, &f) {
                    Ok(()) => st.toast = Some(format!("GLB salvo: {}", f.display())),
                    Err(e) => st.model.error = Some(e),
                }
            }
        }
    }

    fn model_edit_menu(&mut self, st: &mut Studio, ui: &mut egui::Ui, p: crate::theme::Palette) {
        if kit::menu_entry(
            ui,
            icons::UNDO_2,
            "desfazer",
            "Cmd+Z",
            st.model.scene.main.can_undo(),
            false,
            p,
        ) {
            st.model.scene.main.undo();
            st.model.touch(true);
        }
        if kit::menu_entry(
            ui,
            icons::REDO_2,
            "refazer",
            "Cmd+Shift+Z",
            st.model.scene.main.can_redo(),
            false,
            p,
        ) {
            st.model.scene.main.redo();
            st.model.touch(true);
        }
        kit::menu_sep(ui, p);
        if kit::menu_item(ui, icons::COPY, "duplicar objeto", p) {
            if let Some(id) = st.model.scene.main.active_object_id() {
                if let Some(new) = st.model.scene.main.duplicate_object(id) {
                    st.model.scene.main.select_only(new);
                    st.model.dirty = true;
                }
            }
            st.model.touch(false);
        }
        if kit::menu_item(ui, icons::TRASH_2, "apagar", p) {
            st.model.delete_selected();
        }
        if kit::menu_item(ui, icons::SQUARE_DASHED, "selecionar tudo", p) {
            if st.model.scene.mode == ObjectMode::Edit {
                if let Some(bm) = st.model.scene.edit_mesh_mut() {
                    bm.select_all(true);
                }
                st.model.touch_select();
            } else {
                for o in &mut st.model.scene.main.objects {
                    o.selected = true;
                }
                st.model.scene.main.revision += 1;
                st.model.touch_select();
            }
        }
        if kit::menu_item(ui, icons::REFRESH_CW, "alternar objeto / editar", p) {
            if st.model.scene.mode == ObjectMode::Object {
                st.model.enter_edit();
            } else {
                st.model.leave_edit();
            }
        }
        kit::menu_sep(ui, p);
        ui.label(RichText::new("MALHA").font(kit::medium(9.0)).color(p.faint));
        if kit::menu_item(ui, icons::GRID_2X2, "subdividir faces", p) {
            st.model.subdivide();
        }
        if kit::menu_item(ui, icons::MERGE, "juntar vértices", p) {
            st.model.merge_selected();
        }
        if kit::menu_item(ui, icons::SQUARE, "preencher arestas", p) {
            st.model.fill_selected();
        }
        if kit::menu_item(ui, icons::REFRESH_CW, "recalcular normais", p) {
            st.model.recalc_normals();
        }
        if kit::menu_item(ui, icons::SPLIT, "inverter normais", p) {
            st.model.flip_normals();
        }
    }

    /// The add entries shared by the "adicionar" menu and the Shift+A popup.
    fn model_add_items(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
        root: &Path,
    ) -> bool {
        let mut added = false;
        for prim in Primitive::ALL {
            if kit::menu_item(ui, prim_glyph(prim), prim.label(), p) {
                st.model.add_primitive(prim);
                added = true;
            }
        }
        kit::menu_sep(ui, p);
        if kit::menu_item(ui, icons::IMAGE, "câmera", p) {
            st.model.add_camera();
            added = true;
        }
        if kit::menu_item(ui, icons::SUN, "luz", p) {
            st.model.add_light();
            added = true;
        }
        if kit::menu_item(ui, icons::PLUS, "vazio", p) {
            let id = st.model.scene.main.add_empty("vazio", v3(0.0, 0.0, 0.0));
            st.model.scene.main.select_only(id);
            st.model.touch(false);
            added = true;
        }
        if kit::menu_item(ui, icons::UPLOAD, "importar OBJ…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("Wavefront OBJ", &["obj"])
                .set_directory(root)
                .pick_file()
            {
                match st.model.add_from_obj(&f) {
                    Ok(()) => st.toast = Some(format!("OBJ importado: {}", f.display())),
                    Err(e) => st.model.error = Some(e),
                }
            }
            added = true;
        }
        if kit::menu_item(ui, icons::UPLOAD, "importar glTF/GLB…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("glTF", &["gltf", "glb"])
                .set_directory(root)
                .pick_file()
            {
                match st.model.add_from_gltf(&f) {
                    Ok(n) => {
                        st.toast = Some(format!("glTF importado: {n} objeto(s) · {}", f.display()))
                    }
                    Err(e) => st.model.error = Some(e),
                }
            }
            added = true;
        }
        kit::menu_sep(ui, p);
        if kit::menu_item(
            ui,
            icons::SHAPES,
            &format!("malha de renda ({:.0} mm)", st.lace.spec.width_mm),
            p,
        ) {
            st.lace.ensure();
            if let Some(doc) = st.lace.doc.as_ref() {
                let name = format!("renda {}", st.lace.spec.style.label().to_lowercase());
                let doc = doc.clone();
                st.model.insert_lace(&doc, &name);
            }
            added = true;
        }
        // The cloth recipe kept from the old popover: style, fabric and drape.
        kit::menu_sep(ui, p);
        ui.label(
            RichText::new("TECIDO")
                .font(kit::medium(9.0))
                .color(p.faint),
        );
        let mut style = st.lace.spec.style;
        egui::ComboBox::from_id_salt("model-add-cloth-style")
            .width(170.0)
            .selected_text(style.label())
            .show_ui(ui, |ui| {
                for s in Style::ALL {
                    ui.selectable_value(&mut style, s, s.label());
                }
            });
        if style != st.lace.spec.style {
            st.lace.spec.set_style(style);
        }
        let mut fabric = st.lace.spec.fabric;
        egui::ComboBox::from_id_salt("model-add-cloth-fabric")
            .width(170.0)
            .selected_text(fabric.label())
            .show_ui(ui, |ui| {
                for f in Fabric::ALL {
                    ui.selectable_value(&mut fabric, f, f.label());
                }
            });
        if fabric != st.lace.spec.fabric {
            st.lace.spec.fabric = fabric;
            st.lace.spec.apply_fabric_drape();
        }
        ui.add(egui::Slider::new(&mut st.lace.spec.fold_amp_mm, 0.0..=55.0).text("dobra mm"));
        ui.add(egui::Slider::new(&mut st.lace.spec.fold_freq, 0.3..=6.0).text("frequência"));
        if kit::menu_item(ui, icons::FEATHER, "criar pano com renda", p) {
            st.lace.ensure();
            if let Some(doc) = st.lace.doc.as_ref() {
                let doc = doc.clone();
                st.model.insert_cloth_with_lace(&doc, "tecido");
            }
            added = true;
        }
        added
    }

    fn model_add_popup(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
        root: &Path,
    ) {
        let Some(pos) = st.model.add_menu else { return };
        let mut chosen = false;
        let area = egui::Area::new(egui::Id::unique("model-add-popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos);
        let inner = area.show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(p.bg)
                .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
                .corner_radius(10.0)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_min_width(190.0);
                    chosen = self.model_add_items(st, ui, p, root);
                });
        });
        let esc = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        let click = ui.ctx().input(|i| i.pointer.any_click());
        let inside = ui
            .ctx()
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|q| inner.response.rect.contains(q));
        if chosen || esc || (click && !inside) {
            st.model.add_menu = None;
        }
    }

    fn model_mesh_menu(&mut self, st: &mut Studio, ui: &mut egui::Ui, p: crate::theme::Palette) {
        if kit::menu_item(ui, icons::GRID_2X2, "subdividir faces", p) {
            st.model.subdivide();
        }
        if kit::menu_item(ui, icons::MERGE, "juntar vértices", p) {
            st.model.merge_selected();
        }
        if kit::menu_item(ui, icons::SQUARE, "preencher arestas", p) {
            st.model.fill_selected();
        }
        if kit::menu_item(ui, icons::COPY, "duplicar objeto", p) {
            if let Some(id) = st.model.scene.main.active_object_id() {
                if let Some(new) = st.model.scene.main.duplicate_object(id) {
                    st.model.scene.main.select_only(new);
                    st.model.dirty = true;
                }
            }
            st.model.touch(false);
        }
        kit::menu_sep(ui, p);
        if kit::menu_item(ui, icons::REFRESH_CW, "recalcular normais", p) {
            st.model.recalc_normals();
        }
        if kit::menu_item(ui, icons::SPLIT, "inverter normais", p) {
            st.model.flip_normals();
        }
        if kit::menu_item(ui, icons::REFRESH_CW, "inverter seleção", p) {
            st.model.invert_selection();
        }
    }

    fn model_render_menu(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
        root: &Path,
    ) {
        if kit::menu_item(ui, icons::IMAGE, "salvar quadro (PNG)…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("PNG", &["png"])
                .set_directory(root.join("Modelos"))
                .set_file_name(format!("{}.png", st.model.name))
                .save_file()
            {
                match st.model.save_png(&f) {
                    Ok(()) => st.toast = Some(format!("quadro salvo: {}", f.display())),
                    Err(e) => st.model.error = Some(e),
                }
            }
        }
        kit::menu_entry(ui, icons::FILM, "renderizar animação", "", false, false, p);
        kit::menu_sep(ui, p);
        if kit::menu_item(ui, icons::DOWNLOAD, "exportar OBJ…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("Wavefront OBJ", &["obj"])
                .set_directory(root.join("Modelos"))
                .set_file_name(format!("{}.obj", st.model.name))
                .save_file()
            {
                match io::export_obj(&st.model.scene.main, &f) {
                    Ok(()) => st.toast = Some(format!("OBJ salvo: {}", f.display())),
                    Err(e) => st.model.error = Some(e),
                }
            }
        }
        if kit::menu_item(ui, icons::DOWNLOAD, "exportar STL…", p) {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("STL", &["stl"])
                .set_directory(root.join("Modelos"))
                .set_file_name(format!("{}.stl", st.model.name))
                .save_file()
            {
                match io::export_stl(&st.model.scene.main, &f, false) {
                    Ok(()) => st.toast = Some(format!("STL salvo: {}", f.display())),
                    Err(e) => st.model.error = Some(e),
                }
            }
        }
    }

    fn model_window_menu(&mut self, st: &mut Studio, ui: &mut egui::Ui, p: crate::theme::Palette) {
        if kit::menu_check(ui, st.model.show_rail, "barra de ferramentas (T)", p) {
            st.model.show_rail = !st.model.show_rail;
        }
        if kit::menu_check(ui, st.model.show_side, "painel lateral (N)", p) {
            st.model.show_side = !st.model.show_side;
        }
        if kit::menu_check(ui, st.model.show_timeline, "linha do tempo", p) {
            st.model.show_timeline = !st.model.show_timeline;
        }
        kit::menu_sep(ui, p);
        if kit::menu_check(ui, st.model.show_grid, "grade", p) {
            st.model.show_grid = !st.model.show_grid;
            st.model.touch(false);
        }
        if kit::menu_check(ui, st.model.show_axes, "eixos", p) {
            st.model.show_axes = !st.model.show_axes;
            st.model.touch(false);
        }
        if kit::menu_check(ui, st.model.wire, "fios sobre o sólido", p) {
            st.model.wire = !st.model.wire;
            st.model.touch(false);
        }
        if kit::menu_check(ui, st.model.camera.ortho, "vista ortográfica", p) {
            st.model.camera.ortho = !st.model.camera.ortho;
            st.model.touch(false);
        }
        kit::menu_sep(ui, p);
        if kit::menu_item(ui, icons::SETTINGS_2, "reiniciar layout", p) {
            st.model.reset_layout();
        }
    }

    fn model_help_menu(&mut self, st: &mut Studio, ui: &mut egui::Ui, p: crate::theme::Palette) {
        if kit::menu_item(ui, icons::CIRCLE_HELP, "atalhos", p) {
            st.model.help = true;
        }
        if kit::menu_item(ui, icons::INFO, "sobre a modelagem", p) {
            st.model.status = "BMesh + modificadores + rasterizador de software · a casca segue o blender, o motor é nosso".into();
        }
    }

    fn model_viewport(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        resp: &egui::Response,
        p: crate::theme::Palette,
    ) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, p.code_bg);
        // reference picture behind the 3D
        if st.model.show_reference {
            if let Some(r) = &st.model.reference {
                let avail = rect.shrink(12.0);
                let k = (avail.width() / r.w as f32).min(avail.height() / r.h as f32);
                let dst = egui::Rect::from_center_size(
                    avail.center(),
                    egui::vec2(r.w as f32 * k, r.h as f32 * k),
                );
                painter.image(
                    r.tex.id(),
                    dst,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::from_white_alpha((st.model.ref_opacity.clamp(0.0, 1.0) * 255.0) as u8),
                );
            }
        }
        // camera interactions (middle / alt) first
        let (alt, shift) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
        let pointer = ui.input(|i| i.pointer.interact_pos());
        if let Some(pos) = pointer {
            st.model.begin_pending(pos, rect);
        }
        let modal = st.model.modal_active();
        if modal {
            if let Some(pos) = pointer {
                st.model.update_drag(pos, rect);
            }
        }
        let scroll = if resp.hovered() {
            ui.input(|i| i.smooth_scroll_delta.y)
        } else {
            0.0
        };
        if scroll.abs() > 0.1 {
            let k = if scroll > 0.0 { 0.9 } else { 1.1 };
            st.model.camera.distance = (st.model.camera.distance * k).clamp(0.1, 500.0);
            st.model.touch(false);
        }
        let sculpting =
            st.model.workspace == Workspace::Sculpt && st.model.scene.mode == ObjectMode::Object;
        let knifing = st.model.tool == Tool::Knife
            && st.model.workspace != Workspace::Sculpt
            && st.model.workspace != Workspace::Render;
        if resp.dragged_by(egui::PointerButton::Middle)
            || (resp.dragged_by(egui::PointerButton::Primary) && alt)
        {
            let d = resp.drag_delta();
            if shift {
                let inv = st.model.camera.view().inv_rigid();
                let right = inv.dir(v3(1.0, 0.0, 0.0)).norm();
                let up = inv.dir(v3(0.0, 1.0, 0.0)).norm();
                let s = st.model.camera.distance * 0.002;
                st.model.camera.target += right * (-d.x * s) + up * (d.y * s);
            } else {
                st.model.camera.yaw -= d.x * 0.008;
                st.model.camera.pitch = (st.model.camera.pitch + d.y * 0.006).clamp(-1.45, 1.45);
            }
            st.model.touch(false);
        } else if sculpting {
            // sculpt workspace: a primary drag dabs the active mesh; one stroke
            // is one undo step (opened by the first dab, closed on release).
            if resp.drag_started_by(egui::PointerButton::Primary) && !alt && !modal {
                if let Some(pos) = pointer {
                    st.model.sculpt_last = Some(pos);
                    st.model.sculpt_active = false;
                    if st.model.sculpt_dab(pos, rect, V3::default(), true) > 0 {
                        st.model.sculpt_active = true;
                    }
                }
            } else if resp.dragged_by(egui::PointerButton::Primary)
                && !alt
                && !modal
                && st.model.sculpt_active
            {
                if let Some(pos) = pointer {
                    if st
                        .model
                        .sculpt_last
                        .is_none_or(|last| pos.distance(last) > 0.5)
                    {
                        let drag_world = if st.model.sculpt.brush == SculptBrush::Grab {
                            st.model.screen_delta(resp.drag_delta(), rect)
                        } else {
                            V3::default()
                        };
                        st.model.sculpt_dab(pos, rect, drag_world, false);
                        st.model.sculpt_last = Some(pos);
                    }
                }
            }
            if resp.drag_stopped() {
                if st.model.sculpt_active {
                    st.model.end_gesture();
                }
                st.model.sculpt_active = false;
                st.model.sculpt_last = None;
            }
        } else if knifing {
            // the knife: a primary drag paints the cut line; releasing turns
            // the line into a plane through the camera and bisects the edit mesh.
            if resp.drag_started_by(egui::PointerButton::Primary) && !alt && !modal {
                if let Some(pos) = pointer {
                    st.model.knife_start = Some(pos);
                    st.model.knife_end = Some(pos);
                    st.model.status = "faca: arraste a linha sobre a malha".into();
                }
            }
            if resp.dragged_by(egui::PointerButton::Primary)
                && !alt
                && !modal
                && st.model.knife_start.is_some()
            {
                if let Some(pos) = pointer {
                    st.model.knife_end = Some(pos);
                }
            }
            if resp.drag_stopped() {
                if let (Some(a), Some(b)) = (st.model.knife_start.take(), st.model.knife_end.take())
                {
                    if a.distance(b) >= 2.0 {
                        st.model.knife_cut(a, b, rect);
                    } else {
                        st.model.status = "faca: arraste uma linha sobre a malha".into();
                    }
                }
            }
        } else {
            if resp.dragged_by(egui::PointerButton::Primary) && !modal && st.model.drag.is_some() {
                if let Some(pos) = pointer {
                    st.model.update_drag(pos, rect);
                }
            }
            if resp.drag_started_by(egui::PointerButton::Primary) && !alt && !modal {
                if let Some(pos) = pointer {
                    let axis = st.model.gizmo_axis(pos, rect);
                    // clicking an object with the select tool always selects it
                    let hit_selection = st.model.select_hit(pos, rect);
                    match st.model.tool {
                        Tool::Select => {
                            if !hit_selection {
                                st.model.select_at(pos, rect, shift);
                            }
                        }
                        Tool::Move | Tool::Rotate | Tool::Scale => {
                            if hit_selection || axis.is_some() {
                                st.model.start_transform(st.model.tool, pos, axis, rect);
                            } else {
                                st.model.select_at(pos, rect, shift);
                            }
                        }
                        Tool::Extrude if st.model.scene.mode == ObjectMode::Edit => {
                            st.model.select_at(pos, rect, shift);
                            st.model.start_extrude(pos, rect);
                        }
                        Tool::Inset if st.model.scene.mode == ObjectMode::Edit => {
                            st.model.select_at(pos, rect, shift);
                            st.model.start_inset(pos, rect);
                        }
                        _ => {
                            st.model.select_at(pos, rect, shift);
                        }
                    }
                }
            }
            if resp.drag_stopped() && !modal {
                st.model.finish_drag();
            }
        }
        if modal {
            if resp.clicked_by(egui::PointerButton::Primary) {
                st.model.finish_drag();
            }
            if resp.clicked_by(egui::PointerButton::Secondary) {
                st.model.cancel_drag();
            }
        }
        if resp.clicked_by(egui::PointerButton::Primary) && !modal {
            if let Some(pos) = pointer {
                let origin = Model::nav_origin(rect);
                if pos.distance(origin) < 8.0 {
                    st.model.frame();
                } else if let Some(axis) = st.model.nav_axis_at(pos, rect) {
                    st.model.snap_view(axis);
                } else {
                    match st.model.tool {
                        Tool::Select => st.model.select_at(pos, rect, shift),
                        Tool::Measure => st.model.measure_click(pos, rect),
                        Tool::LoopCut => {
                            if st.model.scene.mode == ObjectMode::Edit {
                                let edge = st
                                    .model
                                    .hover_edge
                                    .or_else(|| st.model.near_edge(pos, rect));
                                if let Some(edge) = edge {
                                    // Probe on a copy so a failed cut leaves no
                                    // empty step on the undo stack.
                                    let ok = st
                                        .model
                                        .scene
                                        .edit_mesh()
                                        .cloned()
                                        .map(|mut bm| bm.loop_cut(edge))
                                        .unwrap_or(false);
                                    if ok {
                                        st.model.edit("corte em anel");
                                        st.model.scene.edit_mesh_mut().map(|bm| bm.loop_cut(edge));
                                        st.model.scene.main.touch_geometry();
                                        st.model.touch_select();
                                        st.model.status = "corte em anel".into();
                                    } else {
                                        st.model.status =
                                            "a aresta não pertence a um anel de quads".into();
                                    }
                                }
                            }
                        }
                        Tool::Extrude => {
                            if st.model.scene.mode == ObjectMode::Edit {
                                st.model.extrude_click();
                            }
                        }
                        Tool::Inset => {
                            if st.model.scene.mode == ObjectMode::Edit {
                                st.model.inset_click();
                            }
                        }
                        Tool::Knife => {
                            st.model.status = "faca: arraste uma linha sobre a malha".into();
                        }
                        _ => st.model.select_at(pos, rect, shift),
                    }
                }
            }
        }
        // double click enters edit on the object under the cursor
        if resp.double_clicked() && !modal && st.model.scene.mode == ObjectMode::Object {
            if let Some(pos) = pointer {
                if let Some((id, _)) = st.model.pick_object(pos, rect) {
                    st.model.scene.main.select_only(id);
                    st.model.enter_edit();
                }
            }
        }
        // hover preview of the loop cut
        st.model.hover_edge = None;
        if st.model.tool == Tool::LoopCut && st.model.scene.mode == ObjectMode::Edit && !modal {
            if let (Some(pos), true) = (pointer, resp.hovered()) {
                st.model.hover_edge = st
                    .model
                    .pick_edit(pos, rect)
                    .and_then(|(e, _, i)| (e == Element::Edge).then_some(i))
                    .or_else(|| st.model.near_edge(pos, rect));
            }
        }
        // texture
        let ppp = ui.ctx().pixels_per_point();
        let tw = (rect.width() * ppp).clamp(64.0, 1800.0) as u32;
        let th = (rect.height() * ppp).clamp(64.0, 1800.0) as u32;
        let key = st.model.view_key(tw, th);
        if st.model.view_tex.as_ref().is_none_or(|(k, _)| *k != key) {
            let img = st.model.render_viewport(tw, th);
            let tex = ui.ctx().load_texture(
                "model-view",
                egui::ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], &img),
                egui::TextureOptions::LINEAR,
            );
            st.model.view_tex = Some((key, tex));
        }
        if let Some((_, tex)) = &st.model.view_tex {
            painter.image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        // overlays: selected points and edges, gizmo, loop preview
        st.model.draw_overlays(ui, rect, p);
        // viewport label: the active object's name in the corner
        if let Some(id) = st.model.active() {
            if let Some(o) = st.model.scene.main.object(id) {
                painter.text(
                    rect.min + egui::vec2(10.0, 8.0),
                    egui::Align2::LEFT_TOP,
                    &o.name,
                    egui::FontId::proportional(12.5),
                    p.muted,
                );
            }
        }
        painter.text(
            rect.right_bottom() + egui::vec2(-10.0, -8.0),
            egui::Align2::RIGHT_BOTTOM,
            format!("quadro {}", st.model.frame),
            egui::FontId::monospace(9.5),
            p.faint,
        );
        if resp.hovered() {
            let tip = if st.model.workspace == Workspace::Sculpt {
                "arraste sobre a malha para esculpir · Shift+meio move · Alt+arrastar orbita"
            } else {
                match st.model.tool {
                    Tool::Select => "clique seleciona · Shift soma · botão do meio orbita · Shift+botão do meio move",
                    Tool::LoopCut => "clique na aresta do anel · Alt+arrastar orbita",
                    Tool::Knife => "faca: arraste uma linha sobre a malha · o corte segue o plano da linha e da câmera",
                    Tool::Measure => "clique em dois pontos da superfície para medir",
                    _ => "arraste para transformar · X/Y/Z prende o eixo · Alt+arrastar orbita",
                }
            };
            painter.text(
                rect.left_bottom() + egui::vec2(10.0, -8.0),
                egui::Align2::LEFT_BOTTOM,
                tip,
                egui::FontId::proportional(10.0),
                p.faint,
            );
        }
    }

    /// The `uv` workspace: a 2D editor of the active mesh's UV layer. The
    /// square is the 0..1 UV space; faces draw as wires and each vertex as a
    /// dot. Drag a vertex to move its UV; the projection chips refill the
    /// layer (planar x/y/z, box, sphere). One drag is one undo step.
    fn model_uv_editor(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        p: crate::theme::Palette,
    ) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, p.code_bg);
        let bar = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 8.0, rect.top() + 5.0),
            egui::pos2(rect.right() - 8.0, rect.top() + 31.0),
        );
        let mut project: Option<UvProjection> = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("projetar").size(10.5).color(p.faint));
                for proj in UvProjection::ALL {
                    if kit::chip(ui, None, proj.label(), false, p).clicked() {
                        project = Some(proj);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("uv 0..1 · arraste os vértices")
                            .size(9.5)
                            .color(p.faint),
                    );
                });
            });
        });
        if let Some(proj) = project {
            st.model.uv_project_active(proj);
        }
        let avail_h = (rect.height() - 74.0).max(80.0);
        let side = (rect.width().min(avail_h) - 48.0).max(80.0);
        let sq = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + 42.0 + avail_h * 0.5),
            egui::vec2(side, side),
        );
        let to_screen = |uv: [f32; 2]| {
            egui::pos2(
                sq.left() + uv[0] * sq.width(),
                sq.bottom() - uv[1] * sq.height(),
            )
        };
        let to_uv = |q: egui::Pos2| {
            [
                ((q.x - sq.left()) / sq.width().max(1.0)),
                ((sq.bottom() - q.y) / sq.height().max(1.0)),
            ]
        };
        let cells = 8i32;
        for cy in 0..cells {
            for cx in 0..cells {
                let a = egui::Rect::from_min_max(
                    egui::pos2(
                        sq.left() + sq.width() * cx as f32 / cells as f32,
                        sq.top() + sq.height() * cy as f32 / cells as f32,
                    ),
                    egui::pos2(
                        sq.left() + sq.width() * (cx + 1) as f32 / cells as f32,
                        sq.top() + sq.height() * (cy + 1) as f32 / cells as f32,
                    ),
                );
                painter.rect_filled(
                    a,
                    0.0,
                    if (cx + cy) % 2 == 0 {
                        p.bg_secondary
                    } else {
                        p.bg
                    },
                );
            }
        }
        painter.rect_stroke(
            sq,
            2.0,
            egui::Stroke::new(1.0_f32, p.border_strong),
            egui::StrokeKind::Inside,
        );
        painter.text(
            sq.left_bottom() + egui::vec2(4.0, -3.0),
            egui::Align2::LEFT_BOTTOM,
            "0,0",
            egui::FontId::monospace(8.0),
            p.faint,
        );
        painter.text(
            sq.right_top() + egui::vec2(-4.0, 3.0),
            egui::Align2::RIGHT_TOP,
            "1,1",
            egui::FontId::monospace(8.0),
            p.faint,
        );

        let Some(_id) = st.model.active() else {
            painter.text(
                sq.center(),
                egui::Align2::CENTER_CENTER,
                "selecione um objeto para ver o uv",
                egui::FontId::proportional(12.0),
                p.faint,
            );
            return;
        };
        let Some((has_uv, nverts)) = st.model.uv_mesh().map(|bm| (bm.has_uvs(), bm.verts.len()))
        else {
            painter.text(
                sq.center(),
                egui::Align2::CENTER_CENTER,
                "o objeto ativo não tem malha",
                egui::FontId::proportional(12.0),
                p.faint,
            );
            return;
        };
        if !has_uv {
            painter.text(
                sq.center(),
                egui::Align2::CENTER_CENTER,
                "sem camada uv · escolha uma projeção acima",
                egui::FontId::proportional(12.0),
                p.faint,
            );
            return;
        }
        let wires: Vec<([f32; 2], [f32; 2], bool)> = st
            .model
            .uv_mesh()
            .map(|bm| {
                let mut out = Vec::new();
                for f in &bm.faces {
                    let n = f.verts.len();
                    for i in 0..n {
                        let a = bm.uv(f.verts[i] as usize);
                        let b = bm.uv(f.verts[(i + 1) % n] as usize);
                        out.push((a, b, f.sel));
                    }
                }
                out
            })
            .unwrap_or_default();
        for (a, b, selected) in &wires {
            let col = if *selected {
                Color32::from_rgb(250, 165, 50)
            } else {
                p.muted
            };
            painter.line_segment(
                [to_screen(*a), to_screen(*b)],
                egui::Stroke::new(if *selected { 1.6_f32 } else { 1.0 }, col),
            );
        }
        let verts: Vec<([f32; 2], bool)> = st
            .model
            .uv_mesh()
            .map(|bm| {
                bm.verts
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (bm.uv(i), v.sel))
                    .collect()
            })
            .unwrap_or_default();
        for (uv, sel) in &verts {
            let q = to_screen(*uv);
            let r = if *sel { 3.2 } else { 2.0 };
            painter.circle_filled(
                q,
                r,
                if *sel {
                    Color32::from_rgb(250, 165, 50)
                } else {
                    p.text
                },
            );
        }
        // interaction: drag the nearest vertex inside the square
        let resp = ui.interact(
            sq,
            egui::Id::unique("model-uv-canvas"),
            Sense::click_and_drag(),
        );
        let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
        let down = ui.ctx().input(|i| i.pointer.primary_down());
        if resp.drag_started() || resp.clicked() {
            if let Some(pos) = pointer {
                let mut best: Option<(f32, u32)> = None;
                for (i, (uv, _)) in verts.iter().enumerate() {
                    let d = to_screen(*uv).distance(pos);
                    if d < 14.0 && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, i as u32));
                    }
                }
                st.model.uv_drag = best.map(|(_, i)| i);
            }
        }
        if let Some(vi) = st.model.uv_drag {
            if down {
                if let Some(pos) = pointer {
                    let uv = to_uv(pos);
                    let clamped = [uv[0].clamp(-0.5, 1.5), uv[1].clamp(-0.5, 1.5)];
                    let changed = st
                        .model
                        .uv_mesh()
                        .map(|bm| {
                            (bm.uv(vi as usize)[0] - clamped[0]).abs() > 1e-5
                                || (bm.uv(vi as usize)[1] - clamped[1]).abs() > 1e-5
                        })
                        .unwrap_or(false);
                    if changed {
                        st.model.begin_gesture("uv/edit", "editar uv");
                        if let Some(bm) = st.model.uv_mesh_mut() {
                            bm.set_uv(vi as usize, clamped);
                        }
                        st.model.dirty = true;
                        st.model.scene.main.touch_geometry();
                        st.model.touch_select();
                    }
                    painter.circle_stroke(
                        to_screen(clamped),
                        6.0,
                        egui::Stroke::new(1.5_f32, p.accent_strong),
                    );
                }
            } else {
                st.model.uv_drag = None;
            }
        }
        painter.text(
            egui::pos2(rect.center().x, rect.bottom() - 6.0),
            egui::Align2::CENTER_BOTTOM,
            format!(
                "{nverts} vértices · {} segmentos uv · uv por vértice (sem costuras)",
                wires.len()
            ),
            egui::FontId::proportional(9.5),
            p.faint,
        );
    }

    /// The render workspace's center: the software-rasterized preview of the
    /// configured still, fitted in the view, with a checkerboard when the
    /// background is transparent. The preview worker runs in the background;
    /// the full-resolution PNG is written on demand from the panel.
    fn model_render_preview(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        p: crate::theme::Palette,
    ) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, p.code_bg);
        st.model.ensure_render_preview();
        let s = st.model.render.clamped();
        painter.text(
            rect.left_top() + egui::vec2(10.0, 8.0),
            egui::Align2::LEFT_TOP,
            format!(
                "render · {}×{} · AA {}x · fundo {}",
                s.width,
                s.height,
                s.aa,
                s.background.label()
            ),
            egui::FontId::monospace(10.0),
            p.muted,
        );
        painter.text(
            rect.left_bottom() + egui::vec2(10.0, -8.0),
            egui::Align2::LEFT_BOTTOM,
            "rasterizador de software · prévia limitada a 960 px · o PNG final sai na resolução escolhida",
            egui::FontId::proportional(9.5),
            p.faint,
        );
        let area = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 18.0, rect.top() + 28.0),
            egui::pos2(rect.right() - 18.0, rect.bottom() - 26.0),
        );
        if area.width() <= 4.0 || area.height() <= 4.0 {
            return;
        }
        if let Some((_, tex)) = &st.model.render_tex {
            let ts = tex.resolution_vec2();
            if ts.x > 0.0 && ts.y > 0.0 {
                let k = (area.width() / ts.x).min(area.height() / ts.y).max(0.001);
                let dst = egui::Rect::from_center_size(area.center(), ts * k);
                painter.rect_filled(dst.expand(2.0), 4.0, p.bg_secondary);
                if s.background == RenderBackground::Transparent {
                    let cp = painter.with_clip_rect(dst);
                    let cell = 10.0;
                    let cols = (dst.width() / cell).ceil() as i32;
                    let rows = (dst.height() / cell).ceil() as i32;
                    for cy in 0..rows {
                        for cx in 0..cols {
                            let r = egui::Rect::from_min_size(
                                dst.min + egui::vec2(cx as f32 * cell, cy as f32 * cell),
                                egui::vec2(cell, cell),
                            );
                            cp.rect_filled(
                                r,
                                0.0,
                                if (cx + cy) % 2 == 0 {
                                    p.bg
                                } else {
                                    p.bg_secondary
                                },
                            );
                        }
                    }
                }
                painter.image(
                    tex.id(),
                    dst,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                painter.rect_stroke(
                    dst,
                    3.0,
                    egui::Stroke::new(1.0_f32, p.border_strong),
                    egui::StrokeKind::Inside,
                );
                if st.model.preview_job.is_some() {
                    let label = painter.layout_no_wrap(
                        "renderizando prévia…".into(),
                        egui::FontId::proportional(10.5),
                        p.text,
                    );
                    let boxr = egui::Rect::from_center_size(
                        dst.center(),
                        label.size() + egui::vec2(14.0, 8.0),
                    );
                    painter.rect_filled(boxr, 5.0, p.bg);
                    painter.rect_stroke(
                        boxr,
                        5.0,
                        egui::Stroke::new(1.0_f32, p.border),
                        egui::StrokeKind::Inside,
                    );
                    painter.galley(boxr.min + egui::vec2(7.0, 4.0), label, p.text);
                }
                return;
            }
        }
        let msg = if st.model.preview_job.is_some() {
            "renderizando prévia…"
        } else {
            "sem prévia · clique em renderizar no painel"
        };
        painter.text(
            area.center(),
            egui::Align2::CENTER_CENTER,
            msg,
            egui::FontId::proportional(12.0),
            p.muted,
        );
    }

    /// The render tab: resolution presets + custom width/height, AA 1x/2x/4x,
    /// background (dark/light/transparent), a preview refresh and the
    /// full-resolution `salvar PNG…` (background worker + atomic write).
    fn model_render_panel(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
        root: &Path,
    ) {
        crate::kit::section(ui, "render", p);
        ui.label(
            RichText::new("rasterizador de software · sem grade, eixos, seleção ou fio")
                .size(9.5)
                .color(p.faint),
        );
        ui.add_space(5.0);
        ui.label(RichText::new("resolução").size(10.5).color(p.faint));
        ui.horizontal_wrapped(|ui| {
            for (w, h) in RenderSettings::PRESETS {
                let sel = st.model.render.width == w && st.model.render.height == h;
                if kit::chip(ui, None, &format!("{w}×{h}"), sel, p).clicked() {
                    st.model.render.width = w;
                    st.model.render.height = h;
                    st.model.status = format!("render · {w}×{h}");
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::DragValue::new(&mut st.model.render.width)
                    .range(64..=8192)
                    .speed(8.0)
                    .prefix("largura "),
            );
            ui.add(
                egui::DragValue::new(&mut st.model.render.height)
                    .range(64..=8192)
                    .speed(8.0)
                    .prefix("altura "),
            );
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("AA").size(10.0).color(p.faint));
            for aa in RenderSettings::AA_CHOICES {
                if kit::chip(ui, None, &format!("{aa}x"), st.model.render.aa == aa, p).clicked() {
                    st.model.render.aa = aa;
                }
            }
        });
        ui.label(
            RichText::new("supersampling: renderiza em width×aa e reduz por box filter")
                .size(9.0)
                .color(p.faint),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("fundo").size(10.0).color(p.faint));
            for bg in RenderBackground::ALL {
                if kit::chip(ui, None, bg.label(), st.model.render.background == bg, p).clicked() {
                    st.model.render.background = bg;
                }
            }
        });
        ui.add_space(6.0);
        let s = st.model.render.clamped();
        ui.label(
            RichText::new(format!(
                "quadro: {}×{} · AA {}x · fundo {}",
                s.width,
                s.height,
                s.aa,
                s.background.label()
            ))
            .size(10.0)
            .color(p.muted),
        );
        ui.horizontal_wrapped(|ui| {
            if kit::primary(ui, "renderizar", p)
                .on_hover_text("Atualiza a prévia do quadro com as configurações atuais")
                .clicked()
            {
                st.model.render_tex = None;
                st.model.preview_job = None;
                st.model.status = format!(
                    "render · renderizando prévia {}×{} · AA {}x",
                    s.width, s.height, s.aa
                );
            }
            let busy = st.model.save_job.is_some();
            if kit::button(
                ui,
                Some(icons::IMAGE),
                if busy { "salvando…" } else { "salvar PNG…" },
                p,
            )
            .on_hover_text("Renderiza na resolução cheia num worker e grava o PNG atomicamente")
            .clicked()
                && !busy
            {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("PNG", &["png"])
                    .set_directory(root.join("Modelos"))
                    .set_file_name(format!("{}.png", st.model.name))
                    .save_file()
                {
                    st.model.start_save_png(&f);
                }
            }
        });
        if st.model.save_job.is_some() {
            ui.label(
                RichText::new("renderizando o PNG final em segundo plano…")
                    .size(9.5)
                    .color(p.faint),
            );
        }
        ui.label(RichText::new("render atual é o rasterizador de software do núcleo (luz de estúdio, normais suaves, z-buffer e AA); não é Cycles/Eevee.").size(9.0).color(p.faint));
    }

    fn model_panels(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
        root: &Path,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (i, t) in [
                (0, "objeto"),
                (1, "modificador"),
                (2, "material"),
                (3, "cena"),
                (4, "render"),
            ] {
                let sel = match st.model.panel {
                    Panel::Object => i == 0,
                    Panel::Modifier => i == 1,
                    Panel::Material => i == 2,
                    Panel::Scene => i == 3,
                    Panel::Render => i == 4,
                };
                if kit::chip(ui, None, t, sel, p).clicked() {
                    st.model.panel = match i {
                        0 => Panel::Object,
                        1 => Panel::Modifier,
                        2 => Panel::Material,
                        3 => Panel::Scene,
                        _ => Panel::Render,
                    };
                }
            }
        });
        ui.add_space(5.0);
        // outliner, always at the top
        let out = ui.available_rect_before_wrap();
        let outliner_h = (out.height() * 0.38).clamp(132.0, 280.0);
        let tree = egui::Rect::from_min_max(out.min, egui::pos2(out.max.x, out.min.y + outliner_h));
        ui.scope_builder(egui::UiBuilder::new().max_rect(tree), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("model-outliner")
                .auto_shrink([false, true])
                .max_height(outliner_h)
                .show(ui, |ui| {
                    self.model_outliner(st, ui, p);
                });
        });
        let sep = out.min.y + outliner_h + 2.0;
        ui.painter()
            .hline(out.x_range(), sep, egui::Stroke::new(1.0_f32, p.border));
        let props = egui::Rect::from_min_max(egui::pos2(out.min.x, sep + 5.0), out.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(props), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("model-props")
                .auto_shrink([false, false])
                .show(ui, |ui| match st.model.panel {
                    Panel::Object => self.model_object_panel(st, ui, p),
                    Panel::Modifier => self.model_modifier_panel(st, ui, p),
                    Panel::Material => self.model_material_panel(st, ui, p),
                    Panel::Scene => self.model_scene_panel(st, ui, p),
                    Panel::Render => self.model_render_panel(st, ui, p, root),
                });
        });
    }

    /// The outliner: the scene collection with its eye and object count, then
    /// the objects with visibility, selection, rename, duplicate and delete.
    fn model_outliner(&mut self, st: &mut Studio, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let collections = st.model.scene.main.collections.clone();
        if collections.is_empty() {
            ui.label(RichText::new("cena vazia").size(10.5).color(p.faint));
            return;
        }
        for c in &collections {
            let count = st
                .model
                .scene
                .main
                .objects
                .iter()
                .filter(|o| o.collection == c.id)
                .count();
            let mut expanded = c.expanded;
            let mut visible = c.visible;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let (eye_rect, eye) =
                    ui.allocate_exact_size(egui::vec2(18.0, 22.0), Sense::click());
                ui.painter().text(
                    eye_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    if visible { icons::EYE } else { icons::EYE_OFF },
                    kit::icon_font(11.0),
                    if visible { p.muted } else { p.faint },
                );
                if eye.on_hover_text("visibilidade da coleção").clicked() {
                    visible = !visible;
                    st.model.edit("visibilidade da coleção");
                    if let Some(col) = st
                        .model
                        .scene
                        .main
                        .collections
                        .iter_mut()
                        .find(|x| x.id == c.id)
                    {
                        col.visible = visible;
                    }
                    st.model.touch(false);
                }
                let row = kit::Row::new(&c.name)
                    .icon(icons::FOLDER)
                    .chevron(expanded)
                    .trailing(format!("{count}"))
                    .show(ui, p);
                if row.clicked() {
                    expanded = !expanded;
                    if let Some(col) = st
                        .model
                        .scene
                        .main
                        .collections
                        .iter_mut()
                        .find(|x| x.id == c.id)
                    {
                        col.expanded = expanded;
                    }
                }
            });
            if !expanded {
                continue;
            }
            let ids: Vec<u32> = st
                .model
                .scene
                .main
                .objects
                .iter()
                .filter(|o| o.collection == c.id)
                .map(|o| o.id)
                .collect();
            for id in ids {
                self.model_outliner_row(st, ui, id, p);
            }
        }
        if st.model.scene.main.objects.is_empty() {
            ui.add_space(4.0);
            ui.label(
                RichText::new("coleção vazia · Shift+A adiciona")
                    .size(10.0)
                    .color(p.faint),
            );
        }
    }

    fn model_outliner_row(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        id: u32,
        p: crate::theme::Palette,
    ) {
        let Some(o) = st.model.scene.main.object(id) else {
            return;
        };
        let name = o.name.clone();
        let kind = o.kind;
        let visible = o.visible;
        let selected = o.selected;
        let glyph = match kind {
            ObjectKind::Mesh => icons::SHAPES,
            ObjectKind::Empty => icons::CIRCLE,
            ObjectKind::Camera => icons::IMAGE,
            ObjectKind::Light => icons::SUN,
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let (eye_rect, eye) = ui.allocate_exact_size(egui::vec2(18.0, 22.0), Sense::click());
            ui.painter().text(
                eye_rect.center(),
                egui::Align2::CENTER_CENTER,
                if visible { icons::EYE } else { icons::EYE_OFF },
                kit::icon_font(11.0),
                if visible { p.muted } else { p.faint },
            );
            if eye.on_hover_text("visibilidade").clicked() {
                st.model.edit("visibilidade");
                st.model.scene.main.set_object_visible(id, !visible);
                st.model.touch(false);
            }
            if st.model.renaming == Some(id) {
                let te = ui.add(
                    egui::TextEdit::singleline(&mut st.model.rename_buf)
                        .desired_width(150.0)
                        .font(egui::TextStyle::Small),
                );
                if st.model.rename_fresh {
                    te.request_focus();
                    st.model.rename_fresh = false;
                }
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if esc {
                    st.model.renaming = None;
                } else if enter || te.lost_focus() {
                    let new = st.model.rename_buf.trim().to_string();
                    if !new.is_empty() {
                        st.model.begin_gesture(format!("rename/{id}"), "renomear");
                        st.model.scene.main.rename_object(id, new);
                    }
                    st.model.renaming = None;
                }
            } else {
                let row = kit::Row::new(&name)
                    .icon(glyph)
                    .selected(selected)
                    .depth(1)
                    .show(ui, p);
                if row.clicked() {
                    st.model.scene.main.select_only(id);
                    st.model.touch_select();
                }
                if row.double_clicked() && kind == ObjectKind::Mesh {
                    st.model.scene.main.select_only(id);
                    st.model.enter_edit();
                }
                row.context_menu(|ui| {
                    if kit::menu_item(ui, icons::TYPE, "renomear", p) {
                        st.model.renaming = Some(id);
                        st.model.rename_buf = name.clone();
                        st.model.rename_fresh = true;
                        ui.close();
                    }
                    if kind == ObjectKind::Mesh
                        && kit::menu_item(ui, icons::FOLDER_OPEN, "editar malha", p)
                    {
                        st.model.scene.main.select_only(id);
                        st.model.enter_edit();
                        ui.close();
                    }
                    if kit::menu_item(ui, icons::COPY, "duplicar", p) {
                        if let Some(new) = st.model.scene.main.duplicate_object(id) {
                            st.model.scene.main.select_only(new);
                            st.model.dirty = true;
                        }
                        st.model.touch(false);
                        ui.close();
                    }
                    if kit::menu_danger(ui, icons::TRASH_2, "excluir", p) {
                        st.model.scene.main.delete_object(id);
                        st.model.dirty = true;
                        st.model.touch(false);
                        ui.close();
                    }
                });
            }
        });
    }

    fn model_object_panel(&mut self, st: &mut Studio, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let Some(id) = st.model.active() else {
            ui.label(RichText::new("nenhum objeto").size(12.0).color(p.faint));
            self.model_character_section(st, ui, p);
            return;
        };
        let Some(obj) = st.model.scene.main.object(id).cloned() else {
            return;
        };
        let mut name = obj.name.clone();
        ui.label(RichText::new("objeto").size(10.5).color(p.faint));
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .desired_width(170.0)
                    .font(egui::TextStyle::Body),
            );
            if r.changed() {
                st.model.begin_gesture(format!("rename/{id}"), "renomear");
                st.model.scene.main.rename_object(id, name.clone());
            }
        });
        ui.label(
            RichText::new(match obj.kind {
                ObjectKind::Mesh => "malha",
                ObjectKind::Empty => "vazio",
                ObjectKind::Camera => "câmera",
                ObjectKind::Light => "luz",
            })
            .size(10.0)
            .color(p.muted),
        );
        if st.model.workspace == Workspace::Sculpt {
            self.model_sculpt_section(st, ui, p);
        }
        ui.add_space(6.0);
        crate::kit::section(ui, "transformar", p);
        let mut t = obj.transform.clone();
        let mut changed = false;
        let row = |ui: &mut egui::Ui, label: &str, v: &mut V3, speed: f32| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(10.5).color(p.muted));
                for c in [&mut v.x, &mut v.y, &mut v.z] {
                    ui.add(egui::DragValue::new(c).speed(speed).max_decimals(3));
                }
            });
        };
        row(ui, "posição", &mut t.location, 0.01);
        row(ui, "rotação", &mut t.rotation, 0.5);
        row(ui, "escala", &mut t.scale, 0.01);
        if ui
            .add(egui::Slider::new(&mut t.scale.x, 0.01..=20.0).text("escala x"))
            .changed()
        {
            changed = true;
        }
        if ui
            .add(egui::Slider::new(&mut t.scale.y, 0.01..=20.0).text("escala y"))
            .changed()
        {
            changed = true;
        }
        if ui
            .add(egui::Slider::new(&mut t.scale.z, 0.01..=20.0).text("escala z"))
            .changed()
        {
            changed = true;
        }
        if t.location != obj.transform.location
            || t.rotation != obj.transform.rotation
            || t.scale != obj.transform.scale
        {
            changed = true;
        }
        if changed {
            // One snapshot for the whole drag; the next frame of the same
            // slider already finds the gesture open.
            st.model
                .begin_gesture(format!("transform/{id}"), "transformar");
            if let Some(o) = st.model.scene.main.object_mut(id) {
                o.transform = t;
            }
            st.model.scene.main.touch_transform();
            st.model.touch(false);
        }
        ui.add_space(4.0);
        let mut visible = obj.visible;
        if ui.checkbox(&mut visible, "visível").changed() {
            st.model.edit("visibilidade");
            st.model.scene.main.set_object_visible(id, visible);
        }
        let color = st
            .model
            .scene
            .main
            .object(id)
            .map(|o| o.color)
            .unwrap_or([0.6, 0.6, 0.6]);
        let mut c = color;
        if ui.color_edit_button_rgb(&mut c).changed() {
            st.model.begin_gesture(format!("cor/{id}"), "cor do objeto");
            if let Some(o) = st.model.scene.main.object_mut(id) {
                o.color = c;
            }
            st.model.touch(false);
        }
        ui.label(
            RichText::new("cor de visualização")
                .size(9.5)
                .color(p.faint),
        );
        ui.add_space(6.0);
        let (v, e, f, tris) = st
            .model
            .scene
            .main
            .object_mesh(id)
            .map(|bm| {
                let tris: usize = bm
                    .faces
                    .iter()
                    .map(|x| x.verts.len().saturating_sub(2))
                    .sum();
                (bm.verts.len(), bm.edges.len(), bm.faces.len(), tris)
            })
            .unwrap_or((0, 0, 0, 0));
        kit::section(ui, "estatísticas", p);
        ui.label(
            RichText::new(format!("{v} vértices · {e} arestas"))
                .size(10.5)
                .color(p.muted),
        );
        ui.label(
            RichText::new(format!("{f} faces · {tris} triângulos"))
                .size(10.5)
                .color(p.muted),
        );
        ui.add_space(6.0);
        self.model_animation_section(st, ui, p);
        self.model_character_section(st, ui, p);
        ui.add_space(6.0);
        if ui.button("ir para o centro").clicked() {
            st.model.frame();
        }
    }

    fn model_sculpt_section(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
    ) {
        crate::kit::section(ui, "escultura", p);
        ui.horizontal_wrapped(|ui| {
            for b in SculptBrush::ALL {
                if kit::chip(ui, None, b.label(), st.model.sculpt.brush == b, p).clicked() {
                    st.model.sculpt.brush = b;
                    st.model.status = format!(
                        "escultura · {} · raio {:.2} · força {:.2}",
                        b.label(),
                        st.model.sculpt.radius,
                        st.model.sculpt.strength
                    );
                }
            }
        });
        ui.add(egui::Slider::new(&mut st.model.sculpt.radius, 0.05..=3.0).text("raio"));
        ui.add(egui::Slider::new(&mut st.model.sculpt.strength, 0.05..=1.0).text("força"));
        ui.label(RichText::new("arraste sobre a malha no viewport: o pincel desloca os vértices dentro do raio com decaimento; um traço é um passo no desfazer").size(9.5).color(p.faint));
        ui.add_space(6.0);
    }

    fn model_animation_section(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
    ) {
        let Some(id) = st.model.active() else { return };
        crate::kit::section(ui, "animação", p);
        let keys: Vec<(f32, Interp)> = st
            .model
            .scene
            .main
            .object(id)
            .map(|o| o.anim.keys.iter().map(|k| (k.time, k.interp)).collect())
            .unwrap_or_default();
        let t = st.model.frame_time();
        let at_key = keys.iter().any(|(kt, _)| (kt - t).abs() < 0.5 / FPS);
        ui.horizontal(|ui| {
            if kit::primary(
                ui,
                if at_key {
                    "substituir chave"
                } else {
                    "inserir chave"
                },
                p,
            )
            .clicked()
            {
                st.model.key_active();
            }
            if kit::quiet(ui, Some(icons::TRASH_2), "remover", p).clicked() {
                st.model.remove_key_active();
            }
            if kit::quiet(ui, Some(icons::ERASER), "limpar", p).clicked() {
                st.model.clear_animation_active();
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("interpolação").size(10.0).color(p.faint));
            for interp in Interp::ALL {
                if kit::chip(ui, None, interp.label(), st.model.anim_interp == interp, p).clicked()
                {
                    st.model.anim_interp = interp;
                }
            }
        });
        if keys.is_empty() {
            ui.label(
                RichText::new(format!(
                    "sem chaves · playhead em {:.2} s (quadro {})",
                    t, st.model.frame
                ))
                .size(10.0)
                .color(p.faint),
            );
        } else {
            let list = keys
                .iter()
                .map(|(kt, kip)| format!("{:.2} s ({})", kt, kip.label()))
                .collect::<Vec<_>>()
                .join(" · ");
            ui.label(
                RichText::new(format!("{} chave(s): {list}", keys.len()))
                    .size(9.5)
                    .color(p.muted),
            );
        }
        ui.label(RichText::new("a chave grava posição, rotação e escala do objeto ativo neste quadro; a régua e o play avaliam as chaves").size(9.5).color(p.faint));
        ui.add_space(6.0);
    }

    fn model_character_section(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
    ) {
        crate::kit::section(ui, "personagem low-poly", p);
        ui.horizontal(|ui| {
            if kit::quiet(ui, Some(icons::SHAPES), "cabeça base", p).clicked() {
                let bm = lowpoly::head(&HeadSpec::default());
                let n = bm.verts.len();
                st.model.edit("cabeça base");
                let new = st.model.scene.main.add_mesh_object("cabeça", bm);
                st.model.scene.main.select_only(new);
                st.model.scene.leave_edit();
                st.model.character_report = None;
                st.model.status = format!("cabeça base: {n} vértices");
                st.model.touch(false);
                st.model.frame();
            }
            if kit::quiet(ui, Some(icons::FEATHER), "cabelo", p).clicked() {
                let hs = HairSpec::default();
                let bm = lowpoly::hair(&hs, &HeadSpec::default());
                let n = bm.faces.len();
                st.model.edit("cabelo em cards");
                let new = st.model.scene.main.add_mesh_object("cabelo", bm);
                st.model.scene.main.select_only(new);
                st.model.scene.leave_edit();
                st.model.character_report = None;
                st.model.status = format!("cabelo: {n} faces");
                st.model.touch(false);
            }
        });
        if kit::quiet(ui, Some(icons::CHECK), "checar malha", p).clicked() {
            if let Some(id) = st.model.active() {
                if let Some(bm) = st.model.scene.main.object_mesh(id) {
                    let r = lowpoly::report(bm);
                    st.model.character_report = Some(format!(
                        "{} vértices · {} faces · {:.1}% quads · {} tris\nsimetria {:.5} · {} bordas abertas · {} normais\n{}",
                        r.verts,
                        r.faces,
                        r.quad_ratio * 100.0,
                        r.tris,
                        r.symmetry_error,
                        r.boundary_edges,
                        r.normal_issues,
                        r.verdict
                    ));
                }
            }
        }
        if let Some(r) = &st.model.character_report {
            ui.label(RichText::new(r).size(10.0).color(p.muted));
        }
    }

    fn model_modifier_panel(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
    ) {
        let Some(id) = st.model.active() else {
            ui.label(RichText::new("nenhum objeto").size(12.0).color(p.faint));
            self.model_character_section(st, ui, p);
            return;
        };
        let count = st
            .model
            .scene
            .main
            .object(id)
            .map(|o| o.modifiers.len())
            .unwrap_or(0);
        let boolean_targets: Vec<(u32, String)> = st
            .model
            .scene
            .main
            .objects
            .iter()
            .filter(|o| o.id != id && o.kind == ObjectKind::Mesh)
            .map(|o| (o.id, o.name.clone()))
            .collect();
        let mut remove = None;
        let mut moveit = None;
        for i in 0..count {
            let Some(mut md) = st
                .model
                .scene
                .main
                .object(id)
                .and_then(|o| o.modifiers.get(i).cloned())
            else {
                break;
            };
            let label = md.label();
            let mut changed = false;
            egui::Frame::new()
                .fill(p.bg_secondary)
                .corner_radius(7.0)
                .inner_margin(7.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}. {}", i + 1, label))
                                .size(11.5)
                                .color(p.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::icon_button_sized(ui, icons::X, "Remover", false, p, 20.0, 11.0)
                                .clicked()
                            {
                                remove = Some(i);
                            }
                            if kit::icon_button_sized(
                                ui,
                                icons::ARROW_UP,
                                "Subir",
                                false,
                                p,
                                20.0,
                                11.0,
                            )
                            .clicked()
                            {
                                moveit = Some((i, true));
                            }
                            if kit::icon_button_sized(
                                ui,
                                icons::ARROW_DOWN,
                                "Descer",
                                false,
                                p,
                                20.0,
                                11.0,
                            )
                            .clicked()
                            {
                                moveit = Some((i, false));
                            }
                        });
                    });
                    match &mut md {
                        Modifier::Subsurf { levels } => {
                            changed |= ui
                                .add(egui::Slider::new(levels, 0..=4).text("níveis"))
                                .changed();
                        }
                        Modifier::Mirror { axis, merge } => {
                            ui.horizontal(|ui| {
                                for (a, l) in [(0, "X"), (1, "Y"), (2, "Z")] {
                                    if kit::chip(ui, None, l, *axis == a, p).clicked() {
                                        *axis = a;
                                        changed = true;
                                    }
                                }
                            });
                            changed |= ui
                                .add(egui::Slider::new(merge, 0.0..=0.5).text("juntar no plano"))
                                .changed();
                        }
                        Modifier::Array { count, offset } => {
                            changed |= ui
                                .add(egui::Slider::new(count, 1..=32).text("cópias"))
                                .changed();
                            for (k, l) in ["x", "y", "z"].iter().enumerate() {
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut offset[k])
                                            .speed(0.01)
                                            .prefix(format!("{l} ")),
                                    )
                                    .changed();
                            }
                        }
                        Modifier::Solidify { thickness } => {
                            changed |= ui
                                .add(egui::Slider::new(thickness, 0.001..=2.0).text("espessura"))
                                .changed();
                        }
                        Modifier::Bevel { width } => {
                            changed |= ui
                                .add(egui::Slider::new(width, 0.001..=1.0).text("largura"))
                                .changed();
                        }
                        Modifier::Boolean { op, with } => {
                            ui.horizontal_wrapped(|ui| {
                                for o in BooleanOp::ALL {
                                    if kit::chip(ui, None, o.label(), *op == o, p)
                                        .on_hover_text(o.icon())
                                        .clicked()
                                    {
                                        *op = o;
                                        changed = true;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("alvo").size(10.0).color(p.faint));
                                let current = boolean_targets
                                    .iter()
                                    .find(|(oid, _)| *oid == *with)
                                    .map(|(_, n)| n.as_str())
                                    .unwrap_or("sem alvo");
                                let before = *with;
                                egui::ComboBox::from_id_salt(format!("model-bool-target/{id}/{i}"))
                                    .selected_text(current)
                                    .width(150.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(with, 0, "sem alvo");
                                        for (oid, name) in &boolean_targets {
                                            ui.selectable_value(with, *oid, name);
                                        }
                                    });
                                if *with != before {
                                    changed = true;
                                }
                            });
                            if *with == 0 || !boolean_targets.iter().any(|(oid, _)| *oid == *with) {
                                ui.label(
                                    RichText::new("sem alvo de malha: o modificador passa direto")
                                        .size(9.0)
                                        .color(p.faint),
                                );
                            }
                        }
                    }
                });
            if changed {
                st.model
                    .begin_gesture(format!("modifier/{id}/{i}"), "modificador");
                if let Some(o) = st.model.scene.main.object_mut(id) {
                    if i < o.modifiers.len() {
                        o.modifiers[i] = md;
                    }
                }
                st.model.scene.main.touch_geometry();
                st.model.touch(false);
            }
            ui.add_space(3.0);
        }
        if let Some(i) = remove {
            st.model.scene.main.remove_modifier(id, i);
            st.model.dirty = true;
            st.model.touch(false);
        }
        if let Some((i, up)) = moveit {
            st.model.scene.main.move_modifier(id, i, up);
            st.model.dirty = true;
            st.model.touch(false);
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (k, l) in [
                (0, "subsurf"),
                (1, "espelho"),
                (2, "matriz"),
                (3, "espessura"),
                (4, "chanfro"),
                (5, "booleano"),
            ] {
                if kit::chip(ui, None, l, false, p).clicked() {
                    let md = match k {
                        0 => Modifier::Subsurf { levels: 1 },
                        1 => Modifier::Mirror {
                            axis: 0,
                            merge: 0.001,
                        },
                        2 => Modifier::Array {
                            count: 2,
                            offset: [2.2, 0.0, 0.0],
                        },
                        3 => Modifier::Solidify { thickness: 0.05 },
                        4 => Modifier::Bevel {
                            width: st.model.bevel_width,
                        },
                        _ => Modifier::Boolean {
                            op: BooleanOp::Subtract,
                            with: default_boolean_target(&st.model.scene.main, id),
                        },
                    };
                    st.model.scene.main.add_modifier(id, md);
                    st.model.dirty = true;
                    st.model.touch(false);
                }
            }
        });
        ui.label(RichText::new("A pilha é avaliada de cima para baixo; a malha original fica intacta no modo editar.").size(9.5).color(p.faint));
    }

    fn model_material_panel(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
    ) {
        let Some(id) = st.model.active() else { return };
        let slots = st
            .model
            .scene
            .main
            .object(id)
            .map(|o| o.materials.clone())
            .unwrap_or_default();
        let mut add = false;
        for slot in &slots {
            let Some((mat_name, mut color, mut rough, mut metal, image)) = st
                .model
                .scene
                .main
                .materials
                .iter()
                .find(|m| m.id == *slot)
                .map(|m| {
                    (
                        m.name.clone(),
                        m.base_color,
                        m.roughness,
                        m.metallic,
                        m.image.clone(),
                    )
                })
            else {
                continue;
            };
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= ui.color_edit_button_rgb(&mut color).changed();
                ui.label(RichText::new(&mat_name).size(11.0).color(p.text));
            });
            changed |= ui
                .add(egui::Slider::new(&mut rough, 0.0..=1.0).text("rugosidade"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(&mut metal, 0.0..=1.0).text("metálico"))
                .changed();
            if let Some(img) = &image {
                ui.label(
                    RichText::new(
                        Path::new(img)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("textura"),
                    )
                    .size(9.5)
                    .color(p.faint),
                );
            }
            if ui.button("textura da biblioteca…").clicked() {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("imagens", &["png", "jpg", "jpeg", "webp"])
                    .pick_file()
                {
                    st.model.use_texture(&f);
                }
            }
            if changed {
                st.model
                    .begin_gesture(format!("material/{slot}"), "material");
                if let Some(m) = st
                    .model
                    .scene
                    .main
                    .materials
                    .iter_mut()
                    .find(|m| m.id == *slot)
                {
                    m.base_color = color;
                    m.roughness = rough;
                    m.metallic = metal;
                }
                st.model.touch(false);
            }
            ui.add_space(4.0);
        }
        if ui.button("novo material").clicked() {
            add = true;
        }
        if add {
            st.model.edit("novo material");
            let idm = st
                .model
                .scene
                .main
                .add_material("material", [0.7, 0.62, 0.5]);
            if let Some(obj) = st.model.scene.main.object_mut(id) {
                obj.materials.push(idm);
            }
            st.model.end_gesture();
            st.model.touch(false);
        }
        ui.label(
            RichText::new("Com o modo face ativo, mostra/oculta o slot da face selecionada.")
                .size(9.5)
                .color(p.faint),
        );
        ui.add_space(8.0);
        self.model_library_section(st, ui, p);
    }

    /// The vault's named material library (`Modelos/materiais.json`): apply an
    /// entry to the active object's first slot, delete it, save the active
    /// material into the library or create a new named entry.
    fn model_library_section(
        &mut self,
        st: &mut Studio,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
    ) {
        crate::kit::section(ui, "biblioteca de materiais", p);
        ui.label(
            RichText::new("Modelos/materiais.json no cofre · nome, cor, metálico, rugosidade")
                .size(9.0)
                .color(p.faint),
        );
        let entries = st.model.library.materials.clone();
        let mut apply: Option<String> = None;
        let mut remove: Option<String> = None;
        for m in &entries {
            ui.horizontal(|ui| {
                let (sw, _) = ui.allocate_exact_size(egui::vec2(13.0, 13.0), Sense::hover());
                let col = Color32::from_rgb(
                    (m.base_color[0].clamp(0.0, 1.0) * 255.0) as u8,
                    (m.base_color[1].clamp(0.0, 1.0) * 255.0) as u8,
                    (m.base_color[2].clamp(0.0, 1.0) * 255.0) as u8,
                );
                ui.painter().rect_filled(sw, 3.0, col);
                ui.label(RichText::new(&m.name).size(11.0).color(p.text));
                ui.label(
                    RichText::new(format!("m {:.2} · r {:.2}", m.metallic, m.roughness))
                        .size(8.5)
                        .color(p.faint),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button_sized(
                        ui,
                        icons::TRASH_2,
                        "Excluir da biblioteca",
                        false,
                        p,
                        20.0,
                        11.0,
                    )
                    .clicked()
                    {
                        remove = Some(m.name.clone());
                    }
                    if kit::quiet(ui, Some(icons::CHECK), "aplicar", p)
                        .on_hover_text("Aplicar ao objeto ativo (primeiro slot)")
                        .clicked()
                    {
                        apply = Some(m.name.clone());
                    }
                });
            });
        }
        if entries.is_empty() {
            ui.label(RichText::new("biblioteca vazia").size(10.0).color(p.faint));
        }
        if let Some(name) = apply {
            st.model.library_apply(&name);
        }
        if let Some(name) = remove {
            st.model.library_remove(&name);
        }
        ui.add_space(3.0);
        if ui.button("salvar o material do objeto na biblioteca").on_hover_text("Grava o primeiro material do objeto ativo com o nome dele em Modelos/materiais.json").clicked() {
            st.model.library_save_current("");
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut st.model.new_lib_name)
                    .desired_width(120.0)
                    .hint_text("nome do novo material"),
            );
            if ui.button("criar").clicked() {
                let name = st.model.new_lib_name.trim().to_string();
                if !name.is_empty() && st.model.library_create(&name, [0.7, 0.62, 0.50], 0.0, 0.55)
                {
                    st.model.new_lib_name.clear();
                }
            }
        });
    }

    fn model_scene_panel(&mut self, st: &mut Studio, ui: &mut egui::Ui, p: crate::theme::Palette) {
        ui.label(RichText::new("referência").size(10.5).color(p.faint));
        ui.horizontal(|ui| {
            if ui.button("imagem…").clicked() {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("imagens", &["png", "jpg", "jpeg", "webp"])
                    .pick_file()
                {
                    if let Err(e) = st.model.set_reference(ui.ctx(), &f) {
                        st.model.error = Some(e);
                    }
                }
            }
            if st.model.reference.is_some() && ui.button("tirar").clicked() {
                st.model.reference = None;
            }
        });
        if let Some(r) = &st.model.reference {
            ui.label(
                RichText::new(format!("{} · {} × {}", r.name, r.w, r.h))
                    .size(10.0)
                    .color(p.muted),
            )
            .on_hover_text(r.path.display().to_string());
            ui.checkbox(&mut st.model.show_reference, "mostrar atrás do modelo");
            ui.add(egui::Slider::new(&mut st.model.ref_opacity, 0.05..=1.0).text("opacidade"));
        }
        ui.add_space(6.0);
        crate::kit::section(ui, "vista", p);
        ui.checkbox(&mut st.model.show_grid, "grade");
        ui.checkbox(&mut st.model.show_axes, "eixos");
        ui.checkbox(&mut st.model.wire, "mostrar fios");
        ui.checkbox(&mut st.model.camera.ortho, "ortográfica");
        ui.add(
            egui::Slider::new(&mut st.model.camera.fov, 18.0..=80.0)
                .text("campo de visão")
                .suffix("°"),
        );
        ui.add_space(6.0);
        crate::kit::section(ui, "malha", p);
        ui.add(
            egui::Slider::new(&mut st.model.prim_size, 0.2..=20.0).text("tamanho do novo objeto"),
        );
        if let Some(id) = st.model.active() {
            let (v, e, f) = st
                .model
                .scene
                .main
                .object_mesh(id)
                .map(|bm| (bm.verts.len(), bm.edges.len(), bm.faces.len()))
                .unwrap_or((0, 0, 0));
            ui.label(
                RichText::new(format!("{v} vértices · {e} arestas · {f} faces"))
                    .size(10.5)
                    .color(p.muted),
            );
        }
    }
}

// helpers used by the viewport, split out to keep the borrows short
impl Model {
    fn near_edge(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<usize> {
        let id = self.scene.edit_object?;
        let obj = self.scene.main.object(id)?;
        let bm = self.scene.main.object_mesh(id)?;
        let world = obj.transform.matrix();
        let proj = |p: V3| {
            self.camera
                .project(world.point(p), rect.width(), rect.height())
                .map(|q| egui::pos2(rect.left() + q[0], rect.top() + q[1]))
        };
        let mut best: Option<(f32, usize)> = None;
        for (i, e) in bm.edges.iter().enumerate() {
            if let (Some(a), Some(b)) = (
                proj(bm.verts[e.a as usize].co),
                proj(bm.verts[e.b as usize].co),
            ) {
                let d = dist_to_segment(pos, a, b);
                if d < 9.0 && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, i));
                }
            }
        }
        best.map(|(_, i)| i)
    }

    fn select_hit(&self, pos: egui::Pos2, rect: egui::Rect) -> bool {
        // "the pointer is over something that is already part of the
        // selection" — clicking an unselected element must select it first,
        // not start a transform with an empty selection.
        if self.scene.mode == ObjectMode::Edit {
            let Some((elem, id, i)) = self.pick_edit(pos, rect) else {
                return false;
            };
            let Some(bm) = self.scene.main.object_mesh(id) else {
                return false;
            };
            match elem {
                Element::Vertex => bm.verts.get(i).is_some_and(|v| v.sel),
                Element::Edge => bm.edges.get(i).is_some_and(|e| e.sel),
                Element::Face => bm.faces.get(i).is_some_and(|f| f.sel),
            }
        } else {
            self.pick_object(pos, rect)
                .is_some_and(|(id, _)| self.scene.main.object(id).is_some_and(|o| o.selected))
        }
    }

    fn draw_overlays(&self, ui: &mut egui::Ui, rect: egui::Rect, p: crate::theme::Palette) {
        let painter = ui.painter_at(rect);
        let proj = |q: V3| {
            self.camera
                .project(q, rect.width(), rect.height())
                .map(|v| egui::pos2(rect.left() + v[0], rect.top() + v[1]))
        };
        // cameras, lights and empties are data, not meshes; draw their marks
        for o in &self.scene.main.objects {
            if !o.visible {
                continue;
            }
            if self
                .scene
                .main
                .collections
                .iter()
                .any(|c| c.id == o.collection && !c.visible)
            {
                continue;
            }
            let Some(c) = proj(o.transform.location) else {
                continue;
            };
            match o.kind {
                ObjectKind::Mesh => {}
                ObjectKind::Empty => {
                    painter.circle_stroke(
                        c,
                        5.0,
                        egui::Stroke::new(
                            1.3_f32,
                            if o.selected { p.accent_strong } else { p.muted },
                        ),
                    );
                    painter.line_segment(
                        [c - egui::vec2(7.0, 0.0), c + egui::vec2(7.0, 0.0)],
                        egui::Stroke::new(0.8_f32, p.faint),
                    );
                    painter.line_segment(
                        [c - egui::vec2(0.0, 7.0), c + egui::vec2(0.0, 7.0)],
                        egui::Stroke::new(0.8_f32, p.faint),
                    );
                }
                ObjectKind::Camera => {
                    let ink = if o.selected { p.accent_strong } else { p.muted };
                    let r = egui::Rect::from_center_size(c, egui::vec2(14.0, 9.0));
                    painter.rect_stroke(
                        r,
                        1.0,
                        egui::Stroke::new(1.2_f32, ink),
                        egui::StrokeKind::Inside,
                    );
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            c + egui::vec2(7.0, -3.0),
                            c + egui::vec2(13.0, -6.0),
                            c + egui::vec2(13.0, 6.0),
                            c + egui::vec2(7.0, 3.0),
                        ],
                        Color32::TRANSPARENT,
                        egui::Stroke::new(1.2_f32, ink),
                    ));
                }
                ObjectKind::Light => {
                    let ink = if o.selected { p.accent_strong } else { p.muted };
                    painter.circle_stroke(c, 4.0, egui::Stroke::new(1.2_f32, ink));
                    for k in 0..8 {
                        let a = k as f32 * std::f32::consts::TAU / 8.0;
                        let d = egui::vec2(a.cos(), a.sin());
                        painter.line_segment(
                            [c + d * 6.5, c + d * 10.0],
                            egui::Stroke::new(1.0_f32, ink),
                        );
                    }
                }
            }
        }
        // the measure tool: two points and their distance
        if let Some((a, b)) = self.measure {
            if let Some(qa) = proj(a) {
                painter.circle_filled(qa, 3.5, p.accent_strong);
                if let Some(b) = b {
                    if let Some(qb) = proj(b) {
                        painter.circle_filled(qb, 3.5, p.accent_strong);
                        painter.line_segment([qa, qb], egui::Stroke::new(1.6_f32, p.accent_strong));
                        let mid = qa + (qb - qa) * 0.5;
                        let text = format!("{:.3} m", (b - a).len()).replace('.', ",");
                        let galley =
                            painter.layout_no_wrap(text, egui::FontId::monospace(10.5), p.text);
                        let boxr = egui::Rect::from_center_size(
                            mid - egui::vec2(0.0, 12.0),
                            galley.size() + egui::vec2(8.0, 4.0),
                        );
                        painter.rect_filled(boxr, 4.0, p.bg);
                        painter.rect_stroke(
                            boxr,
                            4.0,
                            egui::Stroke::new(1.0_f32, p.border),
                            egui::StrokeKind::Inside,
                        );
                        painter.galley(boxr.min + egui::vec2(4.0, 2.0), galley, p.text);
                    }
                }
            }
        }
        if let Some(id) = self.scene.edit_object {
            if let Some(obj) = self.scene.main.object(id) {
                if let Some(bm) = self.scene.main.object_mesh(id) {
                    let world = obj.transform.matrix();
                    let lp = |q: V3| {
                        self.camera
                            .project(world.point(q), rect.width(), rect.height())
                            .map(|v| egui::pos2(rect.left() + v[0], rect.top() + v[1]))
                    };
                    if bm.verts.len() <= 20_000 {
                        if self.scene.elem == Element::Vertex {
                            for v in &bm.verts {
                                if let Some(q) = lp(v.co) {
                                    let r = if v.sel { 3.2 } else { 1.5 };
                                    painter.circle_filled(
                                        q,
                                        r,
                                        if v.sel {
                                            Color32::from_rgb(250, 165, 50)
                                        } else {
                                            p.muted
                                        },
                                    );
                                }
                            }
                        }
                        if self.scene.elem == Element::Edge {
                            for e in &bm.edges {
                                if !e.sel {
                                    continue;
                                }
                                if let (Some(a), Some(b)) =
                                    (lp(bm.verts[e.a as usize].co), lp(bm.verts[e.b as usize].co))
                                {
                                    painter.line_segment(
                                        [a, b],
                                        egui::Stroke::new(2.2_f32, Color32::from_rgb(250, 160, 45)),
                                    );
                                }
                            }
                        }
                    }
                    if self.tool == Tool::LoopCut {
                        if let Some(e) = self.hover_edge {
                            if let Some(edge) = bm.edges.get(e) {
                                if let (Some(a), Some(b)) = (
                                    lp(bm.verts[edge.a as usize].co),
                                    lp(bm.verts[edge.b as usize].co),
                                ) {
                                    painter.line_segment(
                                        [a, b],
                                        egui::Stroke::new(2.5_f32, p.accent_strong),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        // the transform gizmo of the selection (the sculpt brush has its own cursor)
        if self.workspace != Workspace::Sculpt {
            if let Some((_, c, ends)) = self.gizmo(rect) {
                for (i, e) in ends.iter().enumerate() {
                    if let Some(e) = e {
                        let col = axis_color(i);
                        painter.line_segment([c, *e], egui::Stroke::new(2.0_f32, col));
                        painter.circle_filled(*e, 3.0, col);
                    }
                }
                painter.circle_stroke(c, 4.0, egui::Stroke::new(1.5_f32, p.text));
            }
        }
        // the navigation gizmo, top-right: click an axis to look down it
        let origin = Model::nav_origin(rect);
        for e in self.nav_ends(rect).into_iter().flatten() {
            let (axis, end) = e;
            let col = axis_color(axis);
            painter.line_segment([origin, end], egui::Stroke::new(1.4_f32, col));
            painter.circle_filled(end, 5.0, p.bg);
            painter.circle_stroke(end, 5.0, egui::Stroke::new(1.2_f32, col));
            painter.text(
                end,
                egui::Align2::CENTER_CENTER,
                ["x", "y", "z"][axis].to_uppercase(),
                egui::FontId::monospace(7.5),
                col,
            );
        }
        painter.circle_filled(origin, 2.6, p.faint);
        // the knife line being dragged: the cut plane passes through it and
        // the camera; the line is drawn in accent until release.
        if self.tool == Tool::Knife {
            if let (Some(a), Some(b)) = (self.knife_start, self.knife_end) {
                painter.line_segment([a, b], egui::Stroke::new(1.8_f32, p.accent_strong));
                painter.circle_filled(a, 3.2, p.accent_strong);
                painter.circle_filled(b, 3.2, p.accent_strong);
            }
        }
        // the sculpt brush footprint follows the pointer
        if self.workspace == Workspace::Sculpt && self.scene.mode == ObjectMode::Object {
            if let Some(pos) = ui.ctx().input(|i| i.pointer.hover_pos()) {
                if rect.contains(pos) {
                    let scale = rect.height()
                        / (2.0
                            * self.camera.distance.max(0.05)
                            * (self.camera.fov.to_radians() * 0.5).tan().max(0.001));
                    let r = (self.sculpt.radius * scale).clamp(4.0, 400.0);
                    painter.circle_stroke(pos, r, egui::Stroke::new(1.4_f32, p.accent_strong));
                    painter.circle_filled(pos, 1.8, p.accent_strong);
                }
            }
        }
    }

    fn subdivide(&mut self) {
        if self.scene.mode != ObjectMode::Edit {
            return;
        }
        self.edit("subdividir");
        if let Some(bm) = self.scene.edit_mesh_mut() {
            bm.subdivide_selected_faces();
            self.scene.main.touch_geometry();
        }
        self.touch_select();
        self.status = "faces subdivididas".into();
    }

    fn recalc_normals(&mut self) {
        if self.scene.mode != ObjectMode::Edit {
            self.status = "normais: entre no modo editar".into();
            return;
        }
        self.edit("recalcular normais");
        if let Some(bm) = self.scene.edit_mesh_mut() {
            bm.recalc_normals();
            self.scene.main.touch_geometry();
        }
        self.touch_select();
        self.status = "normais recalculadas".into();
    }

    fn flip_normals(&mut self) {
        if self.scene.mode != ObjectMode::Edit {
            self.status = "normais: entre no modo editar".into();
            return;
        }
        self.edit("inverter normais");
        if let Some(bm) = self.scene.edit_mesh_mut() {
            if bm.selected_faces().is_empty() {
                bm.flip_all();
            } else {
                bm.flip_selected_faces();
            }
            self.scene.main.touch_geometry();
        }
        self.touch_select();
        self.status = "normais invertidas".into();
    }

    fn invert_selection(&mut self) {
        if self.scene.mode != ObjectMode::Edit {
            return;
        }
        if let Some(bm) = self.scene.edit_mesh_mut() {
            for v in &mut bm.verts {
                v.sel = !v.sel;
            }
            for e in &mut bm.edges {
                e.sel = !e.sel;
            }
            for f in &mut bm.faces {
                f.sel = !f.sel;
            }
        }
        self.touch_select();
        self.status = "seleção invertida".into();
    }

    fn extrude_click(&mut self) {
        if self.scene.mode != ObjectMode::Edit {
            return;
        }
        self.edit("extrudar");
        if let Some(bm) = self.scene.edit_mesh_mut() {
            if !bm.selected_faces().is_empty() {
                bm.extrude_region(0.2);
                self.scene.main.touch_geometry();
                self.touch_select();
                self.status = "extrusão de 0,2".into();
            }
        }
    }

    fn inset_click(&mut self) {
        if self.scene.mode != ObjectMode::Edit {
            return;
        }
        self.edit("inset");
        if let Some(bm) = self.scene.edit_mesh_mut() {
            if !bm.selected_faces().is_empty() {
                let amount = self.inset_amount;
                bm.inset_selected_faces(amount, 0.0);
                self.scene.main.touch_geometry();
                self.touch_select();
                self.status = format!("inset de {amount:.2}");
            }
        }
    }
}

/// Default target for a new boolean modifier: the first other mesh object in
/// the scene, or `0` ("sem alvo", a pass-through) when there is none.
fn default_boolean_target(main: &Main, id: u32) -> u32 {
    main.objects
        .iter()
        .find(|o| o.id != id && o.kind == ObjectKind::Mesh)
        .map(|o| o.id)
        .unwrap_or(0)
}

/// Turns a screen-space drag line into the world cut plane `(point, normal)`.
/// A perspective camera puts the eye on the plane and uses `cross(d1, d2)`;
/// an orthographic camera keeps the common ray direction and uses
/// `cross(d, o2 - o1)` through `o1`. A zero-length line or parallel rays are
/// degenerate and return `None` (no cut).
fn knife_plane(
    cam: &Camera,
    rect: egui::Rect,
    start: egui::Pos2,
    end: egui::Pos2,
) -> Option<(V3, V3)> {
    if !start.x.is_finite() || !start.y.is_finite() || !end.x.is_finite() || !end.y.is_finite() {
        return None;
    }
    if rect.width() <= 0.0 || rect.height() <= 0.0 || start.distance(end) < 1e-3 {
        return None;
    }
    let (o1, d1) = cam.ray(
        start.x - rect.left(),
        start.y - rect.top(),
        rect.width(),
        rect.height(),
    );
    let (o2, d2) = cam.ray(
        end.x - rect.left(),
        end.y - rect.top(),
        rect.width(),
        rect.height(),
    );
    let (point, normal) = if cam.ortho {
        let delta = o2 - o1;
        if delta.len() < 1e-6 {
            return None;
        }
        let n = d1.cross(delta);
        if n.len() < 1e-6 {
            return None;
        }
        (o1, n.norm())
    } else {
        let n = d1.cross(d2);
        if n.len() < 1e-6 {
            return None;
        }
        (o1, n.norm())
    };
    if !point.x.is_finite() || !point.y.is_finite() || !point.z.is_finite() {
        return None;
    }
    if !normal.x.is_finite() || !normal.y.is_finite() || !normal.z.is_finite() || normal.len() < 0.5
    {
        return None;
    }
    Some((point, normal))
}

/// Largest preview side in pixels; the full PNG keeps the configured size.
fn preview_size(w: u32, h: u32) -> (u32, u32) {
    let w = w.max(1);
    let h = h.max(1);
    let max_side = 960u32;
    let m = w.max(h);
    if m <= max_side {
        (w, h)
    } else {
        let k = max_side as f32 / m as f32;
        (
            ((w as f32 * k).round() as u32).max(1),
            ((h as f32 * k).round() as u32).max(1),
        )
    }
}

/// Renders `views` as the still frame: no grid, axes, selection or wireframe;
/// background per settings; supersampled by `aa` and box-filtered down to
/// exactly `settings.width × settings.height`.
fn render_frame_views(views: &[MeshView], cam: &Camera, settings: &RenderSettings) -> Vec<u8> {
    let s = settings.clamped();
    // Keep pathological presets (e.g. 4K at 4x) from allocating gigabytes:
    // the supersample budget caps the intermediate buffer, never the output.
    let mut aa = s.aa as u32;
    while aa > 1 && (s.width as u64) * (s.height as u64) * (aa as u64) * (aa as u64) > 64_000_000 {
        aa /= 2;
    }
    let opts = Options {
        background: s.background.rgba(),
        grid: false,
        axes: false,
        wireframe: false,
        wire_only: false,
        dim_unselected: false,
        dark: s.background == RenderBackground::Dark,
    };
    let rw = s.width * aa;
    let rh = s.height * aa;
    let raw = render::render(views, cam, rw, rh, &opts);
    if aa == 1 {
        raw
    } else {
        downsample_rgba(&raw, rw, rh, aa)
    }
}

/// Box-filter reduction by an integer `factor` with straight-alpha RGBA.
/// Averaging is done premultiplied so transparent pixels do not darken edges;
/// opaque backgrounds are a plain channel average.
pub(crate) fn downsample_rgba(src: &[u8], sw: u32, sh: u32, factor: u32) -> Vec<u8> {
    let f = factor.max(1);
    if f == 1 {
        return src.to_vec();
    }
    let sw = sw as usize;
    let sh = sh as usize;
    let f = f as usize;
    let ow = (sw / f).max(1);
    let oh = (sh / f).max(1);
    let mut out = vec![0u8; ow * oh * 4];
    let n = (f * f) as u64;
    for y in 0..oh {
        for x in 0..ow {
            let mut sum_a = 0u64;
            let mut sum_r = 0u64;
            let mut sum_g = 0u64;
            let mut sum_b = 0u64;
            for dy in 0..f {
                for dx in 0..f {
                    let sx = x * f + dx;
                    let sy = y * f + dy;
                    if sx >= sw || sy >= sh {
                        continue;
                    }
                    let i = (sy * sw + sx) * 4;
                    if i + 3 >= src.len() {
                        continue;
                    }
                    let a = src[i + 3] as u64;
                    sum_a += a;
                    sum_r += src[i] as u64 * a;
                    sum_g += src[i + 1] as u64 * a;
                    sum_b += src[i + 2] as u64 * a;
                }
            }
            let o = (y * ow + x) * 4;
            let a = (sum_a + n / 2) / n;
            out[o + 3] = a.clamp(0, 255) as u8;
            let half = sum_a / 2;
            if let (Some(r), Some(g), Some(b)) = (
                (sum_r + half).checked_div(sum_a),
                (sum_g + half).checked_div(sum_a),
                (sum_b + half).checked_div(sum_a),
            ) {
                out[o] = r.clamp(0, 255) as u8;
                out[o + 1] = g.clamp(0, 255) as u8;
                out[o + 2] = b.clamp(0, 255) as u8;
            }
        }
    }
    out
}

fn encode_png_rgba(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec())
        .ok_or_else(|| "buffer de imagem inválido".to_string())?;
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn save_png_rgba(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let bytes = encode_png_rgba(w, h, rgba)?;
    io::write_atomic(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cena_nova_tem_cubo_camera_e_luz() {
        let mut m = Model::default();
        m.new_scene();
        let kinds: Vec<ObjectKind> = m.scene.main.objects.iter().map(|o| o.kind).collect();
        assert_eq!(kinds.iter().filter(|k| **k == ObjectKind::Mesh).count(), 1);
        assert_eq!(
            kinds.iter().filter(|k| **k == ObjectKind::Camera).count(),
            1
        );
        assert_eq!(kinds.iter().filter(|k| **k == ObjectKind::Light).count(), 1);
        assert_eq!(m.scene.mode, ObjectMode::Object);
        let active = m
            .scene
            .main
            .active_object_id()
            .expect("o cubo fica selecionado");
        assert_eq!(
            m.scene.main.object(active).map(|o| o.kind),
            Some(ObjectKind::Mesh)
        );
    }

    #[test]
    fn o_workspace_de_sombreamento_usa_o_material_e_o_render_abre_painel_proprio() {
        let mut m = Model::default();
        m.set_workspace(Workspace::Shading);
        assert_eq!(m.workspace, Workspace::Shading);
        assert_eq!(m.shade, Shade::Material);
        assert!(matches!(m.panel, Panel::Material));
        // Render is available now: the software still workspace with its own
        // panel, no "em breve" placeholder.
        m.set_workspace(Workspace::Render);
        assert_eq!(m.workspace, Workspace::Render);
        assert!(matches!(m.panel, Panel::Render));
        assert!(m.show_side);
        assert!(!m.show_rail);
        assert!(!m.status.contains("em breve"), "{}", m.status);
        assert!(m.status.contains("render"), "{}", m.status);
    }

    #[test]
    fn extrudar_a_face_do_cubo_cresce_quatro_faces_e_seis_vertices() {
        let mut m = Model::default();
        let id = m.scene.main.active_object_id().expect("cubo");
        m.enter_edit();
        {
            let bm = m.scene.edit_mesh_mut().expect("modo editar");
            assert_eq!(bm.faces.len(), 6);
            bm.faces[0].sel = true;
        }
        m.extrude_click();
        let bm = m.scene.main.object_mesh(id).expect("malha");
        assert_eq!(bm.faces.len(), 10);
        assert_eq!(bm.verts.len(), 12);
        assert!(m.scene.main.can_undo());
    }

    #[test]
    fn o_transform_de_teclado_move_e_o_esc_restaura_o_snapshot() {
        let mut m = Model::default();
        let id = m.scene.main.active_object_id().expect("cubo");
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        m.start_transform(Tool::Move, egui::pos2(400.0, 300.0), None, rect);
        assert!(m.drag.is_some());
        if let Some(d) = m.drag.as_mut() {
            d.keyboard = true;
        }
        m.update_drag(egui::pos2(430.0, 300.0), rect);
        let moved = m.scene.main.object(id).unwrap().transform.location;
        assert!(moved.len() > 1e-4, "o transform moveu o objeto: {moved:?}");
        m.cancel_drag();
        let restored = m.scene.main.object(id).unwrap().transform.location;
        assert!(restored.len() < 1e-5, "o snapshot voltou: {restored:?}");
        assert!(m.drag.is_none());
    }

    #[test]
    fn os_workspaces_de_uv_escultura_animacao_e_render_funcionam() {
        let mut m = Model::default();
        assert_eq!(m.frame, 1);
        assert!(!m.playing);
        assert_eq!(Shade::Solid.next(), Shade::Wire);
        assert_eq!(Shade::Material.next(), Shade::Solid);
        assert!(Workspace::Model.available());
        assert!(Workspace::Sculpt.available());
        assert!(Workspace::Uv.available());
        assert!(Workspace::Animation.available());
        assert!(
            Workspace::Render.available(),
            "o render de software está disponível"
        );
        m.set_workspace(Workspace::Render);
        assert_eq!(m.workspace, Workspace::Render);
        assert!(!m.status.contains("em breve"), "{}", m.status);
    }

    #[test]
    fn o_arrasto_de_transformar_e_um_passo_so_no_desfazer() {
        let mut m = Model::default();
        let id = m.scene.main.active_object_id().expect("cubo");
        let before = m.scene.main.object(id).unwrap().transform.location;
        m.scene.main.clear_history();
        assert!(!m.dirty);

        // A palette drag: several frames, one gesture key.
        for x in [1.0f32, 2.0, 3.0] {
            m.begin_gesture(format!("transform/{id}"), "transformar");
            m.scene.main.object_mut(id).unwrap().transform.location = v3(x, 0.0, 0.0);
            m.scene.main.touch_transform();
        }
        m.end_gesture();
        assert!(m.dirty, "editar marca o documento como sujo");

        assert!(m.scene.main.undo(), "há um passo para desfazer");
        assert_eq!(
            m.scene.main.object(id).unwrap().transform.location,
            before,
            "o gesto inteiro volta de uma vez"
        );
        assert!(
            !m.scene.main.can_undo(),
            "o arrasto não empilhou um passo por quadro"
        );

        assert!(m.scene.main.redo());
        assert_eq!(
            m.scene.main.object(id).unwrap().transform.location,
            v3(3.0, 0.0, 0.0)
        );
    }

    #[test]
    fn a_operacao_de_malha_volta_no_desfazer_e_refaz() {
        let mut m = Model::default();
        let id = m.scene.main.active_object_id().expect("cubo");
        m.enter_edit();
        {
            let bm = m.scene.edit_mesh_mut().expect("modo editar");
            bm.faces[0].sel = true;
        }
        m.extrude_click();
        assert_eq!(m.scene.main.object_mesh(id).unwrap().faces.len(), 10);
        assert!(m.dirty);

        assert!(m.scene.main.undo());
        assert_eq!(
            m.scene.main.object_mesh(id).unwrap().faces.len(),
            6,
            "extrudar volta inteiro"
        );
        assert!(m.scene.main.redo());
        assert_eq!(
            m.scene.main.object_mesh(id).unwrap().faces.len(),
            10,
            "refazer reaplica a extrusão"
        );
    }

    #[test]
    fn o_dialogo_de_saida_nao_deixa_sair_sem_decisao() {
        let mut m = Model::default();
        assert!(!m.dirty);
        assert!(m.request_leave(Leave::Hub), "documento limpo sai direto");

        m.edit("teste");
        assert!(m.dirty);
        assert!(
            !m.request_leave(Leave::Hub),
            "documento sujo pede o diálogo"
        );
        assert_eq!(m.pending_leave, Some(Leave::Hub));

        // cancelar mantém o trabalho e fecha o diálogo
        assert_eq!(m.resolve_leave(LeaveChoice::Cancel, None).unwrap(), None);
        assert!(m.pending_leave.is_none());
        assert!(m.dirty, "cancelar não pode limpar o sujo");

        // descartar libera a saída
        assert!(!m.request_leave(Leave::Notes));
        assert_eq!(
            m.resolve_leave(LeaveChoice::Discard, None).unwrap(),
            Some(Leave::Notes)
        );
        assert!(!m.dirty);
        assert!(m.pending_leave.is_none());
    }

    #[test]
    fn salvar_no_dialogo_grava_e_limpa_o_sujo() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut m = Model::default();
        let p = root.join("Modelos/peca.tmodel");
        m.save(&p).unwrap();
        m.rel = Some("Modelos/peca.tmodel".into());
        m.edit("teste");
        assert!(!m.request_leave(Leave::Close));

        // sem caminho, salvar não inventa um arquivo: o diálogo fica aberto
        m.rel = None;
        assert!(m.resolve_leave(LeaveChoice::Save, Some(root)).is_err());
        assert!(m.pending_leave.is_some(), "o diálogo continua esperando");
        assert!(m.dirty);

        // com caminho, salva pelo rel e libera a saída
        m.rel = Some("Modelos/peca.tmodel".into());
        let to = m.resolve_leave(LeaveChoice::Save, Some(root)).unwrap();
        assert_eq!(to, Some(Leave::Close));
        assert!(!m.dirty);
        assert!(p.is_file());
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains(io::FORMAT));
    }

    #[test]
    fn escultura_desloca_a_malha_ativa_e_um_traco_volta_no_desfazer() {
        let mut m = Model::default();
        let id = m.scene.main.active_object_id().expect("cubo");
        m.set_workspace(Workspace::Sculpt);
        assert_eq!(m.workspace, Workspace::Sculpt);
        assert_eq!(m.scene.mode, ObjectMode::Object);
        m.scene.main.clear_history();
        let before: Vec<V3> = m
            .scene
            .main
            .object_mesh(id)
            .unwrap()
            .verts
            .iter()
            .map(|v| v.co)
            .collect();
        m.sculpt.brush = SculptBrush::Inflate;
        m.sculpt.radius = 2.5;
        m.sculpt.strength = 1.0;
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        let n = m.sculpt_dab(egui::pos2(400.0, 300.0), rect, V3::default(), true);
        assert!(n > 0, "o dab no centro do viewport deveria tocar o cubo");
        m.end_gesture();
        let after: Vec<V3> = m
            .scene
            .main
            .object_mesh(id)
            .unwrap()
            .verts
            .iter()
            .map(|v| v.co)
            .collect();
        let moved = before
            .iter()
            .zip(after.iter())
            .filter(|(a, b)| (**a - **b).len() > 1e-5)
            .count();
        assert!(moved > 0, "inflar move vértices do cubo");
        assert!(m.dirty);
        assert!(m.scene.main.undo());
        let back: Vec<V3> = m
            .scene
            .main
            .object_mesh(id)
            .unwrap()
            .verts
            .iter()
            .map(|v| v.co)
            .collect();
        for (a, b) in before.iter().zip(back.iter()) {
            assert!(
                (*a - *b).len() < 1e-6,
                "o traço inteiro volta de uma vez: {a:?} vs {b:?}"
            );
        }
        assert!(!m.scene.main.can_undo(), "o traço é um passo só");
        // a second brush: smooth through the same entry point
        m.sculpt.brush = SculptBrush::Smooth;
        let n = m.sculpt_dab(egui::pos2(400.0, 300.0), rect, V3::default(), true);
        m.end_gesture();
        assert!(n > 0);
    }

    #[test]
    fn uv_projeta_a_malha_ativa_e_desfaz_sem_deixar_camada() {
        let mut m = Model::default();
        let id = m.scene.main.active_object_id().expect("cubo");
        m.set_workspace(Workspace::Uv);
        assert_eq!(m.workspace, Workspace::Uv);
        m.scene.main.clear_history();
        assert!(!m.scene.main.object_mesh(id).unwrap().has_uvs());
        let n = m.uv_project_active(UvProjection::PlanarZ);
        assert_eq!(n, 8);
        let bm = m.scene.main.object_mesh(id).unwrap();
        assert_eq!(bm.uvs.len(), bm.verts.len());
        let (lo, hi) = bm.uv_bounds().unwrap();
        assert!(lo[0] >= 0.0 && hi[0] <= 1.0 && (hi[0] - lo[0] - 1.0).abs() < 1e-4);
        assert!(m.dirty);
        assert!(m.scene.main.undo());
        assert!(
            !m.scene.main.object_mesh(id).unwrap().has_uvs(),
            "desfazer tira a camada uv"
        );
        // every projection runs on the cube
        for proj in UvProjection::ALL {
            assert_eq!(m.uv_project_active(proj), 8, "{}", proj.label());
            assert_eq!(m.scene.main.object_mesh(id).unwrap().uvs.len(), 8);
        }
    }

    #[test]
    fn animacao_grava_chaves_no_playhead_e_a_regua_avalia_os_transforms() {
        let mut m = Model::default();
        let id = m.scene.main.active_object_id().expect("cubo");
        m.set_workspace(Workspace::Animation);
        assert_eq!(m.workspace, Workspace::Animation);
        m.scene.main.clear_history();
        assert_eq!(m.frame_time(), 0.0);
        // key 1 at frame 1 (t = 0) with the cube at the origin
        assert!(m.key_active());
        assert!(m.dirty);
        // move to frame 49 (t = 2 s), transform the object and key it
        m.frame = 49;
        assert!((m.frame_time() - 2.0).abs() < 1e-5);
        m.scene.main.object_mut(id).unwrap().transform.location = v3(4.0, 0.0, 0.0);
        m.scene.main.object_mut(id).unwrap().transform.scale = v3(2.0, 2.0, 2.0);
        assert!(m.key_active());
        assert_eq!(m.scene.main.key_count(), 2);
        // frame 25 is t = 1 s: halfway -> x = 2, scale = 1.5
        m.frame = 25;
        m.apply_frame();
        let tf = m.scene.main.object(id).unwrap().transform.clone();
        assert!((tf.location.x - 2.0).abs() < 1e-4, "{:?}", tf.location);
        assert!((tf.scale.x - 1.5).abs() < 1e-4, "{:?}", tf.scale);
        // frame 13 is t = 0.5 s -> x = 1 (linear)
        m.frame = 13;
        m.apply_frame();
        assert!((m.scene.main.object(id).unwrap().transform.location.x - 1.0).abs() < 1e-4);
        // the key button at an existing key replaces it (ease interpolation)
        m.frame = 1;
        m.apply_frame();
        assert!(m.scene.main.object(id).unwrap().anim.key_at(0.0).is_some());
        m.anim_interp = Interp::Ease;
        let x_before = m.scene.main.object(id).unwrap().transform.location.x;
        m.scene.main.object_mut(id).unwrap().transform.location = v3(x_before, 5.0, 0.0);
        assert!(m.key_active());
        assert!(
            (m.scene
                .main
                .object(id)
                .unwrap()
                .anim
                .key_at(0.0)
                .unwrap()
                .location[1]
                - 5.0)
                .abs()
                < 1e-4
        );
        // scrubbing back to frame 25 evaluates with ease now: x stays 2 (midpoint), y = 2.5
        m.frame = 25;
        m.apply_frame();
        let tf = m.scene.main.object(id).unwrap().transform.clone();
        assert!((tf.location.x - 2.0).abs() < 1e-4);
        assert!((tf.location.y - 2.5).abs() < 1e-4, "{:?}", tf.location);
        // remove the key at the playhead, then clear
        m.frame = 49;
        assert!(m.remove_key_active());
        assert_eq!(m.scene.main.object(id).unwrap().anim.len(), 1);
        assert!(m.clear_animation_active());
        assert_eq!(m.scene.main.key_count(), 0);
    }

    #[test]
    fn biblioteca_de_materiais_cria_aplica_exclui_e_persiste_no_cofre() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut m = Model::default();
        m.sync_library(root);
        assert_eq!(
            m.library,
            MaterialLibrary::builtin(),
            "cofre novo recebe a paleta embutida"
        );
        let id = m.scene.main.active_object_id().expect("cubo");
        assert!(m.library_create("cobre", [0.80, 0.50, 0.30], 1.0, 0.30));
        assert!(
            MaterialLibrary::path(root).is_file(),
            "a biblioteca é gravada em Modelos/materiais.json"
        );
        assert!(m.library_apply("cobre"));
        let mats = m.scene.main.object(id).unwrap().materials.clone();
        let mat = m
            .scene
            .main
            .materials
            .iter()
            .find(|x| x.id == mats[0])
            .unwrap();
        assert_eq!(mat.name, "cobre");
        assert_eq!(mat.base_color, [0.80, 0.50, 0.30]);
        assert_eq!(mat.metallic, 1.0);
        assert_eq!(mat.roughness, 0.30);
        // save the object's current material under a second name
        assert!(m.library_save_current("cobre queimado"));
        assert!(m.library.get("cobre queimado").is_some());
        // a fresh model on the same vault reads the library back
        let mut n = Model::default();
        n.sync_library(root);
        assert!(n.library.get("cobre").is_some());
        assert!(n.library.get("cobre queimado").is_some());
        assert_eq!(
            n.library.get("cobre").unwrap().base_color,
            [0.80, 0.50, 0.30]
        );
        assert!(n.library_remove("cobre"));
        let mut o = Model::default();
        o.sync_library(root);
        assert!(
            o.library.get("cobre").is_none(),
            "excluir persiste no arquivo"
        );
        assert!(o.library.get("cobre queimado").is_some());
        assert!(!m.library_create("   ", [0.0; 3], 0.0, 0.5));
        assert!(!m.library_apply("não existe"));
    }

    #[test]
    fn importar_gltf_pelo_modelo_cria_objeto_com_material_e_desfaz() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut positions = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            positions.extend_from_slice(&f.to_le_bytes());
        }
        let mut indices = Vec::new();
        for i in [0u16, 1, 2] {
            indices.extend_from_slice(&i.to_le_bytes());
        }
        let mut bin = positions.clone();
        bin.extend_from_slice(&indices);
        std::fs::write(root.join("tri.bin"), &bin).unwrap();
        let doc = format!(
            r#"{{
              "asset": {{"version": "2.0"}},
              "buffers": [{{"byteLength": {}, "uri": "tri.bin"}}],
              "bufferViews": [{{"buffer": 0, "byteOffset": 0, "byteLength": 36}}, {{"buffer": 0, "byteOffset": 36, "byteLength": 6}}],
              "accessors": [
                {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}},
                {{"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}}
              ],
              "materials": [{{"name": "esmeralda", "pbrMetallicRoughness": {{"baseColorFactor": [0.2, 0.8, 0.5, 1.0], "metallicFactor": 0.1, "roughnessFactor": 0.2}}}}],
              "meshes": [{{"name": "triângulo", "primitives": [{{"attributes": {{"POSITION": 0}}, "indices": 1, "material": 0}}]}}],
              "nodes": [{{"name": "importado", "mesh": 0, "translation": [1.0, 2.0, 3.0]}}],
              "scenes": [{{"nodes": [0]}}]
            }}"#,
            bin.len()
        );
        let path = root.join("tri.gltf");
        std::fs::write(&path, doc).unwrap();
        let mut m = Model::default();
        let before = m.scene.main.objects.len();
        m.scene.main.clear_history();
        let n = m.add_from_gltf(&path).unwrap();
        assert_eq!(n, 1);
        assert_eq!(m.scene.main.objects.len(), before + 1);
        let id = m.scene.main.active_object_id().unwrap();
        let obj = m.scene.main.object(id).unwrap();
        assert_eq!(obj.name, "importado");
        assert_eq!(obj.transform.location, v3(1.0, 2.0, 3.0));
        let bm = m.scene.main.object_mesh(id).unwrap();
        assert_eq!(bm.verts.len(), 3);
        assert_eq!(bm.faces.len(), 1);
        let mat = m
            .scene
            .main
            .materials
            .iter()
            .find(|x| x.id == obj.materials[0])
            .unwrap();
        assert_eq!(mat.name, "esmeralda");
        assert_eq!(mat.base_color, [0.2, 0.8, 0.5]);
        assert!(m.dirty);
        assert!(m.scene.main.undo());
        assert_eq!(
            m.scene.main.objects.len(),
            before,
            "desfazer tira o objeto importado"
        );

        // a malformed file is an error and leaves no undo step behind
        let bad = root.join("ruim.gltf");
        std::fs::write(&bad, "{ não é gltf").unwrap();
        let objects = m.scene.main.objects.len();
        let stacks = (m.scene.main.can_undo(), m.scene.main.can_redo());
        assert!(m.add_from_gltf(&bad).is_err());
        assert_eq!(m.scene.main.objects.len(), objects);
        assert_eq!((m.scene.main.can_undo(), m.scene.main.can_redo()), stacks);
    }

    #[test]
    fn booleano_tem_alvo_padrao_entre_malhas_e_aplica_subtracao() {
        let mut m = Model::default();
        let cube = m.scene.main.active_object_id().expect("cubo");
        assert_eq!(
            default_boolean_target(&m.scene.main, cube),
            0,
            "sem outra malha o alvo padrão é sem alvo"
        );
        let empty = m.scene.main.add_empty("vazio", V3::default());
        m.scene.main.select_only(cube);
        assert_eq!(
            default_boolean_target(&m.scene.main, cube),
            0,
            "vazio não é alvo de booleano"
        );
        let sphere = m.scene.main.add_primitive(Primitive::Sphere, 1.5);
        m.scene.main.object_mut(sphere).unwrap().transform.location = v3(1.0, 0.0, 0.0);
        assert_eq!(default_boolean_target(&m.scene.main, cube), sphere);
        assert_eq!(default_boolean_target(&m.scene.main, sphere), cube);
        assert!(empty != cube);
        assert_eq!(BooleanOp::ALL.len(), 3);
        for op in BooleanOp::ALL {
            assert!(!op.label().is_empty());
            assert!(!op.icon().is_empty());
        }
        assert_eq!(
            Modifier::Boolean {
                op: BooleanOp::Subtract,
                with: sphere
            }
            .label(),
            "booleano"
        );
        let before = m.scene.main.eval_mesh(cube).unwrap();
        m.scene.main.clear_history();
        m.scene.main.add_modifier(
            cube,
            Modifier::Boolean {
                op: BooleanOp::Subtract,
                with: sphere,
            },
        );
        let after = m.scene.main.eval_mesh(cube).unwrap();
        assert!(
            after.signed_volume() < before.signed_volume() - 0.1,
            "subtrair a esfera tira volume do cubo: {} vs {}",
            after.signed_volume(),
            before.signed_volume()
        );
        assert!(
            m.scene.main.undo(),
            "adicionar o modificador é um passo de desfazer"
        );
        assert_eq!(m.scene.main.object(cube).unwrap().modifiers.len(), 0);
    }

    #[test]
    fn faca_ferramenta_e_plano_de_camera_perspectiva_e_ortografica() {
        assert_eq!(Tool::ALL.len(), 9);
        assert!(Tool::ALL.contains(&Tool::Knife));
        assert_eq!(Tool::Knife.label(), "faca");
        assert_eq!(Tool::Knife.glyph(), icons::SLASH);
        assert!(Tool::Knife.tip().contains("Faca (K)"));
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(800.0, 600.0));
        let start = egui::pos2(300.0, 320.0);
        let end = egui::pos2(520.0, 320.0);

        let persp = Camera {
            target: V3::default(),
            yaw: 0.4,
            pitch: 0.3,
            distance: 6.0,
            fov: 42.0,
            ortho: false,
        };
        let (p, n) = knife_plane(&persp, rect, start, end).expect("plano perspectiva");
        let (o1, d1) = persp.ray(
            start.x - rect.left(),
            start.y - rect.top(),
            rect.width(),
            rect.height(),
        );
        let (o2, d2) = persp.ray(
            end.x - rect.left(),
            end.y - rect.top(),
            rect.width(),
            rect.height(),
        );
        assert!((o1 - o2).len() < 1e-5, "origens iguais no olho");
        assert!((p - persp.eye()).len() < 1e-4, "o plano passa pelo olho");
        assert!((n.len() - 1.0).abs() < 1e-4);
        assert!(
            n.dot(d1).abs() < 1e-4 && n.dot(d2).abs() < 1e-4,
            "normal perpendicular às duas direções"
        );

        let ortho = Camera {
            ortho: true,
            ..persp
        };
        let (p2, n2) = knife_plane(&ortho, rect, start, end).expect("plano ortográfico");
        let (oo1, od1) = ortho.ray(
            start.x - rect.left(),
            start.y - rect.top(),
            rect.width(),
            rect.height(),
        );
        let (oo2, od2) = ortho.ray(
            end.x - rect.left(),
            end.y - rect.top(),
            rect.width(),
            rect.height(),
        );
        assert!(od1.dot(od2) > 0.9999, "direções iguais na ortográfica");
        assert!(
            (p2 - oo1).len() < 1e-5,
            "o ponto do plano é a origem do primeiro raio"
        );
        assert!((n2.len() - 1.0).abs() < 1e-4);
        assert!(n2.dot(od1).abs() < 1e-4);
        assert!(n2.dot(oo2 - oo1).abs() < 1e-4);

        assert!(
            knife_plane(&persp, rect, start, start).is_none(),
            "linha nula não corta"
        );
        assert!(
            knife_plane(&ortho, rect, start, start).is_none(),
            "linha nula não corta"
        );
    }

    #[test]
    fn faca_corta_o_cubo_em_um_passo_e_linha_fora_nao_suja_o_desfazer() {
        let mut m = Model::default();
        let id = m.scene.main.active_object_id().expect("cubo");
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        m.scene.main.clear_history();
        let before = m.scene.main.object_mesh(id).unwrap().clone();
        assert_eq!(m.scene.mode, ObjectMode::Object);
        let n = m.knife_cut(egui::pos2(300.0, 300.0), egui::pos2(500.0, 300.0), rect);
        assert!(
            n > 0,
            "a linha pelo centro deveria cortar o cubo: {}",
            m.status
        );
        assert_eq!(
            m.scene.mode,
            ObjectMode::Edit,
            "em modo objeto a faca entra em edição"
        );
        assert!(m.scene.edit_object == Some(id));
        assert_eq!(m.tool, Tool::Knife);
        assert!(m.status.contains("face(s) cortada(s)"), "{}", m.status);
        let after = m.scene.main.object_mesh(id).unwrap();
        assert!(after.faces.len() > before.faces.len());
        assert!(m.dirty);
        assert!(m.scene.main.undo());
        let back = m.scene.main.object_mesh(id).unwrap();
        assert_eq!(
            back.faces.len(),
            before.faces.len(),
            "desfazer restaura as faces"
        );
        assert_eq!(
            back.verts.len(),
            before.verts.len(),
            "desfazer restaura os vértices"
        );
        assert!(!m.scene.main.can_undo(), "o corte é um passo só");

        // a line near the top-left corner misses the cube entirely
        m.scene.main.clear_history();
        let miss = m.knife_cut(egui::pos2(5.0, 5.0), egui::pos2(25.0, 6.0), rect);
        assert_eq!(miss, 0);
        assert!(!m.scene.main.can_undo(), "linha fora não empilha snapshot");
        assert!(
            m.status.contains("nenhuma") || m.status.contains("não cruza"),
            "{}",
            m.status
        );
    }

    #[test]
    fn downsample_box_filtra_rgba_e_preserva_alfa() {
        let src = [
            10, 20, 30, 255, 30, 40, 50, 255, //
            50, 60, 70, 255, 90, 100, 110, 255,
        ];
        let out = downsample_rgba(&src, 2, 2, 2);
        assert_eq!(out, vec![45, 55, 65, 255]);
        // one opaque red pixel + three transparent: premultiplied average
        // keeps red at full strength and alpha at a quarter.
        let mixed = [255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let out = downsample_rgba(&mixed, 2, 2, 2);
        assert_eq!(out, vec![255, 0, 0, 64]);
        assert_eq!(downsample_rgba(&out, 1, 1, 1), out);
    }

    #[test]
    fn render_still_respeita_dimensoes_fundo_alpha_e_aa() {
        let m = Model::default();
        let dark = RenderSettings {
            width: 160,
            height: 90,
            aa: 2,
            background: RenderBackground::Dark,
        };
        let img = m.render_still(&dark);
        assert_eq!(img.len(), 160 * 90 * 4);
        let corner = [img[0], img[1], img[2], img[3]];
        assert_eq!(corner[3], 255, "fundo escuro opaco");
        assert!(
            corner[0] < 40 && corner[1] < 40 && corner[2] < 40,
            "fundo escuro: {corner:?}"
        );
        let ci = (45 * 160 + 80) * 4;
        let center = [img[ci], img[ci + 1], img[ci + 2], img[ci + 3]];
        assert_eq!(center[3], 255);
        assert!(center[..3] != corner[..3], "o cubo aparece no centro");

        let light = RenderSettings {
            background: RenderBackground::Light,
            ..dark.clone()
        };
        let img_light = m.render_still(&light);
        assert_eq!(img_light.len(), img.len());
        assert!(
            img_light[0] > 200 && img_light[1] > 200 && img_light[2] > 200,
            "fundo claro"
        );

        let transparent = RenderSettings {
            background: RenderBackground::Transparent,
            ..dark.clone()
        };
        let img_t = m.render_still(&transparent);
        assert_eq!(img_t.len(), img.len());
        assert_eq!(&img_t[3..4], &[0], "fundo transparente preserva alfa 0");
        assert_eq!(img_t[ci + 3], 255, "o cubo continua opaco");

        let aa1 = RenderSettings {
            aa: 1,
            ..dark.clone()
        };
        let aa4 = RenderSettings { aa: 4, ..dark };
        assert_eq!(
            m.render_still(&aa1).len(),
            160 * 90 * 4,
            "AA não muda dimensões"
        );
        assert_eq!(
            m.render_still(&aa4).len(),
            160 * 90 * 4,
            "AA não muda dimensões"
        );

        // preview is capped at 960 px on the largest side, final keeps size
        assert_eq!(preview_size(1920, 1080), (960, 540));
        assert_eq!(preview_size(640, 480), (640, 480));
        assert_eq!(preview_size(1080, 1920), (540, 960));
    }

    #[test]
    fn salvar_png_do_render_usa_dimensoes_e_alfa_do_render_settings() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("Modelos/quadro.png");
        let mut m = Model::default();
        m.set_workspace(Workspace::Render);
        m.render = RenderSettings {
            width: 64,
            height: 36,
            aa: 1,
            background: RenderBackground::Transparent,
        };
        m.save_png(&path).unwrap();
        assert!(path.is_file());
        let img = image::open(&path).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (64, 36));
        assert_eq!(img.get_pixel(0, 0)[3], 0, "canto transparente no PNG");
        assert_eq!(img.get_pixel(32, 18)[3], 255, "cubo opaco no PNG");
    }

    #[test]
    fn exportar_glb_do_modelo_escreve_arquivo_reimportavel() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("Modelos/cena.glb");
        let m = Model::default();
        gltf::export_glb(&m.scene.main, &path).unwrap();
        assert!(path.is_file(), "export_glb grava na pasta Modelos");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..4], b"glTF");
        let scene = gltf::parse_bytes(&bytes, None).unwrap();
        assert!(!scene.meshes.is_empty(), "o GLB exportado tem malha");
    }

    #[test]
    fn os_seis_pinceis_de_escultura_estao_na_ui_e_tem_rotulos_proprios() {
        assert_eq!(SculptBrush::ALL.len(), 6);
        let labels: HashSet<&str> = SculptBrush::ALL.iter().map(|b| b.label()).collect();
        assert_eq!(labels.len(), 6, "cada pincel tem um rótulo");
        for b in [
            SculptBrush::Inflate,
            SculptBrush::Smooth,
            SculptBrush::Grab,
            SculptBrush::Draw,
            SculptBrush::Flatten,
            SculptBrush::Pinch,
        ] {
            assert!(SculptBrush::ALL.contains(&b));
        }
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        for brush in SculptBrush::ALL {
            let mut m = Model::default();
            let id = m.scene.main.active_object_id().expect("cubo");
            m.scene.main.clear_history();
            m.sculpt.brush = brush;
            m.sculpt.radius = 3.0;
            m.sculpt.strength = 0.5;
            let n = m.sculpt_dab(egui::pos2(400.0, 300.0), rect, v3(0.4, 0.0, 0.0), true);
            m.end_gesture();
            assert!(n > 0, "o pincel {} deveria tocar o cubo", brush.label());
            let moved = m
                .scene
                .main
                .object_mesh(id)
                .map(|bm| bm.verts.len())
                .unwrap_or(0);
            assert!(moved > 0);
            assert!(m.dirty, "{} marca sujo", brush.label());
        }
    }
}
