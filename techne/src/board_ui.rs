//! The storyboard editor: frames, layers, brushes, onion skin, undo,
//! playback, on the core's drawing engine and the same `.storyboard` files
//! as the web editor.

use techne_core::board::brush::{BrushKind, BrushSettings, Point, Stroke};
use techne_core::board::compose::{self, Options, Overlay, Pictures};
use techne_core::board::doc::{self, BoardDoc, TileKey};
use techne_core::board::tile::{DabMode, Tile, TILE};
use crate::color_ui;
use crate::icons;
use crate::kit;
use eframe::egui::{self, Color32, RichText, Sense};
use egui::epaint::Hsva;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod export;
pub mod home;
mod focus;
mod pages;
mod refs;
mod spread;
#[cfg(test)]
mod spread_tests;
mod studio;
mod timeline;
mod tools;
pub use pages::NewBoard;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Brush(BrushKind),
    Hand,
    Picker,
    /// Page kinds: cut, make and reshape panels.
    Panel,
    /// Page kinds: balloons, captions and sound effects.
    Balloon,
    Fill,
    Lasso,
    /// Lasso que transforma a região selecionada em renda.
    Lace,
    Shape,
    Select,
    Move,
}

enum Edit {
    Tiles { layer: String, tiles: Vec<((i32, i32), Option<Tile>, Option<Tile>)> },
    Structure { before: Value, after: Value, tiles: Vec<(TileKey, Option<Tile>)> },
    /// Several steps undone and redone as one.
    Group(Vec<Edit>),
}

struct StrokeSurface {
    frame: usize,
    layer: String,
    /// Layer origin in the spread coordinate system.
    off: (f32, f32),
    page_offset: f32,
    bounds: Option<egui::Rect>,
    buffer: HashMap<(i32, i32), Tile>,
    before: HashMap<(i32, i32), Option<Tile>>,
    alpha_lock: bool,
}

struct Active {
    stroke: Stroke,
    color: [u8; 3],
    surfaces: Vec<StrokeSurface>,
}

pub struct BoardEditor {
    pub path: String,
    abs: PathBuf,
    pub doc: BoardDoc,
    pics: Pictures,
    pub frame: usize,
    tool: Tool,
    settings: HashMap<BrushKind, BrushSettings>,
    color: [u8; 3],
    /// The same colour as HSV, so the picker keeps its hue while the colour
    /// is dragged through grey.
    hsv: Hsva,
    zoom: f32,
    pan: egui::Vec2,
    fit: bool,
    active: Option<Active>,
    comp: HashMap<(usize, i32, i32), egui::TextureHandle>,
    stale: HashSet<(usize, i32, i32)>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    /// O que esta pilha conta ao histórico unificado do techne.
    pub(crate) history: crate::studios::history::Feed,
    pub dirty: bool,
    last_change: Option<Instant>,
    playing: Option<(Instant, usize)>,
    thumbs: HashMap<String, (u64, egui::TextureHandle)>,
    versions: HashMap<String, u64>,
    thumb_job: Option<(String, u64, std::sync::mpsc::Receiver<egui::ColorImage>)>,
    pub error: Option<String>,
    /// A storyboard to open in a tab (vault path), made from this one.
    pub open: Option<String>,
    /// Tab (false) or Shift+Tab (true), taken from the raw input by the app.
    pub tab_pressed: Option<bool>,
    pg: pages::PageState,
    /// A panel to zoom to (centre x, y, width, height).
    zoom_target: Option<(f32, f32, f32, f32)>,
    tl: timeline::TimelineState,
    rf: refs::RefState,
    ts: tools::ToolState,
    xo: export::ExportOpts,
    fx: focus::FocusState,
    /// The view mirrored (a check of proportions, not a change).
    mirror: bool,
    /// The canvas-first layout used by visual → pintura: full-bleed canvas
    /// with floating widgets. Standalone storyboard tabs keep the classic
    /// layout.
    pub paint_layout: bool,
    paint_widgets: studio::PaintWidgets,
}

impl BoardEditor {
    pub fn open(path: &str, abs: PathBuf) -> Result<BoardEditor, String> {
        let doc = BoardDoc::open(&abs)?;
        Ok(Self::with(path, abs, doc))
    }

    pub fn create(path: &str, abs: PathBuf, kind: &str, w: u32, h: u32) -> Result<BoardEditor, String> {
        let mut doc = BoardDoc::new(kind, w, h, doc::PAPER, 24);
        let mut pics = Pictures::default();
        doc.save(&abs, |d, i| compose::thumbnail_png(d, &mut pics, i))?;
        Ok(Self::with(path, abs, doc))
    }

    /// A new storyboard file from a document made elsewhere (a kind's start).
    pub fn create_doc(path: &str, abs: PathBuf, mut doc: BoardDoc) -> Result<BoardEditor, String> {
        let mut pics = Pictures::default();
        doc.save(&abs, |d, i| compose::thumbnail_png(d, &mut pics, i))?;
        Ok(Self::with(path, abs, doc))
    }

    fn with(path: &str, abs: PathBuf, mut doc: BoardDoc) -> BoardEditor {
        // Resolve legacy first-page-only joins while the original pairs are
        // still intact. Subsequent reorders must keep both page identities.
        if let Some(list) = doc.board["page"]["joined"].as_array().cloned() {
            let pairs: Vec<_> = list.into_iter().map(|entry| {
                let Some(id) = entry.as_str() else { return entry };
                let pair = (0..doc.frame_count()).find(|&i| doc.frame_id(i) == id)
                    .and_then(|i| techne_core::board::pages::facing(&doc.board, i, doc.frame_count()).map(|j| (i, j)));
                pair.map(|(i, j)| json!({ "first": doc.frame_id(i.min(j)), "second": doc.frame_id(i.max(j)) })).unwrap_or(entry)
            }).collect();
            doc.board["page"]["joined"] = json!(pairs);
        }
        let pg = pages::PageState::new(doc.kind());
        let paint_widgets = studio::PaintWidgets::new(doc.kind());
        let settings = BrushKind::ALL.iter().map(|k| (*k, BrushSettings::defaults(*k))).collect();
        let color = [0x23, 0x22, 0x1f];
        BoardEditor {
            path: path.to_string(),
            abs,
            doc,
            pics: Pictures::default(),
            frame: 0,
            tool: Tool::Brush(BrushKind::Pencil),
            settings,
            color,
            hsv: Hsva::from(Color32::from_rgb(color[0], color[1], color[2])),
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            fit: true,
            active: None,
            comp: HashMap::new(),
            stale: HashSet::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            history: crate::studios::history::Feed::fresh(),
            dirty: false,
            last_change: None,
            playing: None,
            thumbs: HashMap::new(),
            versions: HashMap::new(),
            thumb_job: None,
            error: None,
            open: None,
            tab_pressed: None,
            pg,
            zoom_target: None,
            tl: timeline::TimelineState::default(),
            rf: refs::RefState::default(),
            ts: tools::ToolState::default(),
            xo: export::ExportOpts::default(),
            fx: focus::FocusState::default(),
            mirror: false,
            paint_layout: false,
            paint_widgets,
        }
    }

    pub(crate) fn moved(&mut self, path: &str, abs: PathBuf) {
        self.path = path.to_owned();
        self.abs = abs;
    }

    pub fn save(&mut self) {
        self.commit_float();
        if !self.dirty {
            return;
        }
        let pics = &mut self.pics;
        match self.doc.save(&self.abs, |d, i| compose::thumbnail_png(d, pics, i)) {
            Ok(()) => {
                self.dirty = false;
                self.last_change = None;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Não foi possível salvar: {e}")),
        }
    }

    fn schedule_save(&mut self) {
        self.dirty = true;
        self.last_change = Some(Instant::now());
    }

    fn changed(&mut self) {
        self.schedule_save();
        let id = self.doc.frame_id(self.frame);
        *self.versions.entry(id).or_default() += 1;
    }

    fn invalidate(&mut self) {
        self.stale.extend(self.comp.keys().copied());
    }

    /// The colour in hand and its HSV twin kept in step.
    fn set_color(&mut self, rgb: [u8; 3]) {
        self.color = rgb;
        self.hsv = Hsva::from(Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
    }

    fn set_hsv(&mut self, hsv: Hsva) {
        self.hsv = hsv;
        let c = Color32::from(hsv);
        self.color = [c.r(), c.g(), c.b()];
    }

    fn color_hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.color[0], self.color[1], self.color[2])
    }

    fn recent_colors(&self) -> Vec<String> {
        self.doc.board["recent"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
    }

    /// Keep the last colours for the picker's "Recentes" row.
    fn remember_color(&mut self, hex: &str) {
        let hex = hex.trim().to_ascii_lowercase();
        if !hex.starts_with('#') || hex.len() != 7 {
            return;
        }
        let mut list = self.recent_colors();
        if list.first().is_some_and(|c| c.eq_ignore_ascii_case(&hex)) {
            return;
        }
        list.retain(|c| !c.eq_ignore_ascii_case(&hex));
        list.insert(0, hex);
        list.truncate(10);
        self.doc.board["recent"] = json!(list);
        self.schedule_save();
    }

    fn set_palette(&mut self, colors: Vec<String>) {
        self.doc.board["palette"] = json!(colors);
        self.schedule_save();
    }

    fn add_to_palette(&mut self, hex: &str) {
        let hex = hex.trim().to_ascii_lowercase();
        let mut list = self.doc.palette();
        if !hex.starts_with('#') || hex.len() != 7 || list.iter().any(|c| c.eq_ignore_ascii_case(&hex)) {
            return;
        }
        list.push(hex);
        self.set_palette(list);
    }

    fn remove_from_palette(&mut self, hex: &str) {
        let mut list = self.doc.palette();
        if list.len() <= 1 {
            return;
        }
        list.retain(|c| !c.eq_ignore_ascii_case(hex));
        self.set_palette(list);
    }

    fn reset_palette(&mut self) {
        self.set_palette(doc::DEFAULT_PALETTE.iter().map(|c| c.to_string()).collect());
    }

    /// Pushes one local edit and its label into the unified history.
    fn push_history(&mut self, edit: Edit, label: &str) {
        self.undo.push(edit);
        self.redo.clear();
        self.history.push(label);
    }

    fn structure(&mut self, f: impl FnOnce(&mut BoardDoc)) {
        let before = self.doc.board.clone();
        let tiles_before: Vec<TileKey> = self.doc.tiles.keys().cloned().collect();
        let snapshot: Vec<(TileKey, Option<Tile>)> = tiles_before
            .iter()
            .map(|k| {
                self.doc.ensure_decoded(k);
                (k.clone(), self.doc.tiles.get(k).and_then(|s| s.tile.clone()))
            })
            .collect();
        f(&mut self.doc);
        let after = self.doc.board.clone();
        // keep the tiles a deletion dropped, so undo brings them back
        let gone: Vec<(TileKey, Option<Tile>)> = snapshot.into_iter().filter(|(k, _)| !self.doc.tiles.contains_key(k)).collect();
        self.push_history(Edit::Structure { before, after, tiles: gone }, "editar quadro");
        self.frame = self.frame.min(self.doc.frame_count().saturating_sub(1));
        self.invalidate();
        self.changed();
    }

    /// Lay a layer onto the drawing layer under it, and take it out of this frame.
    fn merge_down(&mut self, id: &str) {
        let f = self.frame;
        let ids = self.doc.frame_layers(f);
        let Some(pos) = ids.iter().position(|x| x == id).filter(|p| *p > 0) else { return };
        let lower = ids[pos - 1].clone();
        let tiles = techne_core::board::paint::merge_down(&mut self.doc, &mut self.pics, id, &lower);
        let before = self.doc.board.clone();
        let snapshot: Vec<(TileKey, Option<Tile>)> = self.doc.tiles.keys().filter(|k| k.0 == id).cloned().collect::<Vec<_>>().into_iter().map(|k| {
            self.doc.ensure_decoded(&k);
            let t = self.doc.tiles.get(&k).and_then(|s| s.tile.clone());
            (k, t)
        }).collect();
        self.doc.remove_from_frame(f, id);
        self.doc.board["frames"][f]["active"] = json!(lower);
        self.doc.drop_unused();
        let after = self.doc.board.clone();
        let gone: Vec<(TileKey, Option<Tile>)> = snapshot.into_iter().filter(|(k, _)| !self.doc.tiles.contains_key(k)).collect();
        self.doc.mark_layer(&lower);
        self.doc.mark_frame(f);
        self.push_history(Edit::Group(vec![Edit::Tiles { layer: lower, tiles }, Edit::Structure { before, after, tiles: gone }]), "juntar camadas");
        self.invalidate();
        self.changed();
    }

    fn apply_edit(&mut self, e: &Edit, undo: bool) {
        match e {
            Edit::Tiles { layer, tiles } => {
                for (k, before, after) in tiles {
                    let t = if undo { before } else { after };
                    self.doc.set_tile(layer, k.0, k.1, t.clone());
                }
                self.doc.mark_layer(layer);
                // every page showing the layer has a new picture (the facing one of a spread too)
                for i in 0..self.doc.frame_count() {
                    if self.doc.frame_layers(i).iter().any(|x| x == layer) {
                        let id = self.doc.frame_id(i);
                        *self.versions.entry(id).or_default() += 1;
                    }
                }
            }
            Edit::Structure { before, after, tiles } => {
                self.doc.board = if undo { before.clone() } else { after.clone() };
                if undo {
                    for (k, t) in tiles {
                        self.doc.set_tile(&k.0, k.1, k.2, t.clone());
                    }
                }
                self.frame = self.frame.min(self.doc.frame_count().saturating_sub(1));
                for i in 0..self.doc.frame_count() {
                    self.doc.mark_frame(i);
                }
            }
            Edit::Group(steps) => {
                if undo {
                    for s in steps.iter().rev() {
                        self.apply_edit(s, true);
                    }
                } else {
                    for s in steps {
                        self.apply_edit(s, false);
                    }
                }
            }
        }
        self.invalidate();
        self.changed();
    }

    pub(crate) fn undo(&mut self) -> bool {
        if let Some(e) = self.undo.pop() {
            self.apply_edit(&e, true);
            self.redo.push(e);
            self.history.note_undo();
            true
        } else {
            false
        }
    }

    pub(crate) fn redo(&mut self) -> bool {
        if let Some(e) = self.redo.pop() {
            self.apply_edit(&e, false);
            self.undo.push(e);
            self.history.note_redo();
            true
        } else {
            false
        }
    }

    fn brush(&self) -> Option<BrushKind> {
        match self.tool {
            Tool::Brush(k) => Some(k),
            _ => None,
        }
    }

    // ── strokes ────────────────────────────────────────────────────────────

    fn begin(&mut self, at: egui::Pos2) -> Result<(), String> {
        let Some(kind) = self.brush() else { return Ok(()) };
        let layer = self.doc.active_layer(self.frame);
        let l = self.doc.layer(&layer).clone();
        if l["kind"].as_str().unwrap_or("raster") != "raster" {
            return Err("Pick a drawing layer to draw on.".into());
        }
        if l["locked"].as_bool() == Some(true) {
            return Err("This layer is locked.".into());
        }
        if l["visible"].as_bool() == Some(false) {
            return Err("This layer is hidden.".into());
        }
        let mut surfaces = vec![self.stroke_surface(self.frame, &layer, 0.0)];
        if let Some((j, off)) = self.joined_facing() {
            if let Some(target) = self.spread_target(&layer, j) {
                surfaces.push(self.stroke_surface(j, &target, off));
            }
        }
        let mut a = Active { stroke: Stroke::new(kind, self.settings[&kind]), color: self.color, surfaces };
        let dabs = a.stroke.add(Point { x: at.x, y: at.y, p: 1.0 });
        self.active = Some(a);
        self.paint(dabs);
        Ok(())
    }

    fn stroke_surface(&self, frame: usize, layer: &str, page_offset: f32) -> StrokeSurface {
        let l = self.doc.layer(layer);
        let off = (l["x"].as_f64().unwrap_or(0.0).round() as f32 + page_offset, l["y"].as_f64().unwrap_or(0.0).round() as f32);
        let bounds = (!self.doc.infinite()).then(|| egui::Rect::from_min_size(egui::pos2(page_offset - off.0, -off.1), egui::vec2(self.doc.width() as f32, self.doc.height() as f32)));
        StrokeSurface { frame, layer: layer.into(), off, page_offset, bounds, buffer: HashMap::new(), before: HashMap::new(), alpha_lock: l["alphaLock"].as_bool() == Some(true) }
    }

    fn paint(&mut self, dabs: Vec<techne_core::board::brush::Dab>) {
        let Some(a) = &mut self.active else { return };
        let t = TILE as f32;
        for surface in &mut a.surfaces {
            for d in &dabs {
                let (x, y) = (d.x - surface.off.0, d.y - surface.off.1);
                let mut area = egui::Rect::from_min_max(egui::pos2(x - d.radius - 1.0, y - d.radius - 1.0), egui::pos2(x + d.radius + 1.0, y + d.radius + 1.0));
                if let Some(bounds) = surface.bounds { area = area.intersect(bounds); }
                if !area.is_positive() { continue; }
                for (tx, ty) in doc::tiles_in(area.min.x, area.min.y, area.max.x, area.max.y) {
                    let tile_origin = egui::vec2(tx as f32 * t, ty as f32 * t);
                    let clip = surface.bounds.map(|b| b.translate(-tile_origin)).unwrap_or_else(|| egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(t, t)));
                    let bounds = (clip.min.x as i32, clip.min.y as i32, clip.max.x as i32, clip.max.y as i32);
                    let (lx, ly) = (x - tile_origin.x, y - tile_origin.y);
                    if a.stroke.kind.direct() {
                        surface.before.entry((tx, ty)).or_insert_with(|| self.doc.tile(&surface.layer, tx, ty).cloned());
                        let tile = self.doc.tile_mut(&surface.layer, tx, ty);
                        tile.dab_clipped(lx, ly, d.radius, d.hardness, a.color, d.alpha, if surface.alpha_lock { DabMode::Atop } else { d.mode }, bounds);
                    } else {
                        surface.buffer.entry((tx, ty)).or_default().dab_clipped(lx, ly, d.radius, d.hardness, a.color, d.alpha, d.mode, bounds);
                    }
                }
                // Composites use page coordinates, independent of the layer offset.
                let page_off = surface.page_offset;
                for (tx, ty) in doc::tiles_in(area.min.x + surface.off.0 - page_off, area.min.y + surface.off.1, area.max.x + surface.off.0 - page_off, area.max.y + surface.off.1) {
                    self.stale.insert((surface.frame, tx, ty));
                }
            }
        }
    }

    fn finish(&mut self, at: Option<egui::Pos2>) {
        let Some(mut a) = self.active.take() else { return };
        let end = a.stroke.end(at.map(|p| Point { x: p.x, y: p.y, p: 1.0 }));
        self.active = Some(a);
        self.paint(end);
        let a = self.active.take().unwrap();
        let mut edits = Vec::new();
        for surface in a.surfaces {
            let mut tiles = Vec::new();
            if a.stroke.kind.direct() {
                for (k, before) in surface.before {
                    let after = self.doc.tile(&surface.layer, k.0, k.1).cloned();
                    tiles.push((k, before, after));
                }
            } else {
                for (k, buf) in surface.buffer {
                    let before = self.doc.tile(&surface.layer, k.0, k.1).cloned();
                    if a.stroke.kind == BrushKind::Eraser && before.is_none() { continue; }
                    self.doc.tile_mut(&surface.layer, k.0, k.1).merge(&buf, a.stroke.s.opacity, a.stroke.kind == BrushKind::Eraser, surface.alpha_lock);
                    let after = self.doc.tile(&surface.layer, k.0, k.1).cloned();
                    tiles.push((k, before, after));
                }
            }
            if !tiles.is_empty() {
                self.doc.mark_layer(&surface.layer);
                *self.versions.entry(self.doc.frame_id(surface.frame)).or_default() += 1;
                edits.push(Edit::Tiles { layer: surface.layer, tiles });
            }
        }
        if !edits.is_empty() {
            self.push_history(Edit::Group(edits), "traço");
            self.changed();
        }
    }

    /// Empties the local stack and tells the unified history.
    pub(crate) fn clear_undo(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.history.clear();
    }

    // ── drawing the canvas ─────────────────────────────────────────────────

    fn composite(&mut self, ctx: &egui::Context, k: (usize, i32, i32)) -> egui::TextureHandle {
        let t = TILE as i32;
        let overlay = self.active.as_ref().filter(|a| !a.stroke.kind.direct()).and_then(|a| a.surfaces.iter().find(|s| s.frame == k.0).map(|s| Overlay { layer: &s.layer, tiles: &s.buffer, opacity: a.stroke.s.opacity, erase: a.stroke.kind == BrushKind::Eraser, alpha_lock: s.alpha_lock }));
        let opts = Options { background: true, onion: self.playing.is_none() && !self.is_pages(), overlay, exporting: false };
        let px = compose::region(&mut self.doc, &mut self.pics, k.0, k.1 * t, k.2 * t, TILE, TILE, &opts);
        let img = egui::ColorImage::from_rgba_premultiplied([TILE, TILE], &px);
        match self.comp.get_mut(&k) {
            Some(tex) => { tex.set(img, TILE_TEX); tex.clone() }
            None => {
                let tex = ctx.load_texture(format!("board:{}:{}:{}:{}", self.path, k.0, k.1, k.2), img, TILE_TEX);
                self.comp.insert(k, tex.clone());
                tex
            }
        }
    }

    /// The facing page of this page when the storyboard shows spreads, and
    /// its offset from this page (canvas units).
    fn spread(&self) -> Option<(usize, f32)> {
        if !self.is_pages() {
            return None;
        }
        let j = techne_core::board::pages::facing(&self.doc.board, self.frame, self.doc.frame_count())?;
        let w = self.doc.width() as f32;
        Some((j, if techne_core::board::pages::is_left(&self.doc.board, self.frame) { w } else { -w }))
    }

    fn draw_facing(&mut self, ui: &egui::Ui, painter: &egui::Painter, origin: egui::Pos2, j: usize, off: f32, p: crate::theme::Palette) {
        let joined = self.is_joined();
        let facing_origin = origin + egui::vec2(off * self.zoom, 0.0);
        let r = egui::Rect::from_min_size(facing_origin, egui::vec2(self.doc.width() as f32, self.doc.height() as f32) * self.zoom);
        painter.add(egui::Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(if p.dark { 90 } else { 30 }) }.as_shape(r, 2.0));
        self.draw_page_tiles(ui, painter, facing_origin, j, false);
        self.page_decorations(ui, painter, facing_origin, j);
        // the other page is shown, not edited: a light veil (none when joined) and the spine
        if !joined {
            painter.rect_filled(r, 0.0, if p.dark { Color32::from_black_alpha(70) } else { Color32::from_white_alpha(70) });
        }
        let spine = if off > 0.0 { r.left() } else { r.right() };
        painter.vline(spine, r.y_range(), egui::Stroke::new(1.0_f32, Color32::from_black_alpha(60)));
        if !joined && ui.rect_contains_pointer(r) {
            painter.text(r.center_top() + egui::vec2(0.0, 10.0), egui::Align2::CENTER_TOP, "Clique para desenhar nesta página", egui::FontId::proportional(11.0), p.faint);
        }
    }

    fn draw_page_tiles(&mut self, ui: &egui::Ui, clip: &egui::Painter, origin: egui::Pos2, frame: usize, mirror: bool) {
        let stage = clip.clip_rect();
        let (cw, ch) = (self.doc.width() as f32, self.doc.height() as f32);
        let to_canvas = |pos: egui::Pos2| {
            let x = (pos.x - origin.x) / self.zoom;
            egui::pos2(if mirror { cw - x } else { x }, (pos.y - origin.y) / self.zoom)
        };
        let (a0, a1) = (to_canvas(stage.min), to_canvas(stage.max));
        let view0 = egui::pos2(a0.x.min(a1.x), a0.y.min(a1.y));
        let view1 = egui::pos2(a0.x.max(a1.x), a0.y.max(a1.y));
        let (vx0, vy0, vx1, vy1) = if self.doc.infinite() { (view0.x, view0.y, view1.x, view1.y) } else { (view0.x.max(0.0), view0.y.max(0.0), view1.x.min(cw), view1.y.min(ch)) };
        let mut budget = 6;
        let mut pending = false;
        if vx0 < vx1 && vy0 < vy1 {
            let mut visible: Vec<_> = doc::tiles_in(vx0, vy0, vx1, vy1).map(|(x, y)| (frame, x, y)).collect();
            // Existing dirty tiles first: a stroke must not wait for untouched paper.
            visible.sort_by_key(|k| (!self.stale.contains(k), !self.comp.contains_key(k)));
            for k in visible {
                let need = !self.comp.contains_key(&k) || self.stale.contains(&k);
                let tex = if need && budget > 0 {
                    budget -= 1;
                    self.stale.remove(&k);
                    Some(self.composite(ui.ctx(), k))
                } else {
                    if need {
                        pending = true;
                    }
                    self.comp.get(&k).cloned()
                };
                if let Some(tex) = tex {
                    let t = TILE as f32;
                    let r = egui::Rect::from_min_size(egui::pos2(origin.x + k.1 as f32 * t * self.zoom, origin.y + k.2 as f32 * t * self.zoom), egui::vec2(t, t) * self.zoom);
                    // bounded pages: only the part inside the page
                    let mut uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    let mut rr = r;
                    if !self.doc.infinite() {
                        let page = egui::Rect::from_min_size(origin, egui::vec2(cw, ch) * self.zoom);
                        let inter = r.intersect(page);
                        if inter.width() <= 0.0 || inter.height() <= 0.0 {
                            continue;
                        }
                        uv = egui::Rect::from_min_max(egui::pos2((inter.min.x - r.min.x) / r.width(), (inter.min.y - r.min.y) / r.height()), egui::pos2((inter.max.x - r.min.x) / r.width(), (inter.max.y - r.min.y) / r.height()));
                        rr = inter;
                    }
                    if mirror {
                        // drawn as in a mirror: the tile's place and its picture flipped
                        let pw = cw * self.zoom;
                        let x0 = origin.x + pw - (rr.max.x - origin.x);
                        rr = egui::Rect::from_min_size(egui::pos2(x0, rr.min.y), rr.size());
                        let mut mesh = egui::Mesh::with_texture(tex.id());
                        mesh.add_rect_with_uv(rr, uv, Color32::WHITE);
                        // the picture's columns in reverse
                        for v in mesh.vertices.iter_mut() {
                            v.uv.x = uv.min.x + uv.max.x - v.uv.x;
                        }
                        clip.add(egui::Shape::mesh(mesh));
                        continue;
                    }
                    clip.image(tex.id(), rr, uv, Color32::WHITE);
                }
            }
        }
        if pending {
            ui.ctx().request_repaint();
        }
    }

    fn origin(&self, stage: egui::Rect) -> egui::Pos2 {
        if self.doc.infinite() {
            stage.center() + self.pan
        } else {
            stage.center() + self.pan - egui::vec2(self.doc.width() as f32, self.doc.height() as f32) * self.zoom / 2.0
        }
    }

    fn canvas_ui(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) -> Option<String> {
        let mut toast = None;
        let stage = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(stage, Sense::click_and_drag());
        ui.painter().rect_filled(stage, 0.0, if p.dark { Color32::from_gray(22) } else { Color32::from_rgb(0xec, 0xec, 0xe9) });
        let spread = self.spread();
        if self.fit && !self.doc.infinite() {
            let (w, h) = (self.doc.width() as f32, self.doc.height() as f32);
            // a spread fits both pages, the pair centred
            let fw = if spread.is_some() { 2.0 * w } else { w };
            self.zoom = ((stage.width() - 60.0) / fw).min((stage.height() - 60.0) / h).clamp(0.05, 8.0);
            self.pan = egui::vec2(-spread.map(|s| s.1 / 2.0).unwrap_or(0.0) * self.zoom, 0.0);
        }
        if let Some((cx, cy, w, h)) = self.zoom_target.take() {
            self.zoom = ((stage.width() - 60.0) / w).min((stage.height() - 60.0) / h).clamp(0.05, 8.0);
            self.fit = false;
            let size = egui::vec2(self.doc.width() as f32, self.doc.height() as f32) * self.zoom;
            self.pan = size / 2.0 - egui::vec2(cx, cy) * self.zoom;
        }
        let origin = self.origin(stage);
        let mirror = self.mirror && !self.is_pages() && !self.doc.infinite();
        let mw = self.doc.width() as f32;
        let to_canvas = move |pos: egui::Pos2, z: f32, o: egui::Pos2| {
            let x = (pos.x - o.x) / z;
            egui::pos2(if mirror { mw - x } else { x }, (pos.y - o.y) / z)
        };
        // zoom with the wheel at the pointer
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta);
            let pinch = ui.input(|i| i.zoom_delta());
            let factor = if pinch != 1.0 { pinch } else { (1.0 + scroll.y * 0.0025).clamp(0.5, 2.0) };
            if factor != 1.0 {
                if let Some(ptr) = resp.hover_pos() {
                    let before = to_canvas(ptr, self.zoom, origin);
                    self.zoom = (self.zoom * factor).clamp(0.05, 16.0);
                    self.fit = false;
                    let o2 = self.origin(stage);
                    let after = egui::pos2(o2.x + before.x * self.zoom, o2.y + before.y * self.zoom);
                    self.pan += ptr - after;
                }
            }
        }
        let panning = self.tool == Tool::Hand || ui.input(|i| i.pointer.middle_down() || i.key_down(egui::Key::Space));
        if panning && resp.dragged() {
            self.pan += resp.drag_delta();
            self.fit = false;
        }
        let origin = self.origin(stage);
        // Switch at pen-down, preserving the spread's screen position. No extra click.
        let mut origin = origin;
        let presses: Vec<_> = ui.input(|i| i.events.iter().filter_map(|e| match e {
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } => Some(*pos), _ => None,
        }).collect());
        if !panning && self.active.is_none() && !matches!(self.tool, Tool::Brush(_)) {
            if let Some((j, off)) = spread {
                let fr = egui::Rect::from_min_size(origin + egui::vec2(off * self.zoom, 0.0), egui::vec2(self.doc.width() as f32, self.doc.height() as f32) * self.zoom);
                if (!self.is_joined() || matches!(self.tool, Tool::Panel | Tool::Balloon)) && presses.iter().any(|q| stage.contains(*q) && fr.contains(*q)) {
                    self.finish_editing();
                    self.commit_float();
                    self.pg.sel_panel = None;
                    self.pg.sel_balloon = None;
                    self.frame = j;
                    self.pan += egui::vec2(off * self.zoom, 0.0);
                    origin = self.origin(stage);
                }
            }
        }
        if !panning && self.playing.is_none() && matches!(self.tool, Tool::Panel | Tool::Balloon) && self.is_pages() {
            self.page_input(ui, &resp, origin);
        }
        if !panning && self.playing.is_none() {
            if matches!(self.tool, Tool::Brush(_)) && !ui.input(|i| i.modifiers.alt) {
                let events = ui.input(|i| i.events.clone());
                for event in events {
                    match event {
                        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } if stage.contains(pos) => {
                            if !self.is_joined() {
                                if let Some((j, off)) = self.spread() {
                                    let fr = egui::Rect::from_min_size(origin + egui::vec2(off * self.zoom, 0.0), egui::vec2(self.doc.width() as f32, self.doc.height() as f32) * self.zoom);
                                    if fr.contains(pos) {
                                        self.finish_editing();
                                        self.commit_float();
                                        self.pg.sel_panel = None;
                                        self.pg.sel_balloon = None;
                                        self.frame = j;
                                        self.pan += egui::vec2(off * self.zoom, 0.0);
                                        origin = self.origin(stage);
                                    }
                                }
                            }
                            let c = to_canvas(pos, self.zoom, origin);
                            if self.doc.infinite() || self.draw_bounds().contains(c) {
                                if let Err(e) = self.begin(c) { toast = Some(e); }
                            }
                        }
                        egui::Event::PointerMoved(pos) if self.active.is_some() => {
                            let c = to_canvas(pos, self.zoom, origin);
                            let dabs = self.active.as_mut().unwrap().stroke.add(Point { x: c.x, y: c.y, p: 1.0 });
                            self.paint(dabs);
                        }
                        egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, .. } if self.active.is_some() => self.finish(Some(to_canvas(pos, self.zoom, origin))),
                        _ => {}
                    }
                }
                if self.active.is_some() && !ui.input(|i| i.pointer.primary_down()) {
                    self.finish(None);
                }
            }
            let z = self.zoom;
            let tc = move |pos: egui::Pos2| to_canvas(pos, z, origin);
            if let Some(e) = self.tool_input(ui, &resp, &tc) {
                toast = Some(e);
            }
            let alt_pick = ui.input(|i| i.modifiers.alt) && matches!(self.tool, Tool::Brush(_) | Tool::Fill | Tool::Shape);
            if (self.tool == Tool::Picker || alt_pick) && resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let c = to_canvas(pos, self.zoom, origin);
                    let opts = Options { background: true, onion: false, overlay: None, exporting: false };
                    let px = compose::region(&mut self.doc, &mut self.pics, self.frame, c.x.floor() as i32, c.y.floor() as i32, 1, 1, &opts);
                    if px[3] > 0 {
                        let a = px[3] as u32;
                        self.set_color([((px[0] as u32 * 255) / a) as u8, ((px[1] as u32 * 255) / a) as u8, ((px[2] as u32 * 255) / a) as u8]);
                        if !alt_pick {
                            self.tool = Tool::Brush(BrushKind::Pen);
                        }
                    }
                }
            }
        }
        // The active page may have changed during the ordered input events.
        let spread = self.spread();
        // the page and its tiles
        let clip = ui.painter().with_clip_rect(stage);
        let (cw, ch) = (self.doc.width() as f32, self.doc.height() as f32);
        if !self.doc.infinite() {
            let page = egui::Rect::from_min_size(origin, egui::vec2(cw, ch) * self.zoom);
            clip.add(egui::Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(if p.dark { 90 } else { 30 }) }.as_shape(page, 2.0));
        }
        if let Some((j, off)) = spread {
            self.draw_facing(ui, &clip, origin, j, off, p);
        }
        let (a0, a1) = (to_canvas(stage.min, self.zoom, origin), to_canvas(stage.max, self.zoom, origin));
        let view0 = egui::pos2(a0.x.min(a1.x), a0.y.min(a1.y));
        let view1 = egui::pos2(a0.x.max(a1.x), a0.y.max(a1.y));
        let (vx0, vy0, vx1, vy1) = if self.doc.infinite() { (view0.x, view0.y, view1.x, view1.y) } else { (view0.x.max(0.0), view0.y.max(0.0), view1.x.min(cw), view1.y.min(ch)) };
        self.ts.view = (vx0, vy0, vx1, vy1);
        self.comp.retain(|k, _| k.0 == self.frame || spread.is_some_and(|(j, _)| k.0 == j));
        self.stale.retain(|k| k.0 == self.frame || spread.is_some_and(|(j, _)| k.0 == j));
        self.draw_page_tiles(ui, &clip, origin, self.frame, mirror);
        if self.is_pages() {
            self.page_draw(ui, &clip, origin);
        }
        if !self.doc.infinite() {
            self.draw_guides(&clip, origin);
        }
        {
            let z = self.zoom;
            let fc = move |c: egui::Pos2| egui::pos2(origin.x + (if mirror { mw - c.x } else { c.x }) * z, origin.y + c.y * z);
            self.tool_draw(ui, &clip, &fc);
        }
        if mirror {
            clip.text(stage.left_top() + egui::vec2(12.0, 10.0), egui::Align2::LEFT_TOP, "Vista espelhada (F)", egui::FontId::proportional(11.0), p.faint);
        }
        // brush outline
        if let (Some(k), Some(ptr)) = (self.brush(), resp.hover_pos()) {
            if !panning {
                let r = self.settings[&k].size * self.zoom / 2.0;
                clip.circle_stroke(ptr, r.max(1.5), egui::Stroke::new(1.0_f32, Color32::from_gray(120)));
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
        } else if panning && resp.hovered() {
            ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        toast
    }

    // ── panels ─────────────────────────────────────────────────────────────

    fn toolbar(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let full = ui.available_width();
        let right_w = 330.0;
        if full >= 1110.0 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                ui.allocate_ui_with_layout(egui::vec2(full - right_w - 6.0, 28.0), egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true), |ui| self.toolbar_left(ui, p));
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 28.0), egui::Layout::right_to_left(egui::Align::Center), |ui| self.toolbar_right(ui, p));
            });
        } else {
            // narrow: tools and settings wrap, the view and file buttons get their own row
            ui.horizontal_wrapped(|ui| self.toolbar_left(ui, p));
            ui.add_space(4.0);
            ui.allocate_ui_with_layout(egui::vec2(full, 28.0), egui::Layout::right_to_left(egui::Align::Center), |ui| self.toolbar_right(ui, p));
        }
    }

    /// Tools, colour and the settings of the tool in hand.
    fn toolbar_left(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let pages_kind = self.is_pages();
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        // tools: a segmented group
        egui::Frame::new().fill(p.bg_secondary).corner_radius(9.0).inner_margin(3.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (t, glyph, tip) in [
                (Tool::Brush(BrushKind::Pencil), icons::PENCIL, "Lápis (B)"),
                (Tool::Brush(BrushKind::Pen), icons::PEN_TOOL, "Caneta (P)"),
                (Tool::Brush(BrushKind::Brush), icons::PAINTBRUSH, "Pincel"),
                (Tool::Brush(BrushKind::Marker), icons::HIGHLIGHTER, "Marcador"),
                (Tool::Brush(BrushKind::Eraser), icons::ERASER, "Borracha (E)"),
                (Tool::Fill, icons::PAINT_BUCKET, "Balde (G)"),
                (Tool::Lasso, icons::LASSO, "Laço de preenchimento (L) · Alt apaga"),
                (Tool::Lace, icons::SPARKLES, "Renda (R): selecione a roupa com um laço e aplique o padrão"),
                (Tool::Shape, icons::SHAPES, "Formas e setas de câmera (U) · Shift alinha, Alt desenha do centro"),
                (Tool::Select, icons::SQUARE_DASHED, "Seleção (M) · Shift: quadrado ou círculo · Delete apaga · Ctrl+D tira"),
                (Tool::Move, icons::MOVE, "Mover e escalar (V): arraste a seleção; os cantos escalam (Shift mantém a proporção); Enter aplica, Esc desfaz. Sem seleção, move a camada"),
                (Tool::Hand, icons::HAND, "Mão (H, ou segure Espaço)"),
                (Tool::Picker, icons::PIPETTE, "Conta-gotas (I)"),
                (Tool::Panel, icons::SQUARE_SPLIT_HORIZONTAL, "Quadros (J): arraste através de um quadro para cortá-lo; num espaço vazio, um quadro novo"),
                (Tool::Balloon, icons::MESSAGE_CIRCLE, "Balões (W): arraste ou clique e digite"),
            ] {
                if matches!(t, Tool::Panel | Tool::Balloon) && !pages_kind {
                    continue;
                }
                let sel = self.tool == t;
                let (rect, r) = ui.allocate_exact_size(egui::vec2(30.0, 28.0), Sense::click());
                if sel {
                    ui.painter().rect(rect, 7.0, p.bg, egui::Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                } else if r.hovered() {
                    ui.painter().rect_filled(rect, 7.0, p.bg_hover);
                }
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, glyph, kit::icon_font(15.0), if sel { p.text } else { p.muted });
                if r.on_hover_text(tip).clicked() {
                    self.tool = t;
                }
            }
        });
        ui.add_space(6.0);
        self.color_controls(ui, p);
        ui.add_space(8.0);
        if let Some(k) = self.brush() {
            let s = self.settings.get_mut(&k).unwrap();
            ui.label(kit::icon(icons::CIRCLE, 12.0).color(p.faint)).on_hover_text("Tamanho");
            ui.spacing_mut().slider_width = 90.0;
            ui.add(egui::Slider::new(&mut s.size, 1.0..=300.0).logarithmic(true).show_value(false));
            ui.label(RichText::new(format!("{:.0}", s.size)).size(12.0).color(p.muted));
            let more = ui.make_persistent_id("brush-more");
            let r = kit::icon_button(ui, icons::SLIDERS_HORIZONTAL, "Opacidade e estabilização", false, p);
            if r.clicked() {
                egui::Popup::toggle_id(ui.ctx(), more);
            }
            egui::Popup::from_toggle_button_response(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_min_width(220.0);
                ui.spacing_mut().slider_width = 150.0;
                ui.label(RichText::new("Opacidade").size(12.0).color(p.muted));
                ui.add(egui::Slider::new(&mut s.opacity, 0.05..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                ui.add_space(6.0);
                ui.label(RichText::new("Estabilização").size(12.0).color(p.muted));
                ui.add(egui::Slider::new(&mut s.smoothing, 0.0..=0.95).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                ui.add_space(6.0);
                ui.label(RichText::new("Dureza").size(12.0).color(p.muted));
                ui.add(egui::Slider::new(&mut s.hardness, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
            });
        } else {
            self.tool_options(ui, p);
        }
    }

    /// The colour well, the quick palette and the full picker.
    fn color_controls(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let palette = self.doc.palette();
        let recent = self.recent_colors();
        let current = Color32::from_rgb(self.color[0], self.color[1], self.color[2]);
        let mut color_button: Option<egui::Response> = None;
        let mut toggle_palette = false;
        let mut picked: Option<String> = None;
        let mut add = false;
        let mut removed: Option<String> = None;
        let mut reset = false;
        let mut done = false;
        let mut hsv = self.hsv;
        let mut hsv_changed = false;
        // A fixed-width, horizontal group: inside the wrapping toolbar it
        // moves to the next line as a whole instead of squeezing the swatches
        // into a vertical column.
        let _group = ui.allocate_ui_with_layout(egui::vec2(308.0, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            egui::Frame::new().fill(p.bg_secondary).corner_radius(9.0).inner_margin(3.0).show(ui, |ui| {
                ui.set_width(302.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    // The colour in hand.
                    let (rect, r) = ui.allocate_exact_size(egui::vec2(30.0, 28.0), Sense::click());
                    if r.hovered() {
                        ui.painter().rect_filled(rect, 7.0, p.bg_hover);
                    }
                    ui.painter().circle_filled(rect.center(), 9.5, current);
                    ui.painter().circle_stroke(rect.center(), 11.5, egui::Stroke::new(1.0_f32, p.border_strong));
                    let r = r.on_hover_text("Cor e paleta · abre o seletor");
                    color_button = Some(r.clone());
                    // The first twelve colours, one click away; the rest live in
                    // the picker.
                    for sw in palette.iter().take(12) {
                        let col = color_ui::color(sw);
                        let (rect, r) = ui.allocate_exact_size(egui::vec2(18.0, 28.0), Sense::click());
                        let radius = if r.hovered() { 7.5 } else { 6.5 };
                        ui.painter().circle(rect.center(), radius, col, egui::Stroke::new(1.0_f32, Color32::from_black_alpha(30)));
                        if col == current {
                            ui.painter().circle_stroke(rect.center(), 9.5, egui::Stroke::new(1.5_f32, p.text));
                        }
                        if r.on_hover_text(sw).clicked() {
                            picked = Some(sw.clone());
                        }
                    }
                    ui.add_space(2.0);
                    if kit::icon_button_sized(ui, icons::PALETTE, &format!("Todas as cores · {} na paleta", palette.len()), false, p, 26.0, 14.0).clicked() {
                        toggle_palette = true;
                    }
                });
            })
        });
        let Some(trigger) = color_button else { return };
        // egui's own id for a toggle-button popup is the button id plus
        // "popup". Using another id (or the button's bare id) makes the click
        // that opens the picker close it again on the same frame.
        let popup = trigger.id.with("popup");
        let open_before = egui::Popup::is_id_open(ui.ctx(), popup);
        let was_open = ui.data(|d| d.get_temp::<bool>(popup.with("was-open"))).unwrap_or(false);
        if was_open && !open_before {
            self.remember_color(&self.color_hex());
        }
        if toggle_palette {
            if open_before {
                egui::Popup::close_id(ui.ctx(), popup);
            } else {
                egui::Popup::open_id(ui.ctx(), popup);
            }
        }
        egui::Popup::from_toggle_button_response(&trigger).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(color_ui::WIDTH);
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 7.0);
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = true;
                }
                hsv_changed |= color_ui::picker(ui, &mut hsv, p);
                if !recent.is_empty() {
                    ui.add_space(1.0);
                    ui.label(RichText::new("Recentes").font(kit::medium(10.0)).color(p.faint));
                    if let Some(h) = color_ui::recent(ui, &recent, Color32::from(hsv), p) {
                        picked = Some(h);
                    }
                }
                ui.add_space(1.0);
                let (a, r) = color_ui::palette_header(ui, palette.len(), p);
                add |= a;
                reset |= r;
                let g = color_ui::palette_grid(ui, &palette, current, p);
                if g.picked.is_some() {
                    picked = g.picked;
                }
                if g.removed.is_some() {
                    removed = g.removed;
                }
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Botão direito remove").size(10.5).color(p.faint));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::button(ui, None, "Pronto", p).clicked() {
                            done = true;
                        }
                    });
                });
                if done {
                    egui::Popup::close_all(ui.ctx());
                }
            });
        if hsv_changed {
            self.set_hsv(hsv);
        }
        if let Some(h) = picked {
            let c = color_ui::color(&h);
            self.set_color([c.r(), c.g(), c.b()]);
            self.remember_color(&h);
            if matches!(self.tool, Tool::Brush(BrushKind::Eraser) | Tool::Hand | Tool::Picker) {
                self.tool = Tool::Brush(BrushKind::Pen);
            }
        }
        if add {
            let hex = self.color_hex();
            self.add_to_palette(&hex);
        }
        if let Some(h) = removed {
            self.remove_from_palette(&h);
        }
        if reset {
            self.reset_palette();
        }
        if done {
            self.remember_color(&self.color_hex());
        }
        let open = egui::Popup::is_id_open(ui.ctx(), popup);
        if was_open && !open {
            self.remember_color(&self.color_hex());
        }
        ui.data_mut(|d| d.insert_temp(popup.with("was-open"), open));
    }

    /// Undo, view and export.
    fn toolbar_right(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let pages_kind = self.is_pages();
        ui.spacing_mut().item_spacing.x = 2.0;
        let kind = self.doc.kind().to_string();
        if kind == "webtoon" && kit::icon_button(ui, icons::SQUARE_SPLIT_HORIZONTAL, "Exportar em fatias para envio (PNG)", false, p).clicked() {
            self.export_webtoon_slices();
        }
        if pages_kind && kit::icon_button(ui, icons::FILE_DOWN, "Exportar as páginas em PDF (tamanho de impressão, com sangria)", false, p).clicked() {
            self.export_pages_pdf();
        } else if !pages_kind && kind != "canvas" && kit::icon_button(ui, icons::FILE_DOWN, "Prancha em PDF (A4 deitado, seis planos por página, com as notas)", false, p).clicked() {
            self.export_presentation_pdf();
        }
        self.export_menu(ui, p);
        if self.spread().is_some() {
            let joined = self.is_joined();
            if kit::icon_button(ui, icons::BOOK_OPEN, if joined { "Separar as páginas" } else { "Unir as páginas: desenhar através da lombada e das margens" }, joined, p).clicked() {
                self.toggle_joined();
            }
        }
        if kit::icon_button(ui, icons::FOCUS, "Modo foco (Tab): só o desenho e a referência", false, p).clicked() {
            self.fx.on = true;
            self.fit = true;
        }
        if self.doc.kind() == "thumbnails" && kit::icon_button(ui, icons::CLAPPERBOARD, "Virar animatic: cada quadro, na ordem de leitura, vira um plano de um storyboard novo", false, p).clicked() {
            self.thumbnails_to_animatic();
        }
        ui.add_space(6.0);
        ui.label(RichText::new(format!("{:.0}%", self.zoom * 100.0)).size(12.0).color(p.faint));
        if kit::icon_button(ui, icons::MAXIMIZE, "Ajustar à tela (0)", false, p).clicked() {
            self.fit = true;
        }
        self.guide_menu(ui, p);
        let onion = self.doc.board["onion"]["enabled"].as_bool().unwrap_or(false);
        if kit::icon_button(ui, icons::LAYERS_2, "Papel de cebola (O)", onion, p).clicked() {
            self.doc.board["onion"]["enabled"] = json!(!onion);
            self.invalidate();
            self.schedule_save();
        }
        ui.add_space(6.0);
        ui.add_enabled_ui(!self.redo.is_empty(), |ui| {
            if kit::icon_button(ui, icons::REDO_2, "Refazer (Ctrl+Shift+Z)", false, p).clicked() {
                self.redo();
            }
        });
        ui.add_enabled_ui(!self.undo.is_empty(), |ui| {
            if kit::icon_button(ui, icons::UNDO_2, "Desfazer (Ctrl+Z)", false, p).clicked() {
                self.undo();
            }
        });
    }

    fn frames_ui(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let n = self.doc.frame_count();
        ui.horizontal(|ui| {
            let units = techne_core::board::pages::kind_info(self.doc.kind()).units;
            let mut t = units.to_string();
            if let Some(c) = t.get_mut(0..1) {
                c.make_ascii_uppercase();
            }
            ui.label(RichText::new(t).font(kit::medium(13.0)).color(p.text));
            ui.label(RichText::new(n.to_string()).size(12.0).color(p.faint));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if kit::icon_button_sized(ui, icons::TRASH_2, "Excluir quadro", false, p, 24.0, 13.0).clicked() && n > 1 {
                    let f = self.frame;
                    self.structure(|d| d.delete_frame(f));
                }
                if kit::icon_button_sized(ui, icons::COPY, "Duplicar quadro", false, p, 24.0, 13.0).clicked() {
                    let f = self.frame;
                    let mut new = 0;
                    self.structure(|d| new = d.duplicate_frame(f));
                    self.frame = new;
                    self.invalidate();
                }
                if kit::icon_button_sized(ui, icons::PLUS, "Novo quadro depois deste", false, p, 24.0, 14.0).clicked() {
                    let f = self.frame;
                    let mut new = 0;
                    self.structure(|d| new = techne_core::board::pages::add_page(d, f + 1, "one"));
                    self.frame = new;
                    self.invalidate();
                }
            });
        });
        ui.add_space(4.0);
        if !self.is_pages() {
        ui.horizontal(|ui| {
            let playing = self.playing.is_some();
            if kit::button(ui, Some(if playing { icons::SQUARE } else { icons::PLAY }), if playing { "Parar" } else { "Reproduzir" }, p).clicked() {
                self.playing = if playing { None } else { Some((Instant::now(), self.frame)) };
                self.invalidate();
            }
            ui.label(RichText::new(format!("{} qps", self.doc.fps())).size(12.0).color(p.faint));
        });
        }
        ui.add_space(10.0);
        let mut go: Option<usize> = None;
        let mut swap: Option<(usize, usize)> = None;
        let mut clip_into: Option<(usize, bool)> = None;
        if let Some((id, version, rx)) = &self.thumb_job {
            match rx.try_recv() {
                Ok(img) => {
                    if self.versions.get(id).copied().unwrap_or(0) == *version {
                        let tex = ui.ctx().load_texture(format!("frame:{id}"), img, egui::TextureOptions::LINEAR);
                        self.thumbs.insert(id.clone(), (*version, tex));
                    }
                    self.thumb_job = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.thumb_job = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(Duration::from_millis(50)),
            }
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for i in 0..n {
                let id = self.doc.frame_id(i);
                let version = *self.versions.get(&id).unwrap_or(&0);
                let have = self.thumbs.get(&id).map(|(v, _)| *v);
                let idle = self.active.is_none() && self.last_change.is_none_or(|t| t.elapsed() > Duration::from_millis(250));
                if have != Some(version) && self.thumb_job.is_none() && idle {
                    let png = if version == 0 { self.doc.thumbs.get(&id).cloned() } else { None };
                    let mut snapshot = if png.is_none() { Some(self.doc.frame_snapshot(i)) } else { None };
                    let (tx, rx) = std::sync::mpsc::channel();
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let img = png.and_then(|b| image::load_from_memory(&b).ok()).map(|i| i.to_rgba8()).unwrap_or_else(|| {
                            let Some(snapshot) = snapshot.as_mut() else { return image::RgbaImage::new(1, 1) };
                            let (w, h, px) = compose::frame_image(snapshot, &mut Pictures::default(), 0, 200, false);
                            image::RgbaImage::from_raw(w, h, px).unwrap_or_default()
                        });
                        let _ = tx.send(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()));
                        ctx.request_repaint();
                    });
                    self.thumb_job = Some((id.clone(), version, rx));
                    ui.ctx().request_repaint_after(Duration::from_millis(50));
                }
                let sel = i == self.frame;
                let w = ui.available_width() - 8.0;
                let aspect = self.doc.height() as f32 / self.doc.width().max(1) as f32;
                let h = (w * aspect).min(180.0);
                let (rect, r) = ui.allocate_exact_size(egui::vec2(w, h + 20.0), Sense::click());
                let img_rect = egui::Rect::from_min_size(rect.min + egui::vec2(3.0, 3.0), egui::vec2(w - 6.0, h - 6.0));
                ui.painter().rect_filled(img_rect, 6.0, p.bg_hover);
                if let Some((_, tex)) = self.thumbs.get(&id) {
                    ui.painter().add(egui::epaint::RectShape::filled(img_rect, 6.0, Color32::WHITE).with_texture(tex.id(), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))));
                }
                ui.painter().rect_stroke(img_rect, 6.0, egui::Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                if sel {
                    ui.painter().rect_stroke(img_rect.expand(2.5), 8.0, egui::Stroke::new(2.0_f32, p.accent_strong), egui::StrokeKind::Inside);
                } else if r.hovered() {
                    ui.painter().rect_stroke(img_rect.expand(2.5), 8.0, egui::Stroke::new(1.0_f32, p.border_strong), egui::StrokeKind::Inside);
                }
                let f = self.doc.frame(i);
                let name = f["name"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| format!("{}", i + 1));
                let name = if self.is_pages() {
                    techne_core::board::pages::facing(&self.doc.board, i, n).map(|j| format!("{name} · dupla {}–{}", i.min(j) + 1, i.max(j) + 1)).unwrap_or(name)
                } else { name };
                ui.painter().text(egui::pos2(img_rect.min.x + 1.0, img_rect.max.y + 6.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(11.5), if sel { p.text } else { p.faint });
                if r.clicked() {
                    go = Some(i);
                }
                r.context_menu(|ui| {
                    if kit::menu_item(ui, icons::ARROW_UP, "Mover para cima", p) && i > 0 {
                        swap = Some((i, i - 1));
                        ui.close();
                    }
                    if kit::menu_item(ui, icons::ARROW_DOWN, "Mover para baixo", p) && i + 1 < n {
                        swap = Some((i, i + 1));
                        ui.close();
                    }
                    if kit::menu_item(ui, icons::FOLDER_CLOSED, "Importar .clip neste quadro…", p) {
                        clip_into = Some((i, false));
                        ui.close();
                    }
                    if kit::menu_item(ui, icons::PLUS, "Importar .clip num quadro novo…", p) {
                        clip_into = Some((i, true));
                        ui.close();
                    }
                });
                ui.add_space(6.0);
            }
        });
        if let Some((i, new_frame)) = clip_into {
            self.frame = i;
            self.import_clip(new_frame);
        }
        if let Some((a, b)) = swap {
            self.structure(|d| d.move_frame(a, b));
            self.frame = b;
        }
        if let Some(i) = go {
            if i != self.frame {
                self.finish_editing();
                self.pg.sel_panel = None;
                self.pg.sel_balloon = None;
                self.finish(None);
                self.commit_float();
                if let Some((_, off)) = self.spread().filter(|(j, _)| *j == i) {
                    self.pan += egui::vec2(off * self.zoom, 0.0);
                }
                self.frame = i;
            }
        }
    }

    fn layers_ui(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let f = self.frame;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Camadas").font(kit::medium(13.0)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button_sized(ui, icons::PLUS, "Nova camada", false, p, 24.0, 14.0).clicked() {
                    let n = self.doc.frame_layers(f).len() + 1;
                    self.structure(|d| {
                        d.add_layer(f, &format!("Camada {n}"));
                    });
                }
            });
        });
        ui.add_space(6.0);
        let ids = self.doc.frame_layers(f);
        let active = self.doc.active_layer(f);
        let mut changed_props = false;
        let mut set_active = None;
        let mut op: Option<(String, &str)> = None;
        ui.spacing_mut().item_spacing.y = 2.0;
        for id in ids.iter().rev() {
            let sel = *id == active;
            let l = self.doc.layer(id).clone();
            let w = ui.available_width();
            let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 32.0), Sense::click());
            ui.painter().rect_filled(rect, 7.0, if sel { p.bg_active } else if r.hovered() { p.bg_hover } else { Color32::TRANSPARENT });
            let vis = l["visible"].as_bool().unwrap_or(true);
            let eye = egui::Rect::from_center_size(egui::pos2(rect.left() + 16.0, rect.center().y), egui::vec2(24.0, 24.0));
            let er = ui.interact(eye, ui.scope_id().with(("eye", id)), Sense::click());
            ui.painter().text(eye.center(), egui::Align2::CENTER_CENTER, if vis { icons::EYE } else { icons::EYE_OFF }, kit::icon_font(13.0), if er.hovered() { p.text } else if vis { p.muted } else { p.faint });
            if er.on_hover_text("Mostrar / esconder").clicked() {
                self.doc.layer_mut(id)["visible"] = json!(!vis);
                changed_props = true;
            }
            let kind = l["kind"].as_str().unwrap_or("raster");
            let name = l["name"].as_str().unwrap_or("Camada").to_string();
            let glyph = match kind {
                "image" => Some(icons::IMAGE),
                "trace" => Some(icons::SCAN_SEARCH),
                _ => None,
            };
            let mut x = rect.left() + 34.0;
            if let Some(g) = glyph {
                ui.painter().text(egui::pos2(x + 6.0, rect.center().y), egui::Align2::CENTER_CENTER, g, kit::icon_font(12.0), p.faint);
                x += 18.0;
            }
            ui.painter().text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, &name, if sel { kit::medium(13.0) } else { egui::FontId::proportional(13.0) }, if vis { p.text } else { p.faint });
            let mut rx = rect.right() - 12.0;
            for (on, g) in [(l["locked"].as_bool() == Some(true), icons::LOCK), (l["clip"].as_bool() == Some(true), icons::CORNER_DOWN_RIGHT), (l["shared"].as_bool() == Some(true), icons::LAYERS)] {
                if on {
                    ui.painter().text(egui::pos2(rx, rect.center().y), egui::Align2::RIGHT_CENTER, g, kit::icon_font(12.0), p.faint);
                    rx -= 18.0;
                }
            }
            if r.clicked() {
                set_active = Some(id.clone());
            }
            if sel {
                egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 6, top: 6, bottom: 10 }).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let mut op_v = l["opacity"].as_f64().unwrap_or(1.0) as f32;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Opacidade").size(12.0).color(p.muted));
                        ui.spacing_mut().slider_width = (ui.available_width() - 64.0).max(50.0);
                        if ui.add(egui::Slider::new(&mut op_v, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).changed() {
                            self.doc.layer_mut(id)["opacity"] = json!(op_v);
                            changed_props = true;
                        }
                    });
                    let blend = l["blend"].as_str().unwrap_or("source-over").to_string();
                    egui::ComboBox::from_id_salt(("blend", id)).selected_text(blend_name(&blend)).width(ui.available_width()).show_ui(ui, |ui| {
                        for (b, name) in BLENDS {
                            if ui.selectable_label(blend == *b, *name).clicked() {
                                self.doc.layer_mut(id)["blend"] = json!(b);
                                changed_props = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (key, label, tip) in [("clip", "Recorte", "Desenha só onde a camada de baixo tem pixels"), ("locked", "Travar", "Impede desenhar nesta camada"), ("alphaLock", "Alfa", "Mantém transparente o que é transparente")] {
                            let on = l[key].as_bool().unwrap_or(false);
                            if ui.add(egui::Button::new(RichText::new(label).size(12.0).color(if on { p.on_accent } else { p.muted })).fill(if on { p.accent_strong } else { Color32::TRANSPARENT }).corner_radius(12.0)).on_hover_text(tip).clicked() {
                                self.doc.layer_mut(id)[key] = json!(!on);
                                changed_props = true;
                            }
                        }
                    });
                    if kind == "trace" && self.trace_props(ui, id, p) {
                        changed_props = true;
                    }
                    ui.horizontal(|ui| {
                        let mut name = l["name"].as_str().unwrap_or_default().to_string();
                        if ui.add(egui::TextEdit::singleline(&mut name).id_salt((&self.abs, "layer-name", id)).desired_width((ui.available_width() - 90.0).max(60.0)).margin(egui::Margin::symmetric(8, 4))).changed() {
                            self.doc.layer_mut(id)["name"] = json!(name);
                            self.schedule_save();
                        }
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if kit::icon_button_sized(ui, icons::TRASH_2, if l["shared"].as_bool() == Some(true) { "Excluir camada (de todos os quadros)" } else { "Excluir camada" }, false, p, 26.0, 13.0).clicked() {
                            op = Some((id.clone(), "delete"));
                        }
                        if kit::icon_button_sized(ui, icons::ARROW_DOWN, "Descer", false, p, 26.0, 13.0).clicked() {
                            op = Some((id.clone(), "down"));
                        }
                        if kit::icon_button_sized(ui, icons::ARROW_UP, "Subir", false, p, 26.0, 13.0).clicked() {
                            op = Some((id.clone(), "up"));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let shared = l["shared"].as_bool() == Some(true);
                        if kit::icon_button_sized(ui, icons::LAYERS, if shared { "Em todos os quadros (clique: só neste)" } else { "Mostrar em todos os quadros (fundo, cenário, personagem parado)" }, shared, p, 26.0, 13.0).clicked() {
                            op = Some((id.clone(), "share"));
                        }
                        if kit::icon_button_sized(ui, icons::COPY, "Duplicar camada", false, p, 26.0, 13.0).clicked() {
                            op = Some((id.clone(), "dup"));
                        }
                        let pos = ids.iter().position(|x| x == id).unwrap_or(0);
                        let below_ok = pos > 0 && {
                            let b = self.doc.layer(&ids[pos - 1]);
                            b["kind"].as_str().unwrap_or("raster") == "raster" && b["locked"].as_bool() != Some(true)
                        };
                        ui.add_enabled_ui(below_ok, |ui| {
                            if kit::icon_button_sized(ui, icons::MERGE, "Mesclar com a de baixo", false, p, 26.0, 13.0).clicked() {
                                op = Some((id.clone(), "merge"));
                            }
                        });
                    });
                });
            }
        }
        if let Some(id) = set_active {
            self.doc.board["frames"][f]["active"] = json!(id);
            self.schedule_save();
        }
        if changed_props {
            self.doc.mark_frame(f);
            self.invalidate();
            self.changed();
        }
        if let Some((id, what)) = op {
            match what {
                "up" => self.structure(|d| d.move_layer(f, &id, 1)),
                "down" => self.structure(|d| d.move_layer(f, &id, -1)),
                "share" => self.structure(|d| d.toggle_shared(f, &id)),
                "dup" => self.structure(|d| {
                    d.duplicate_layer(f, &id);
                }),
                "merge" => self.merge_down(&id),
                _ => self.structure(|d| d.delete_layer(f, &id)),
            }
        }
    }

    /// Advance playback by the frames' durations.
    fn tick(&mut self, ctx: &egui::Context) {
        let Some((start, from)) = self.playing else { return };
        let fps = self.doc.fps() as f32;
        let elapsed = start.elapsed().as_secs_f32() * fps;
        let total: f32 = (0..self.doc.frame_count()).map(|i| self.doc.frame(i)["duration"].as_f64().unwrap_or(24.0) as f32).sum();
        let start_at: f32 = (0..from).map(|i| self.doc.frame(i)["duration"].as_f64().unwrap_or(24.0) as f32).sum();
        let mut t = (start_at + elapsed) % total.max(1.0);
        let mut i = 0;
        while i < self.doc.frame_count() {
            let d = self.doc.frame(i)["duration"].as_f64().unwrap_or(24.0) as f32;
            if t < d {
                break;
            }
            t -= d;
            i += 1;
        }
        if i != self.frame && i < self.doc.frame_count() {
            self.frame = i;
            self.invalidate();
        }
        ctx.request_repaint_after(Duration::from_millis((1000.0 / fps) as u64));
    }

    /// Whether the canvas-first focus/immersive mode is on.
    pub fn immersive(&self) -> bool {
        self.fx.on
    }

    /// Entra no modo imersivo: o App esconde o chrome do estúdio e o canvas
    /// ocupa a janela toda.
    pub fn enter_immersive(&mut self) {
        self.fx.on = true;
        self.fit = true;
    }

    pub fn leave_immersive(&mut self) {
        self.fx.on = false;
        self.fit = true;
    }

    pub fn toggle_immersive(&mut self) {
        if self.fx.on {
            self.leave_immersive();
        } else {
            self.enter_immersive();
        }
    }

    /// The whole editor; returns a message to show, if any.
    pub fn ui(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) -> Option<String> {
        self.tick(ui.ctx());
        // keys (when no text field takes the keyboard; Tab moving the focus
        // between buttons does not count)
        if !ui.ctx().egui_wants_keyboard_input() {
            let toggle_fs = ui.input(|i| {
                i.key_pressed(egui::Key::F11)
                    || (i.modifiers.command
                        && i.modifiers.ctrl
                        && i.key_pressed(egui::Key::F))
            });
            if toggle_fs {
                let fs = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
                if fs {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                    if self.fx.on {
                        self.leave_immersive();
                    }
                } else {
                    self.enter_immersive();
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                }
            }
            let k = |key| ui.input(|i| i.key_pressed(key) && i.modifiers.is_none());
            if ui.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z))) {
                self.redo();
            } else if ui.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Z))) {
                self.undo();
            }
            if k(egui::Key::B) {
                self.tool = Tool::Brush(BrushKind::Pencil);
            }
            if k(egui::Key::P) {
                self.tool = Tool::Brush(BrushKind::Pen);
            }
            if k(egui::Key::E) {
                self.tool = Tool::Brush(BrushKind::Eraser);
            }
            if k(egui::Key::H) {
                self.tool = Tool::Hand;
            }
            if k(egui::Key::I) {
                self.tool = Tool::Picker;
            }
            if k(egui::Key::Num0) {
                self.fit = true;
            }
            if k(egui::Key::F) {
                self.mirror = !self.mirror;
                self.invalidate();
            }
            if k(egui::Key::O) && self.has_timeline() {
                let on = self.doc.board["onion"]["enabled"].as_bool().unwrap_or(false);
                self.doc.board["onion"]["enabled"] = json!(!on);
                self.invalidate();
                self.schedule_save();
            }
            if self.is_pages() {
                if k(egui::Key::J) {
                    self.tool = Tool::Panel;
                }
                if k(egui::Key::W) {
                    self.tool = Tool::Balloon;
                }
                if matches!(self.tool, Tool::Panel | Tool::Balloon) {
                    self.page_keys(ui);
                }
            }
            if k(egui::Key::ArrowRight) && self.frame + 1 < self.doc.frame_count() {
                self.finish(None);
                self.frame += 1;
                self.invalidate();
            }
            if k(egui::Key::ArrowLeft) && self.frame > 0 {
                self.finish(None);
                self.frame -= 1;
                self.invalidate();
            }
            // Alt+← / Alt+→: the reference beside the drawing
            let alt = |key| ui.input(|i| i.key_pressed(key) && i.modifiers.alt && !i.modifiers.command);
            if alt(egui::Key::ArrowRight) {
                self.step_ref(1);
            }
            if alt(egui::Key::ArrowLeft) {
                self.step_ref(-1);
            }
            self.trace_keys(ui);
            self.tool_keys(ui);
            self.focus_keys(ui);
        }
        // autosave two seconds after the last change
        if self.dirty && self.active.is_none() && self.ts.float.is_none() && self.last_change.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            self.save();
        }
        if self.dirty {
            ui.ctx().request_repaint_after(Duration::from_millis(600));
        }
        if self.fx.on {
            let mut toast = self.focus_ui(ui, p);
            if let Some(e) = self.error.take() {
                toast = Some(e);
            }
            return toast;
        }
        if self.paint_layout {
            return self.paint_studio(ui, p);
        }
        // The editor is a paper island: rounded, inset from the window, with
        // the wallpaper around it — the same surface language as the notes.
        let outer = ui.available_rect_before_wrap();
        let full = if p.wallpaper { outer.shrink2(egui::vec2(6.0, 6.0)) } else { outer };
        if p.wallpaper {
            let painter = ui.painter();
            let shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(if p.dark { 100 } else { 28 }) };
            painter.add(shadow.as_shape(full, 16.0));
            painter.rect_filled(full, 16.0, p.paper_tint);
            painter.rect_stroke(full, 16.0, egui::Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
        }
        let chrome_fill = if p.wallpaper { egui::Color32::TRANSPARENT } else { p.bg_secondary };
        let page_fill = if p.wallpaper { egui::Color32::TRANSPARENT } else { p.bg };
        // the toolbar wraps inside the panel; the rest is laid out from the panel's own rect
        let bar = ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
            ui.set_max_width(full.width());
            egui::Frame::new().fill(page_fill).inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 8 }).show(ui, |ui| {
                ui.set_width(full.width() - 24.0);
                self.toolbar(ui, p)
            });
        });
        let mut toast = None;
        let avail = egui::Rect::from_min_max(egui::pos2(full.min.x, bar.response.rect.max.y), full.max);
        ui.painter().hline(avail.x_range(), avail.top() - 0.5, egui::Stroke::new(1.0_f32, p.border));
        let left_w = if self.doc.kind() == "canvas" { 0.0 } else { 176.0 };
        let right_w = 240.0;
        let left = egui::Rect::from_min_max(avail.min, egui::pos2(avail.min.x + left_w, avail.max.y));
        let right = egui::Rect::from_min_max(egui::pos2(avail.max.x - right_w, avail.min.y), avail.max);
        let center = egui::Rect::from_min_max(egui::pos2(left.max.x, avail.min.y), egui::pos2(right.min.x, avail.max.y));
        if left_w > 0.0 {
            ui.painter().rect_filled(left, 0.0, chrome_fill);
            ui.painter().vline(left.right() - 0.5, left.y_range(), egui::Stroke::new(1.0_f32, p.border));
            ui.scope_builder(egui::UiBuilder::new().max_rect(left.shrink2(egui::vec2(12.0, 12.0))), |ui| self.frames_ui(ui, p));
        }
        ui.painter().rect_filled(right, 0.0, chrome_fill);
        ui.painter().vline(right.left() + 0.5, right.y_range(), egui::Stroke::new(1.0_f32, p.border));
        ui.scope_builder(egui::UiBuilder::new().max_rect(right.shrink2(egui::vec2(12.0, 12.0))), |ui| {
            egui::ScrollArea::vertical().id_salt("layers").show(ui, |ui| {
                if self.doc.kind() != "canvas" {
                    self.refs_ui(ui, p);
                }
                if self.is_pages() {
                    self.page_ui(ui, p);
                } else if self.doc.kind() != "canvas" {
                    self.notes_ui(ui, p);
                }
                self.layers_ui(ui, p)
            });
        });
        let (canvas, strip) = if self.has_timeline() {
            let sh = 104.0;
            (egui::Rect::from_min_max(center.min, egui::pos2(center.max.x, center.max.y - sh)), Some(egui::Rect::from_min_max(egui::pos2(center.min.x, center.max.y - sh), center.max)))
        } else {
            (center, None)
        };
        ui.scope_builder(egui::UiBuilder::new().max_rect(canvas), |ui| {
            if let Some(t) = self.canvas_ui(ui, p) {
                toast = Some(t);
            }
        });
        if let Some(s) = strip {
            ui.painter().rect_filled(s, 0.0, page_fill);
            ui.painter().hline(s.x_range(), s.top() + 0.5, egui::Stroke::new(1.0_f32, p.border));
            ui.scope_builder(egui::UiBuilder::new().max_rect(s.shrink2(egui::vec2(10.0, 6.0))), |ui| self.timeline_ui(ui, p));
        }
        if let Some(e) = self.error.take() {
            toast = Some(e);
        }
        toast
    }
}

const BLENDS: &[(&str, &str)] = &[
    ("source-over", "Normal"),
    ("multiply", "Multiply"),
    ("darken", "Darken"),
    ("color-burn", "Color burn"),
    ("screen", "Screen"),
    ("lighten", "Lighten"),
    ("color-dodge", "Color dodge"),
    ("lighter", "Add"),
    ("overlay", "Overlay"),
    ("soft-light", "Soft light"),
    ("hard-light", "Hard light"),
    ("difference", "Difference"),
    ("exclusion", "Exclusion"),
];

fn blend_name(b: &str) -> &'static str {
    BLENDS.iter().find(|(k, _)| *k == b).map(|(_, n)| *n).unwrap_or("Normal")
}

/// Mipmapped, so thin lines stay continuous when zoomed far out.
const TILE_TEX: egui::TextureOptions = egui::TextureOptions { magnification: egui::TextureFilter::Linear, minification: egui::TextureFilter::Linear, wrap_mode: egui::TextureWrapMode::ClampToEdge, mipmap_mode: Some(egui::TextureFilter::Linear) };
