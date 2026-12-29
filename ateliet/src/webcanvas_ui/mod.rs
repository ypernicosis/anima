//! webcanvas: o estúdio de pesquisa visual do Ateliet.
//!
//! O modelo vive em `ateliet_core::webcanvas`; aqui ficam o ciclo de vida dos
//! canvases nomeados (`WebCanvasWorkspace`), o editor de um canvas
//! (`WebCanvasEditor`), as views nativas do macOS (`native.rs`) e a interface
//! própria (`view.rs` + `chrome.rs`): barra de comando com omnibox multi-URL,
//! mapa espacial, grade de páginas vivas, mesa de comparação, foco, painel de
//! notas e exportação para o cofre.
//!
//! O modo é de tela cheia e não é uma aba de nota: o App guarda
//! `webcanvas_mode` + `WebCanvasWorkspace`, e a sessão antiga com
//! `webcanvas:<nome>` é migrada para o modo no restore.

mod chrome;
pub mod native;
mod view;

use ateliet_core::canvas::Rect as WorldRect;
use ateliet_core::webcanvas::{
    auto_columns, file_stem, grid_cells, host_of, normalize_url, parse_url_batch, Canvas,
    FrameState, Id, LayoutMode, Trail, FRAME_H, FRAME_W,
};
use eframe::egui::{self, pos2, Pos2, Vec2};
use native::{Backend, Placement};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Altura do cabeçalho do quadro no mapa, em unidades do mundo.
pub(crate) const HEADER: f64 = 36.0;
const SAVE_DEBOUNCE: Duration = Duration::from_millis(800);
pub(crate) const POLL: Duration = Duration::from_millis(500);
/// Margem, em pontos de tela, do retângulo visível usado na virtualização.
pub(crate) const CULL_PAD: f32 = 180.0;
/// Abaixo deste zoom a tela inteira fica em lod: sem miniatura nem botões.
pub(crate) const LOD_ZOOM: f32 = 0.35;
/// Quadro mais estreito ou mais baixo que isso na tela também vira lod.
pub(crate) const LOD_MIN_W: f32 = 220.0;
pub(crate) const LOD_MIN_H: f32 = 120.0;
/// Folga entre quadros quando um lote de URLs é aberto em grade no mundo.
pub(crate) const BATCH_GAP: f64 = 48.0;
const ZONE_COLORS: [&str; 6] = [
    "#7a9e7e", "#7c8fb0", "#b08a7c", "#9a7ba8", "#b0a27c", "#7ba8a4",
];

/// O que o editor/workspace pede ao App.
pub enum Out {
    Toast(String),
    /// Salvar a pesquisa como nota do cofre (`Web/<nome>.md`).
    SaveNote {
        name: String,
        markdown: String,
    },
    SwitchCanvas(String),
    CreateCanvas(String),
    RenameCanvas {
        from: String,
        to: String,
    },
    DuplicateCanvas(String),
    DeleteCanvas(String),
    Close,
}

/// O que o App empresta ao desenho.
pub struct Cx {
    pub palette: crate::theme::Palette,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Drag {
    Pan,
    Move(Id),
    Resize(Id),
    Zone(Id),
    Connector(Id),
    TileOrder(Id),
}

pub enum Prompt {
    NewFrame((f64, f64)),
    Address(Id),
    ZoneName(Id),
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum PanelTab {
    #[default]
    Pages,
    Research,
}

pub struct WebCanvasEditor {
    pub name: String,
    pub(crate) file: PathBuf,
    pub canvas: Canvas,
    pub dirty: bool,
    last_change: Option<Instant>,
    // vista do mapa
    pub(crate) pan: Vec2,
    pub(crate) zoom: f32,
    pub(crate) selected: Option<Id>,
    pub(crate) focus: Option<Id>,
    pub(crate) drag: Option<Drag>,
    pub(crate) snap_guides: (Option<f64>, Option<f64>),
    pub(crate) prompt: Option<(Prompt, String)>,
    pub(crate) prompt_focus: bool,
    // busca / omnibox
    pub(crate) omnibox: String,
    pub(crate) focus_omnibox: bool,
    pub(crate) search_hits: Vec<Id>,
    pub(crate) search_at: usize,
    pub(crate) search_for: String,
    pub(crate) pulse: Option<(Id, Instant)>,
    // views nativas e miniaturas
    pub(crate) backends: HashMap<Id, Backend>,
    loaded_url: HashMap<Id, String>,
    pub(crate) thumbs: HashMap<Id, egui::TextureHandle>,
    thumb_asked: HashSet<Id>,
    pub(crate) live: Vec<Id>,
    pub(crate) placements: Vec<(Id, Placement)>,
    pub(crate) canvas_rect: egui::Rect,
    pub(crate) last_zoom_change: Option<Instant>,
    last_poll: Instant,
    // estado de interface (sessão do estúdio, não vai para o JSON)
    pub(crate) layout_ready: bool,
    pub(crate) left_open: bool,
    pub(crate) panel_tab: PanelTab,
    pub(crate) manager_open: bool,
    pub(crate) new_canvas_name: String,
    pub(crate) rename_open: bool,
    pub(crate) rename_name: String,
    pub(crate) rename_focus: bool,
    pub(crate) delete_confirm: Option<String>,
    pub(crate) help_open: bool,
    pub(crate) tile_drag: Option<Id>,
    pub(crate) out: Vec<Out>,
}

impl WebCanvasEditor {
    /// Abre (ou cria) o canvas `name` dentro de `.anima/ateliet/webcanvas/`.
    /// Arquivo corrompido não derruba o app: abre vazio e avisa, sem tocar
    /// no arquivo até a primeira mudança.
    pub fn open(name: &str, dir: PathBuf) -> Result<WebCanvasEditor, String> {
        let stem = file_stem(name).ok_or("nome de webcanvas inválido")?;
        let file = dir.join(format!("{stem}.json"));
        let mut notice = None;
        let canvas = match std::fs::read_to_string(&file) {
            Ok(text) => match Canvas::from_json(&text) {
                Ok(mut c) => {
                    c.name = name.to_string();
                    c
                }
                Err(e) => {
                    notice = Some(format!("{e} — abrindo vazio, o arquivo ficou como estava"));
                    Canvas::new(name)
                }
            },
            Err(_) => Canvas::new(name),
        };
        let pan = egui::vec2(canvas.view.x as f32, canvas.view.y as f32);
        let zoom = canvas.view.zoom as f32;
        let mut editor = WebCanvasEditor {
            name: name.to_string(),
            file,
            canvas,
            dirty: false,
            last_change: None,
            pan,
            zoom,
            selected: None,
            focus: None,
            drag: None,
            snap_guides: (None, None),
            prompt: None,
            prompt_focus: false,
            omnibox: String::new(),
            focus_omnibox: false,
            search_hits: Vec::new(),
            search_at: 0,
            search_for: String::new(),
            pulse: None,
            backends: HashMap::new(),
            loaded_url: HashMap::new(),
            thumbs: HashMap::new(),
            thumb_asked: HashSet::new(),
            live: Vec::new(),
            placements: Vec::new(),
            canvas_rect: egui::Rect::NOTHING,
            last_zoom_change: None,
            last_poll: Instant::now(),
            layout_ready: false,
            left_open: true,
            panel_tab: PanelTab::Pages,
            manager_open: false,
            new_canvas_name: String::new(),
            rename_open: false,
            rename_name: String::new(),
            rename_focus: false,
            delete_confirm: None,
            help_open: false,
            tile_drag: None,
            out: Vec::new(),
        };
        if let Some(n) = notice {
            editor.out.push(Out::Toast(n));
        }
        Ok(editor)
    }

    #[allow(dead_code)]
    pub fn title(&self) -> String {
        format!("webcanvas · {}", self.name)
    }

    pub(crate) fn changed(&mut self) {
        self.dirty = true;
        self.last_change = Some(Instant::now());
    }

    /// Grava já: JSON atômico, um arquivo por canvas. A vista vai junto;
    /// estado de carregamento não importa — ao reabrir tudo nasce dormente.
    pub fn save_now(&mut self) {
        self.canvas.view.x = self.pan.x as f64;
        self.canvas.view.y = self.pan.y as f64;
        self.canvas.view.zoom = self.zoom as f64;
        if let Some(dir) = self.file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match ateliet_core::vault::write_atomic(&self.file, &self.canvas.to_json()) {
            Ok(()) => self.dirty = false,
            Err(e) => self.out.push(Out::Toast(format!(
                "não foi possível salvar o webcanvas: {e}"
            ))),
        }
    }

    pub(crate) fn maybe_save(&mut self, ctx: &egui::Context) {
        if !self.dirty {
            return;
        }
        let Some(at) = self.last_change else { return };
        let elapsed = at.elapsed();
        if elapsed > SAVE_DEBOUNCE {
            self.save_now();
        } else {
            ctx.request_repaint_after(SAVE_DEBOUNCE - elapsed);
        }
    }

    pub(crate) fn overlay_open(&self) -> bool {
        self.manager_open || self.prompt.is_some() || self.help_open
    }

    // ── coordenadas do mapa ──────────────────────────────────────────────

    pub(crate) fn origin(&self) -> Pos2 {
        self.canvas_rect.min + self.pan
    }
    pub(crate) fn to_screen(&self, x: f64, y: f64) -> Pos2 {
        let o = self.origin();
        pos2(o.x + x as f32 * self.zoom, o.y + y as f32 * self.zoom)
    }
    pub(crate) fn to_world(&self, q: Pos2) -> (f64, f64) {
        let o = self.origin();
        (
            ((q.x - o.x) / self.zoom) as f64,
            ((q.y - o.y) / self.zoom) as f64,
        )
    }
    pub(crate) fn frame_rect(&self, id: Id) -> Option<egui::Rect> {
        let f = self.canvas.frame(id)?;
        Some(egui::Rect::from_min_size(
            self.to_screen(f.x, f.y),
            egui::vec2(f.w as f32 * self.zoom, f.h as f32 * self.zoom),
        ))
    }
    pub(crate) fn viewport_world(&self) -> WorldRect {
        let (x0, y0) = self.to_world(self.canvas_rect.min);
        let (x1, y1) = self.to_world(self.canvas_rect.max);
        WorldRect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }
    /// Retângulo de tela que ainda vale desenhar: a área do canvas mais uma
    /// margem pequena, para nada aparecer com um degrau ao arrastar a vista.
    pub(crate) fn visible_rect(&self) -> egui::Rect {
        self.canvas_rect.expand(CULL_PAD)
    }
    /// Lod por zoom e por tamanho: longe, ou pequeno na tela, basta um
    /// retângulo com título e host.
    pub(crate) fn lod(&self, r: egui::Rect) -> bool {
        self.zoom < LOD_ZOOM || r.width() < LOD_MIN_W || r.height() < LOD_MIN_H
    }
    pub(crate) fn frame_at(&self, q: Pos2) -> Option<Id> {
        self.canvas
            .frames
            .iter()
            .rev()
            .find(|f| self.frame_rect(f.id).is_some_and(|r| r.contains(q)))
            .map(|f| f.id)
    }

    pub(crate) fn fit(&mut self) {
        if !self.canvas_rect.is_positive() {
            self.zoom = 1.0;
            self.pan = egui::vec2(360.0, 260.0);
            return;
        }
        let Some(b) = self.canvas.bounds() else {
            self.zoom = 1.0;
            self.pan = self.canvas_rect.size() / 2.0 - egui::vec2(360.0, 260.0);
            return;
        };
        let b = WorldRect {
            x: b.x - 60.0,
            y: b.y - 60.0,
            w: b.w + 120.0,
            h: b.h + 120.0,
        };
        self.zoom = (self.canvas_rect.width() / b.w as f32)
            .min(self.canvas_rect.height() / b.h as f32)
            .clamp(0.05, 1.5);
        self.pan = self.canvas_rect.size() / 2.0
            - egui::vec2((b.x + b.w / 2.0) as f32, (b.y + b.h / 2.0) as f32) * self.zoom;
        self.last_zoom_change = Some(Instant::now());
        self.changed();
    }

    pub(crate) fn go_to(&mut self, id: Id) {
        if self.canvas.layout == LayoutMode::Canvas && self.canvas_rect.is_positive() {
            if let Some(f) = self.canvas.frame(id) {
                let c = egui::vec2((f.x + f.w / 2.0) as f32, (f.y + f.h / 2.0) as f32);
                if self.zoom < 0.6 {
                    self.zoom = 0.8;
                }
                self.pan = self.canvas_rect.size() / 2.0 - c * self.zoom;
                self.last_zoom_change = Some(Instant::now());
                self.changed();
            }
        }
        self.selected = Some(id);
        self.pulse = Some((id, Instant::now()));
    }

    // ── ações ────────────────────────────────────────────────────────────

    /// Abre um lote de URLs (já normalizadas) no canvas atual. No mapa elas
    /// nascem numa grade centralizada na vista; na grade e na comparação
    /// entram no fim da ordem. Devolve os ids criados.
    pub fn add_urls(&mut self, urls: &[String]) -> Vec<Id> {
        if urls.is_empty() {
            return Vec::new();
        }
        let was_empty = self.canvas.frames.is_empty();
        let n = urls.len();
        let cols = if self.canvas_rect.is_positive() {
            auto_columns(
                n,
                WorldRect {
                    x: 0.0,
                    y: 0.0,
                    w: self.canvas_rect.width() as f64,
                    h: self.canvas_rect.height() as f64,
                },
            )
        } else {
            auto_columns(
                n,
                WorldRect {
                    x: 0.0,
                    y: 0.0,
                    w: 1280.0,
                    h: 720.0,
                },
            )
        };
        let rows = n.div_ceil(cols.max(1));
        let block_w = cols as f64 * FRAME_W + cols.saturating_sub(1) as f64 * BATCH_GAP;
        let block_h = rows as f64 * FRAME_H + rows.saturating_sub(1) as f64 * BATCH_GAP;
        let (cx, cy) = if self.canvas_rect.is_positive() {
            let vp = self.viewport_world();
            (vp.x + vp.w / 2.0, vp.y + vp.h / 2.0)
        } else {
            (block_w / 2.0, block_h / 2.0)
        };
        let x0 = cx - block_w / 2.0;
        let y0 = cy - block_h / 2.0;
        let mut ids = Vec::new();
        for (i, url) in urls.iter().enumerate() {
            let col = i % cols.max(1);
            let row = i / cols.max(1);
            let at = (
                x0 + col as f64 * (FRAME_W + BATCH_GAP),
                y0 + row as f64 * (FRAME_H + BATCH_GAP),
            );
            if let Some(id) = self.canvas.add_frame(url, at, None) {
                ids.push(id);
            }
        }
        if let Some(&first) = ids.first() {
            self.canvas.touch(first);
            self.selected = Some(first);
            self.pulse = Some((first, Instant::now()));
            self.changed();
            if was_empty && self.canvas.layout == LayoutMode::Canvas {
                self.fit();
            }
        }
        ids
    }

    /// Ações de página selecionada.
    pub fn toggle_pin(&mut self, id: Id) {
        if let Some(on) = self.canvas.toggle_pin(id) {
            self.changed();
            self.out.push(Out::Toast(if on {
                "página fixada para comparação".into()
            } else {
                "página desafixada".into()
            }));
        }
    }
    pub fn duplicate_frame(&mut self, id: Id) {
        if let Some(copy) = self.canvas.duplicate_frame(id) {
            self.selected = Some(copy);
            self.pulse = Some((copy, Instant::now()));
            self.changed();
            self.out.push(Out::Toast("página duplicada".into()));
        }
    }
    pub fn close_frame(&mut self, id: Id) {
        if self.canvas.close_frame(id) {
            if self.selected == Some(id) {
                self.selected = None;
            }
            if self.focus == Some(id) {
                self.focus = None;
            }
            self.thumb_asked.remove(&id);
            self.thumbs.remove(&id);
            self.changed();
        }
    }
    pub fn open_external(&mut self, id: Id) {
        if let Some(f) = self.canvas.frame(id) {
            if let Err(e) = open::that(&f.url) {
                self.out.push(Out::Toast(format!(
                    "não foi possível abrir no navegador: {e}"
                )));
            }
        }
    }
    pub fn enter_focus(&mut self, id: Id) {
        if self.canvas.frame(id).is_none() {
            return;
        }
        self.canvas.touch(id);
        self.selected = Some(id);
        self.focus = Some(id);
        self.changed();
    }
    pub fn exit_focus(&mut self) {
        self.focus = None;
    }
    pub(crate) fn backend_command(&mut self, id: Id, command: i32) {
        if let Some(b) = self.backends.get_mut(&id) {
            b.command(command);
        }
    }
    pub(crate) fn reload_frame(&mut self, id: Id) {
        self.loaded_url.remove(&id);
        self.backend_command(id, native::CMD_RELOAD);
        if let Some(f) = self.canvas.frame_mut(id) {
            f.state = FrameState::Loading;
        }
        self.pulse = Some((id, Instant::now()));
    }

    pub fn set_layout(&mut self, layout: LayoutMode) {
        if self.canvas.layout != layout {
            self.canvas.layout = layout;
            self.selected = None;
            self.drag = None;
            self.tile_drag = None;
            self.snap_guides = (None, None);
            self.changed();
        }
    }

    /// "Organizar em grade" no mapa: posiciona os quadros em grade a partir
    /// do canto do conteúdo atual e enquadra a vista.
    pub fn arrange_canvas_grid(&mut self) {
        let n = self.canvas.frames.len();
        if n == 0 {
            return;
        }
        let area = WorldRect {
            x: 0.0,
            y: 0.0,
            w: self.canvas_rect.width().max(800.0) as f64,
            h: self.canvas_rect.height().max(500.0) as f64,
        };
        let cols = auto_columns(n, area);
        let origin = self
            .canvas
            .bounds()
            .map(|b| (b.x, b.y))
            .unwrap_or((0.0, 0.0));
        self.canvas.arrange_grid(cols, origin, BATCH_GAP);
        self.fit();
        self.changed();
        self.out
            .push(Out::Toast("quadros organizados em grade".into()));
    }

    /// Adiciona uma zona no centro da vista do mapa.
    pub fn new_zone(&mut self) {
        let (wx, wy) = if self.canvas.layout == LayoutMode::Canvas && self.canvas_rect.is_positive()
        {
            let vp = self.viewport_world();
            (vp.x + vp.w / 2.0, vp.y + vp.h / 2.0)
        } else {
            let b = self.canvas.bounds();
            match b {
                Some(b) => (b.x + b.w + 80.0 + 420.0, b.y + 320.0),
                None => (0.0, 0.0),
            }
        };
        let color = ZONE_COLORS[self.canvas.zones.len() % ZONE_COLORS.len()];
        let id = self.canvas.add_zone(
            "zona",
            color,
            WorldRect {
                x: wx - 420.0,
                y: wy - 320.0,
                w: 840.0,
                h: 640.0,
            },
        );
        self.prompt = Some((Prompt::ZoneName(id), "zona".into()));
        self.prompt_focus = true;
        self.changed();
    }

    /// Comandos da paleta e da barra de status.
    pub fn tidy(&mut self) {
        self.canvas.tidy();
        self.changed();
    }
    pub fn open_search(&mut self) {
        self.omnibox.clear();
        self.search_hits.clear();
        self.focus_omnibox = true;
    }
    pub fn copy_trail(&mut self, ctx: &egui::Context) {
        ctx.copy_text(self.canvas.export_markdown());
        self.out
            .push(Out::Toast("trilha copiada como markdown".into()));
    }
    pub fn copy_research(&mut self, ctx: &egui::Context) {
        ctx.copy_text(self.canvas.export_research_markdown());
        self.out
            .push(Out::Toast("pesquisa copiada como markdown".into()));
    }
    pub fn save_note(&mut self) {
        self.out.push(Out::SaveNote {
            name: self.name.clone(),
            markdown: self.canvas.export_research_markdown(),
        });
    }
    pub fn reopen_closed(&mut self) {
        if let Some(id) = self.canvas.reopen_closed(None) {
            self.go_to(id);
            self.changed();
        }
    }

    pub fn shutdown(&mut self) {
        self.save_now();
        self.backends.clear();
        self.focus = None;
    }

    // ── views vivas ──────────────────────────────────────────────────────

    fn apply_live(&mut self, live: Vec<Id>) {
        if !Backend::available() {
            self.live.clear();
            self.backends.clear();
            return;
        }
        for id in &live {
            self.thumb_asked.remove(id);
            if !self.backends.contains_key(id) {
                match Backend::new() {
                    Ok(b) => {
                        self.backends.insert(*id, b);
                    }
                    Err(e) => {
                        self.out.push(Out::Toast(e));
                        break;
                    }
                }
            }
            if let (Some(f), Some(b)) = (self.canvas.frame(*id), self.backends.get_mut(id)) {
                if self.loaded_url.get(id) != Some(&f.url) {
                    b.load(&f.url);
                    self.loaded_url.insert(*id, f.url.clone());
                }
            }
            if let Some(f) = self.canvas.frame_mut(*id) {
                if f.state == FrameState::Dormant {
                    f.state = FrameState::Loading;
                }
            }
        }
        // quem saiu de vista: miniatura antes de esfriar, uma vez
        for (id, b) in &mut self.backends {
            if !live.contains(id) && !self.thumb_asked.contains(id) {
                b.request_thumbnail();
                self.thumb_asked.insert(*id);
            }
        }
        // despejo LRU das aquecidas
        let warm: Vec<Id> = self.backends.keys().copied().collect();
        for id in self.canvas.evict(&warm, &live) {
            self.backends.remove(&id);
            self.loaded_url.remove(&id);
            self.thumb_asked.remove(&id);
            if let Some(f) = self.canvas.frame_mut(id) {
                f.state = FrameState::Dormant;
            }
        }
        // quadro fechado não segura view
        let existing: HashSet<Id> = self.canvas.frames.iter().map(|f| f.id).collect();
        self.backends.retain(|id, _| existing.contains(id));
        self.live = live;
    }

    /// Vivacidade do mapa: viewport do mundo, zoom e foco.
    pub(crate) fn update_live_canvas(&mut self) {
        if !Backend::available() {
            self.live.clear();
            return;
        }
        let live = self
            .canvas
            .live_set(self.viewport_world(), self.zoom as f64, false, self.focus);
        self.apply_live(live);
    }

    /// Vivacidade da grade/comparação/foco: retângulos de tela visíveis.
    pub(crate) fn update_live_rects(&mut self, visible: &[(Id, egui::Rect)], focus: Option<Id>) {
        if !Backend::available() {
            self.live.clear();
            return;
        }
        let rects: Vec<(Id, WorldRect)> = visible
            .iter()
            .map(|(id, r)| {
                (
                    *id,
                    WorldRect {
                        x: r.min.x as f64,
                        y: r.min.y as f64,
                        w: r.width() as f64,
                        h: r.height() as f64,
                    },
                )
            })
            .collect();
        let live = self.canvas.live_set_with(&rects, false, focus);
        self.apply_live(live);
    }

    /// Lê os snapshots: título, URL, erro, bifurcações, bloqueios,
    /// miniatura pronta, saída do foco. Bifurcar de um pai que já tem o
    /// destino aberto pula para o quadro existente em vez de duplicar.
    pub(crate) fn poll_native(&mut self, ctx: &egui::Context) {
        let due = self.last_poll.elapsed() > POLL;
        if due {
            self.last_poll = Instant::now();
        }
        let ids: Vec<Id> = self.backends.keys().copied().collect();
        for id in ids {
            let Some(b) = self.backends.get(&id) else {
                continue;
            };
            if !due && !b.has_event() {
                continue;
            }
            let Some(snap) = b.snapshot() else { continue };
            if snap.exit_focus && self.focus == Some(id) {
                self.focus = None;
            }
            if !snap.title.is_empty() {
                self.canvas.set_title(id, &snap.title);
            }
            if !snap.url.is_empty() && ateliet_core::webcanvas::navigation_allowed(&snap.url) {
                let mut url_changed = false;
                if let Some(f) = self.canvas.frame_mut(id) {
                    if f.url != snap.url {
                        f.url = snap.url.clone();
                        url_changed = true;
                    }
                    f.state = if snap.loading {
                        FrameState::Loading
                    } else if snap.error.is_empty() && !snap.crashed {
                        FrameState::Ready
                    } else {
                        FrameState::Error
                    };
                }
                if url_changed {
                    self.loaded_url.insert(id, snap.url.clone());
                    self.changed();
                }
            }
            if !snap.thumbnail.is_empty() {
                if let Ok(img) = image::open(&snap.thumbnail) {
                    let img = img.to_rgba8();
                    let size = [img.width() as usize, img.height() as usize];
                    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                    let tex = ctx.load_texture(
                        format!("webcanvas-thumb-{}-{id}", self.name),
                        color,
                        egui::TextureOptions::LINEAR,
                    );
                    self.thumbs.insert(id, tex);
                }
                let _ = std::fs::remove_file(&snap.thumbnail);
            }
            for blocked in &snap.blocked {
                self.out
                    .push(Out::Toast(format!("bloqueado no webcanvas: {blocked}")));
            }
            for fork_url in &snap.forks {
                if let Some(existing) = self.canvas.find_by_url(fork_url) {
                    if existing != id {
                        self.go_to(existing);
                        self.out
                            .push(Out::Toast("esse link já está aberto no canvas".into()));
                        continue;
                    }
                }
                match self.canvas.fork(id, fork_url) {
                    Some(child) => {
                        self.selected = Some(child);
                        self.pulse = Some((id, Instant::now()));
                        self.changed();
                    }
                    None => self
                        .out
                        .push(Out::Toast(format!("endereço fora da política: {fork_url}"))),
                }
            }
        }
    }

    /// Posiciona as views nativas depois de desenhar painéis e diálogos.
    /// `covered` — paleta, configurações, diálogo (ou overlay interno) —
    /// esconde tudo: menu egui nunca fica por baixo de view nativa.
    pub fn sync_native(&mut self, ctx: &egui::Context, frame: &eframe::Frame, covered: bool) {
        let screen = ctx.content_rect();
        // durante o zoom, miniatura no lugar da view: redimensionar a
        // WKWebView a cada passo é reflow da página; transladar (pan) é
        // barato e acompanha o gesto.
        let zooming = self.canvas.layout == LayoutMode::Canvas
            && self.focus.is_none()
            && self
                .last_zoom_change
                .is_some_and(|t| t.elapsed() < Duration::from_millis(140));
        if zooming {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        let placements: HashMap<Id, Placement> =
            self.placements.iter().map(|(id, at)| (*id, *at)).collect();
        for (id, b) in &mut self.backends {
            match placements.get(id) {
                Some(at) if !covered && !zooming && self.live.contains(id) => {
                    b.place(frame, screen, *at)
                }
                _ => b.hide(frame, screen),
            }
        }
    }

    /// Modo desligado, overlay por cima ou app saindo: nenhuma view fica
    /// sobre outra tela.
    pub fn hide_all(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let screen = ctx.content_rect();
        for b in self.backends.values_mut() {
            b.hide(frame, screen);
        }
        self.focus = None;
    }
}

// ── workspace: vários canvases nomeados ──────────────────────────────────

/// Lista os canvases salvos no diretório (nomes sem `.json`, ordenados).
pub fn list_canvases(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.strip_suffix(".json").map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// O canvas modificado mais recentemente (para abrir ao entrar pelo botão).
pub fn latest_canvas(dir: &Path) -> Option<String> {
    let mut best: Option<(SystemTime, String)> = None;
    let rd = std::fs::read_dir(dir).ok()?;
    for e in rd.filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".json") else {
            continue;
        };
        let modified = e
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(t, _)| modified > *t) {
            best = Some((modified, stem.to_string()));
        }
    }
    best.map(|(_, n)| n)
}

#[derive(Default)]
pub struct WebCanvasWorkspace {
    pub editor: Option<WebCanvasEditor>,
    dir: Option<PathBuf>,
    names: Vec<String>,
    pub out: Vec<Out>,
}

impl WebCanvasWorkspace {
    fn refresh_names(&mut self) {
        self.names = self.dir.as_deref().map(list_canvases).unwrap_or_default();
    }

    /// Abre o modo no diretório do cofre, no canvas `name` (ou no mais
    /// recente; se não houver nenhum, cria "pesquisa").
    pub fn open(&mut self, dir: PathBuf, name: Option<&str>) {
        if let Some(mut old) = self.editor.take() {
            old.shutdown();
        }
        let _ = std::fs::create_dir_all(&dir);
        self.dir = Some(dir.clone());
        self.refresh_names();
        let chosen = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => match file_stem(n) {
                Some(_) => n.to_string(),
                None => {
                    self.out
                        .push(Out::Toast("nome de webcanvas inválido".into()));
                    self.default_name(&dir)
                }
            },
            None => self.default_name(&dir),
        };
        match WebCanvasEditor::open(&chosen, dir) {
            Ok(e) => self.editor = Some(e),
            Err(e) => self.out.push(Out::Toast(e)),
        }
        self.refresh_names();
    }

    fn default_name(&self, dir: &Path) -> String {
        latest_canvas(dir)
            .or_else(|| list_canvases(dir).into_iter().next())
            .unwrap_or_else(|| "pesquisa".into())
    }

    pub fn active_editor_mut(&mut self) -> Option<&mut WebCanvasEditor> {
        self.editor.as_mut()
    }

    pub fn active_editor(&self) -> Option<&WebCanvasEditor> {
        self.editor.as_ref()
    }

    #[allow(dead_code)]
    pub fn overlay_open(&self) -> bool {
        self.editor
            .as_ref()
            .is_some_and(WebCanvasEditor::overlay_open)
    }

    pub fn save_now(&mut self) {
        if let Some(e) = self.editor.as_mut() {
            e.save_now();
        }
    }

    pub fn hide_all(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(e) = self.editor.as_mut() {
            e.hide_all(ctx, frame);
        }
    }

    pub fn sync_native(&mut self, ctx: &egui::Context, frame: &eframe::Frame, covered: bool) {
        if let Some(e) = self.editor.as_mut() {
            let covered = covered || e.overlay_open();
            e.sync_native(ctx, frame, covered);
        }
    }

    pub fn shutdown(&mut self) {
        if let Some(mut e) = self.editor.take() {
            e.shutdown();
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &Cx) -> Vec<Out> {
        if self.editor.as_ref().is_some_and(|e| e.manager_open) {
            self.refresh_names();
        }
        let names = self.names.clone();
        let Some(mut editor) = self.editor.take() else {
            return std::mem::take(&mut self.out);
        };
        let outs = editor.show(ui, cx, &names);
        self.editor = Some(editor);
        for o in outs {
            self.handle(o, cx);
        }
        std::mem::take(&mut self.out)
    }

    fn handle(&mut self, out: Out, cx: &Cx) {
        let Some(dir) = self.dir.clone() else {
            self.out.push(Out::Toast("o cofre não está aberto".into()));
            return;
        };
        match out {
            Out::Toast(_) | Out::SaveNote { .. } | Out::Close => self.out.push(out),
            Out::SwitchCanvas(target) => {
                let current = self.editor.as_ref().map(|e| e.name.clone());
                if current.as_deref() == Some(target.as_str()) {
                    return;
                }
                let Some(stem) = file_stem(&target) else {
                    self.out
                        .push(Out::Toast("nome de webcanvas inválido".into()));
                    return;
                };
                let _ = stem;
                if let Some(e) = self.editor.as_mut() {
                    e.save_now();
                }
                match WebCanvasEditor::open(&target, dir.clone()) {
                    Ok(e) => self.editor = Some(e),
                    Err(e) => self.out.push(Out::Toast(e)),
                }
                self.refresh_names();
            }
            Out::CreateCanvas(name) => {
                let Some(stem) = file_stem(&name) else {
                    self.out.push(Out::Toast("dê um nome ao canvas".into()));
                    return;
                };
                let clean = name.trim();
                if list_canvases(&dir).iter().any(|n| n == &stem) {
                    self.out
                        .push(Out::Toast(format!("já existe um canvas “{clean}”")));
                    return;
                }
                if let Some(e) = self.editor.as_mut() {
                    e.save_now();
                }
                match WebCanvasEditor::open(clean, dir.clone()) {
                    Ok(mut e) => {
                        e.save_now();
                        self.editor = Some(e);
                        self.out
                            .push(Out::Toast(format!("canvas “{clean}” criado")));
                    }
                    Err(e) => self.out.push(Out::Toast(e)),
                }
                self.refresh_names();
            }
            Out::RenameCanvas { from, to } => {
                let to = to.trim().to_string();
                let Some(new_stem) = file_stem(&to) else {
                    self.out
                        .push(Out::Toast("nome de webcanvas inválido".into()));
                    return;
                };
                let Some(old_stem) = file_stem(&from) else {
                    return;
                };
                if old_stem == new_stem {
                    self.out
                        .push(Out::Toast("o canvas já tem esse nome".into()));
                    return;
                }
                let old_path = dir.join(format!("{old_stem}.json"));
                let new_path = dir.join(format!("{new_stem}.json"));
                if new_path.exists() {
                    self.out
                        .push(Out::Toast(format!("já existe um canvas “{to}”")));
                    return;
                }
                let is_current = self
                    .editor
                    .as_ref()
                    .is_some_and(|e| file_stem(&e.name).as_deref() == Some(old_stem.as_str()));
                if is_current {
                    if let Some(e) = self.editor.as_mut() {
                        e.save_now();
                    }
                }
                let renamed = if old_path.exists() {
                    std::fs::rename(&old_path, &new_path).map_err(|e| e.to_string())
                } else if is_current {
                    // o arquivo ainda não tinha sido gravado: grava com o nome novo
                    Ok(())
                } else {
                    Err("canvas não encontrado".to_string())
                };
                match renamed {
                    Ok(()) => {
                        if is_current {
                            if let Some(e) = self.editor.as_mut() {
                                e.name = to.clone();
                                e.file = new_path;
                                e.canvas.name = to.clone();
                                e.rename_open = false;
                                e.rename_name.clear();
                                e.save_now();
                            }
                        }
                        self.refresh_names();
                        self.out
                            .push(Out::Toast(format!("canvas renomeado para “{to}”")));
                    }
                    Err(e) => self
                        .out
                        .push(Out::Toast(format!("não foi possível renomear: {e}"))),
                }
            }
            Out::DuplicateCanvas(source) => {
                let Some(source_stem) = file_stem(&source) else {
                    return;
                };
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| file_stem(&e.name).as_deref() == Some(source_stem.as_str()))
                {
                    if let Some(e) = self.editor.as_mut() {
                        e.save_now();
                    }
                }
                let src_path = dir.join(format!("{source_stem}.json"));
                let text = match std::fs::read_to_string(&src_path) {
                    Ok(t) => t,
                    Err(_) => {
                        self.out.push(Out::Toast(
                            "não foi possível ler o canvas para duplicar".into(),
                        ));
                        return;
                    }
                };
                let mut canvas = match Canvas::from_json(&text) {
                    Ok(c) => c,
                    Err(e) => {
                        self.out.push(Out::Toast(e));
                        return;
                    }
                };
                let existing = list_canvases(&dir);
                let mut new_name = format!("{} cópia", source.trim());
                let mut n = 2;
                while existing.iter().any(|x| x == &new_name)
                    || file_stem(&new_name).as_deref() == file_stem(&source).as_deref()
                {
                    new_name = format!("{} cópia {n}", source.trim());
                    n += 1;
                }
                let Some(stem) = file_stem(&new_name) else {
                    return;
                };
                canvas.name = new_name.clone();
                let path = dir.join(format!("{stem}.json"));
                if let Err(e) = ateliet_core::vault::write_atomic(&path, &canvas.to_json()) {
                    self.out
                        .push(Out::Toast(format!("não foi possível duplicar: {e}")));
                    return;
                }
                self.refresh_names();
                self.out
                    .push(Out::Toast(format!("canvas duplicado em “{new_name}”")));
                // abre a cópia para o usuário continuar nela
                let _ = self.handle(Out::SwitchCanvas(new_name), cx);
            }
            Out::DeleteCanvas(name) => {
                let Some(stem) = file_stem(&name) else { return };
                let path = dir.join(format!("{stem}.json"));
                let is_current = self
                    .editor
                    .as_ref()
                    .is_some_and(|e| file_stem(&e.name).as_deref() == Some(stem.as_str()));
                if is_current {
                    if let Some(e) = self.editor.as_mut() {
                        e.save_now();
                    }
                    if let Some(mut e) = self.editor.take() {
                        e.backends.clear();
                    }
                }
                match std::fs::remove_file(&path) {
                    Ok(()) => {
                        self.refresh_names();
                        self.out
                            .push(Out::Toast(format!("canvas “{name}” excluído")));
                        if is_current {
                            let next = self.default_name(&dir);
                            match WebCanvasEditor::open(&next, dir.clone()) {
                                Ok(mut e) => {
                                    e.save_now();
                                    self.editor = Some(e);
                                }
                                Err(e) => self.out.push(Out::Toast(e)),
                            }
                            self.refresh_names();
                        }
                    }
                    Err(e) => {
                        self.out
                            .push(Out::Toast(format!("não foi possível excluir: {e}")));
                        if is_current {
                            // devolve o editor que foi tirado para a exclusão
                            if self.editor.is_none() {
                                if let Ok(e) = WebCanvasEditor::open(&name, dir) {
                                    self.editor = Some(e);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, Rect};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ateliet-webcanvas-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn workspace_cria_troca_renomeia_duplica_e_exclui_canvas() {
        let dir = temp_dir("workspace");
        let mut ws = WebCanvasWorkspace::default();
        ws.open(dir.clone(), Some("pesquisa"));
        assert_eq!(ws.editor.as_ref().unwrap().name, "pesquisa");
        // adiciona um quadro e salva
        let id = ws
            .editor
            .as_mut()
            .unwrap()
            .canvas
            .add_frame("https://a.example/", (0.0, 0.0), None)
            .unwrap();
        ws.editor.as_mut().unwrap().canvas.set_note(id, "nota");
        ws.save_now();
        assert_eq!(list_canvases(&dir), vec!["pesquisa"]);

        ws.handle(
            Out::CreateCanvas("lisboa".into()),
            &Cx {
                palette: crate::theme::Palette::new(&Default::default()),
            },
        );
        assert_eq!(ws.editor.as_ref().unwrap().name, "lisboa");
        assert_eq!(list_canvases(&dir), vec!["lisboa", "pesquisa"]);

        ws.handle(
            Out::SwitchCanvas("pesquisa".into()),
            &Cx {
                palette: crate::theme::Palette::new(&Default::default()),
            },
        );
        assert_eq!(ws.editor.as_ref().unwrap().canvas.frames.len(), 1);
        assert_eq!(
            ws.editor.as_ref().unwrap().canvas.frame(id).unwrap().note,
            "nota"
        );

        let cx = Cx {
            palette: crate::theme::Palette::new(&Default::default()),
        };
        ws.handle(
            Out::RenameCanvas {
                from: "lisboa".into(),
                to: "porto".into(),
            },
            &cx,
        );
        assert!(list_canvases(&dir).contains(&"porto".to_string()));
        assert!(!list_canvases(&dir).contains(&"lisboa".to_string()));

        // duplicar o atual abre a cópia e mantém o original
        ws.handle(Out::DuplicateCanvas("pesquisa".into()), &cx);
        let copy_name = ws.editor.as_ref().unwrap().name.clone();
        assert!(copy_name.starts_with("pesquisa cópia"), "{copy_name}");
        assert_eq!(ws.editor.as_ref().unwrap().canvas.frames.len(), 1);
        assert!(list_canvases(&dir).contains(&"pesquisa".to_string()));

        // excluir a cópia atual cai noutro canvas salvo
        ws.handle(Out::DeleteCanvas(copy_name.clone()), &cx);
        assert!(!list_canvases(&dir).contains(&copy_name));
        assert!(ws.editor.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn roundtrip_de_persistencia_do_editor() {
        let dir = temp_dir("roundtrip");
        let mut e = WebCanvasEditor::open("teste", dir.clone()).unwrap();
        let a = e
            .canvas
            .add_frame("https://a.example/", (10.0, 20.0), None)
            .unwrap();
        let b = e
            .canvas
            .add_frame("https://b.example/", (800.0, 20.0), None)
            .unwrap();
        e.canvas.set_title(a, "A");
        e.canvas.set_note(a, "nota A");
        e.toggle_pin(b);
        e.canvas.set_notes("fio da pesquisa");
        e.canvas.set_layout(LayoutMode::Compare);
        e.canvas.connect(a, b);
        e.save_now();
        let reopened = WebCanvasEditor::open("teste", dir.clone()).unwrap();
        assert_eq!(reopened.canvas.notes, "fio da pesquisa");
        assert_eq!(reopened.canvas.layout, LayoutMode::Compare);
        assert!(reopened.canvas.frame(b).unwrap().pinned);
        assert!(!reopened.canvas.frame(a).unwrap().pinned);
        assert_eq!(reopened.canvas.frame(a).unwrap().note, "nota A");
        assert!(reopened.canvas.trails.contains(&Trail { from: a, to: b }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn abrir_lote_de_urls_em_grade_no_mapa_e_selecionar() {
        let dir = temp_dir("batch");
        let mut e = WebCanvasEditor::open("teste", dir.clone()).unwrap();
        e.canvas_rect = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1200.0, 700.0));
        e.zoom = 1.0;
        e.pan = egui::vec2(0.0, 0.0);
        let batch = parse_url_batch("a.example, b.example\nc.example d.example");
        assert_eq!(batch.urls.len(), 4);
        let ids = e.add_urls(&batch.urls);
        assert_eq!(ids.len(), 4);
        // 2x2 centralizado: determinístico e sem sobreposição
        let rects: Vec<WorldRect> = ids
            .iter()
            .map(|id| e.canvas.frame(*id).unwrap().rect())
            .collect();
        for (i, a) in rects.iter().enumerate() {
            for b in rects.iter().skip(i + 1) {
                assert!(!a.intersects(b));
            }
        }
        assert_eq!(rects[0].y, rects[1].y);
        assert!(rects[2].y > rects[0].y);
        assert_eq!(e.selected, Some(ids[0]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// O modo desenha sem janela em 1280x800 nos três layouts e no foco.
    #[test]
    fn modo_desenha_headless_em_1280x800() {
        let dir = temp_dir("headless");
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let mut e = WebCanvasEditor::open("teste", dir.clone()).unwrap();
        e.add_urls(&parse_url_batch("a.example b.example c.example").urls);
        let bounds = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
        let p = crate::theme::Palette::new(&Default::default());
        for layout in [LayoutMode::Canvas, LayoutMode::Tiles, LayoutMode::Compare] {
            e.canvas.set_layout(layout);
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                };
                let out = crate::testutil::run_ui(&ctx, input, |ui| {
                    let outs = e.show(ui, &Cx { palette: p }, &["teste".into()]);
                    assert!(outs.is_empty() || !matches!(outs.first(), None));
                });
                assert!(
                    !out.shapes.is_empty(),
                    "sem formas desenhadas em {layout:?}"
                );
            }
        }
        // foco e painel de pesquisa também desenham
        let first = e.canvas.frames[0].id;
        e.enter_focus(first);
        for _ in 0..2 {
            let _ = crate::testutil::run_ui(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| {
                    let _ = e.show(ui, &Cx { palette: p }, &["teste".into()]);
                },
            );
        }
        e.exit_focus();
        e.panel_tab = PanelTab::Research;
        let _ = crate::testutil::run_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| {
                let _ = e.show(ui, &Cx { palette: p }, &["teste".into()]);
            },
        );
        // overlays: gerenciador de canvas, ajuda e prompt desenham sem pânico
        e.manager_open = true;
        let _ = crate::testutil::run_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| {
                let _ = e.show(ui, &Cx { palette: p }, &["teste".into()]);
            },
        );
        e.manager_open = false;
        e.help_open = true;
        let _ = crate::testutil::run_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| {
                let _ = e.show(ui, &Cx { palette: p }, &["teste".into()]);
            },
        );
        e.help_open = false;
        e.prompt = Some((Prompt::NewFrame((0.0, 0.0)), String::new()));
        e.prompt_focus = true;
        let _ = crate::testutil::run_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| {
                let _ = e.show(ui, &Cx { palette: p }, &["teste".into()]);
            },
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn vault_with_note(
        tag: &str,
    ) -> (
        crate::app::App,
        egui::Context,
        PathBuf,
        crate::config::VaultConfig,
    ) {
        let root = temp_dir(tag);
        std::fs::write(root.join("Nota.md"), "oi").unwrap();
        let cfg = crate::config::VaultConfig::new(&root);
        let ctx = egui::Context::default();
        let mut app =
            crate::app::App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        app.cfg = Some(cfg.clone());
        app.vault = Some(crate::vault::Vault::open(&root, ctx.clone()));
        app.open("Nota.md", true);
        (app, ctx, root, cfg)
    }

    fn app_frames(app: &mut crate::app::App, ctx: &egui::Context) {
        let bounds = egui::Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            };
            let _ = crate::testutil::run_pass(ctx, input, |ctx| {
                app.update(ctx, &mut eframe::Frame::_new_kittest())
            });
        }
    }

    #[test]
    fn sessao_antiga_com_webcanvas_abre_no_modo_e_nao_em_aba() {
        let root = temp_dir("sessao-antiga");
        std::fs::write(root.join("Nota.md"), "uma nota").unwrap();
        let cfg = crate::config::VaultConfig::new(&root);
        let wc_dir = cfg.dir.join("ateliet/webcanvas");
        std::fs::create_dir_all(&wc_dir).unwrap();
        let mut canvas = Canvas::new("pesquisa");
        canvas
            .add_frame("https://a.example/", (0.0, 0.0), None)
            .unwrap();
        std::fs::write(wc_dir.join("pesquisa.json"), canvas.to_json()).unwrap();
        let sess = cfg.dir.join("ateliet/native-session.json");
        std::fs::create_dir_all(sess.parent().unwrap()).unwrap();
        std::fs::write(
            &sess,
            serde_json::json!({"tabs": ["Nota.md", "webcanvas:pesquisa"], "windows": [], "active": 1}).to_string(),
        )
        .unwrap();
        let ctx = egui::Context::default();
        let mut app =
            crate::app::App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        app.open_vault(&ctx, root.clone());
        assert!(app.webcanvas_mode, "sessão antiga entra no modo");
        assert_eq!(app.mode_label(), "webcanvas");
        assert_eq!(app.tabs.len(), 1, "não cria aba de webcanvas no topo");
        assert_eq!(app.tabs[0].path, "Nota.md");
        let ed = app.active_webcanvas().expect("editor do canvas restaurado");
        assert_eq!(ed.name, "pesquisa");
        assert_eq!(ed.canvas.frames.len(), 1);
        let saved = std::fs::read_to_string(&sess).unwrap();
        assert!(
            !saved.contains("webcanvas:"),
            "sessão nova não guarda a aba falsa: {saved}"
        );
        let status = crate::panels::status_parts(&app, &ctx);
        assert_eq!(status.1, "webcanvas");
        assert_eq!(
            status.2, None,
            "o modo não tem contagem de palavras de nota"
        );
        drop(app);
        drop(ctx);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn modo_webcanvas_no_app_desenha_salva_nota_e_fecha_sem_aba() {
        let (mut app, ctx, root, cfg) = vault_with_note("app-mode");
        app.open_webcanvas("estudio");
        assert!(app.webcanvas_mode);
        assert_eq!(app.tabs.len(), 1, "abrir o modo não cria aba");
        {
            let ed = app.active_webcanvas().unwrap();
            ed.add_urls(&parse_url_batch("a.example b.example c.example").urls);
        }
        for layout in [LayoutMode::Canvas, LayoutMode::Tiles, LayoutMode::Compare] {
            app.active_webcanvas().unwrap().set_layout(layout);
            app_frames(&mut app, &ctx);
            assert!(app.webcanvas_mode);
            assert_eq!(app.tabs.len(), 1);
        }
        // salvar como nota pelo fluxo do modo (Out::SaveNote -> App)
        app.active_webcanvas().unwrap().save_note();
        app_frames(&mut app, &ctx);
        let note = root.join("Web/estudio.md");
        assert!(note.exists(), "a nota foi salva em Web/estudio.md");
        let text = std::fs::read_to_string(&note).unwrap();
        assert!(text.contains("# webcanvas · estudio"), "{text}");
        assert!(text.contains("https://a.example/"), "{text}");
        // persistência do canvas e saída do modo
        app.close_webcanvas();
        assert!(!app.webcanvas_mode);
        assert!(app.webcanvas.active_editor().is_none());
        let file = cfg.dir.join("ateliet/webcanvas/estudio.json");
        assert!(file.exists(), "canvas salvo em {}", file.display());
        assert!(std::fs::read_to_string(&file)
            .unwrap()
            .contains("a.example"));
        drop(app);
        drop(ctx);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn botao_da_ribbon_abre_e_fecha_o_modo() {
        let root = temp_dir("ribbon");
        let cfg = crate::config::VaultConfig::new(&root);
        let ctx = egui::Context::default();
        let mut app =
            crate::app::App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        app.cfg = Some(cfg);
        let bounds = egui::Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(400.0, 120.0));
        let btn = egui::Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(32.0, 32.0));
        let click = |app: &mut crate::app::App, t: f64| {
            let pos = pos2(26.0, 26.0);
            let mk = |events, time| egui::RawInput {
                screen_rect: Some(bounds),
                time: Some(time),
                events,
                ..Default::default()
            };
            let draw = |app: &mut crate::app::App, ctx: &egui::Context, input: egui::RawInput| {
                let _ = crate::testutil::run_ui(ctx, input, |ui| {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(btn), |ui| {
                        app.webcanvas_ribbon_button(ui);
                    });
                });
            };
            draw(app, &ctx, mk(vec![egui::Event::PointerMoved(pos)], t));
            draw(
                app,
                &ctx,
                mk(
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    }],
                    t + 0.02,
                ),
            );
            draw(
                app,
                &ctx,
                mk(
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    }],
                    t + 0.04,
                ),
            );
        };
        click(&mut app, 1.0);
        assert!(app.webcanvas_mode, "o botão da ribbon abre o WebCanvas");
        click(&mut app, 2.0);
        assert!(!app.webcanvas_mode, "o mesmo botão fecha o WebCanvas");
        drop(app);
        drop(ctx);
        let _ = std::fs::remove_dir_all(&root);
    }
}
