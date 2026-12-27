//! webcanvas: a aba do canvas de páginas web.
//!
//! O modelo vive em `ateliet_core::webcanvas`; aqui fica a interface egui
//! (só primitivas: `painter`, `interact`, transformação manual de vista no
//! molde do `quadro_ui`) e a posse das views nativas do macOS
//! (`native.rs`). Fora do macOS o quadro mostra título/URL/miniatura e um
//! botão para abrir no navegador do sistema — canvas, trilhas, zonas e
//! persistência funcionam igual.
//!
//! Gestos (docs/WEBCANVAS.md): arrastar o vazio move a vista; roda/pinça
//! aproxima no ponteiro; duplo clique no vazio cria quadro; arrastar um
//! quadro o move; a alça do canto redimensiona; `Espaço` sobre um quadro
//! entra no modo foco (`Esc` ou a faixa de saída volta); Cmd+clique num
//! link ou `target=_blank` nasce como filho ao lado do pai, com trilha.

pub mod native;

use ateliet_core::canvas::Rect as WorldRect;
use ateliet_core::webcanvas::{
    file_stem, host_of, normalize_url, Canvas, FrameState, Id, Trail, FRAME_H, FRAME_W,
};
use eframe::egui::{self, pos2, Color32, Pos2, Vec2};
use native::{Backend, Placement};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Altura da barra do quadro, em unidades do mundo.
const HEADER: f64 = 36.0;
/// Faixa de saída do modo foco, em pontos de tela.
const FOCUS_STRIP: f32 = 38.0;
const SAVE_DEBOUNCE: Duration = Duration::from_millis(800);
const POLL: Duration = Duration::from_millis(500);
/// Margem, em pontos de tela, do retângulo visível usado na virtualização:
/// o que passa um pouco da borda continua desenhado (evita piscar no pan).
const CULL_PAD: f32 = 160.0;
/// Abaixo deste zoom a tela inteira fica em lod: sem miniatura nem botões.
const LOD_ZOOM: f32 = 0.35;
/// Quadro mais estreito ou mais baixo que isso na tela também vira lod.
const LOD_MIN_W: f32 = 220.0;
const LOD_MIN_H: f32 = 120.0;
/// Tamanho do polimento de trilha: acima disso a curva não corta a margem.
const TRAIL_BEND: f32 = 40.0;

/// O que o editor pede ao app.
pub enum Out {
    Toast(String),
    /// Salvar a trilha como nota do cofre (`Web/<nome>.md`).
    SaveNote { name: String, markdown: String },
}

/// O que o app empresta ao editor por quadro desenhado.
pub struct Cx {
    pub palette: crate::theme::Palette,
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Pan,
    Move(Id),
    Resize(Id),
    Zone(Id),
    Connector(Id),
}

enum Prompt {
    NewFrame((f64, f64)),
    Address(Id),
    ZoneName(Id),
    Search,
    Pill,
}

pub struct WebCanvasEditor {
    pub name: String,
    file: PathBuf,
    canvas: Canvas,
    pub dirty: bool,
    last_change: Option<Instant>,
    pan: Vec2,
    zoom: f32,
    selected: Option<Id>,
    focus: Option<Id>,
    drag: Option<Drag>,
    prompt: Option<(Prompt, String)>,
    search_hits: Vec<Id>,
    search_at: usize,
    pulse: Option<(Id, Instant)>,
    backends: HashMap<Id, Backend>,
    loaded_url: HashMap<Id, String>,
    thumbs: HashMap<Id, egui::TextureHandle>,
    thumb_asked: HashSet<Id>,
    live: Vec<Id>,
    placements: Vec<(Id, Placement)>,
    canvas_rect: egui::Rect,
    last_zoom_change: Option<Instant>,
    last_poll: Instant,
    pub out: Vec<Out>,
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
            prompt: None,
            search_hits: Vec::new(),
            search_at: 0,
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
            out: Vec::new(),
        };
        if let Some(n) = notice {
            editor.out.push(Out::Toast(n));
        }
        Ok(editor)
    }

    pub fn title(&self) -> String {
        format!("webcanvas · {}", self.name)
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.last_change = Some(Instant::now());
    }

    /// Grava já (fechar aba, sair do app): JSON atômico, um arquivo por
    /// canvas. A vista vai junto; estado de carregamento, não importa —
    /// ao reabrir tudo nasce dormente.
    pub fn save_now(&mut self) {
        self.canvas.view.x = self.pan.x as f64;
        self.canvas.view.y = self.pan.y as f64;
        self.canvas.view.zoom = self.zoom as f64;
        match ateliet_core::vault::write_atomic(&self.file, &self.canvas.to_json()) {
            Ok(()) => self.dirty = false,
            Err(e) => self
                .out
                .push(Out::Toast(format!("não foi possível salvar o webcanvas: {e}"))),
        }
    }

    fn maybe_save(&mut self) {
        if self.dirty && self.last_change.is_some_and(|t| t.elapsed() > SAVE_DEBOUNCE) {
            self.save_now();
        }
    }

    // ── coordenadas ──────────────────────────────────────────────────────

    fn origin(&self) -> Pos2 {
        self.canvas_rect.min + self.pan
    }
    fn to_screen(&self, x: f64, y: f64) -> Pos2 {
        let o = self.origin();
        pos2(o.x + x as f32 * self.zoom, o.y + y as f32 * self.zoom)
    }
    fn to_world(&self, q: Pos2) -> (f64, f64) {
        let o = self.origin();
        (((q.x - o.x) / self.zoom) as f64, ((q.y - o.y) / self.zoom) as f64)
    }
    fn frame_rect(&self, id: Id) -> Option<egui::Rect> {
        let f = self.canvas.frame(id)?;
        Some(egui::Rect::from_min_size(
            self.to_screen(f.x, f.y),
            egui::vec2(f.w as f32 * self.zoom, f.h as f32 * self.zoom),
        ))
    }
    #[allow(dead_code)] // usado na sincronização nativa do macOS
    fn body_rect(&self, id: Id) -> Option<egui::Rect> {
        let r = self.frame_rect(id)?;
        Some(egui::Rect::from_min_max(
            pos2(r.min.x, r.min.y + HEADER as f32 * self.zoom),
            r.max,
        ))
    }
    fn viewport_world(&self) -> WorldRect {
        let (x0, y0) = self.to_world(self.canvas_rect.min);
        let (x1, y1) = self.to_world(self.canvas_rect.max);
        WorldRect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }

    /// Retângulo de tela que ainda vale desenhar: a área do canvas mais uma
    /// margem pequena, para nada aparecer com um degrau ao arrastar a vista.
    fn visible_rect(&self) -> egui::Rect {
        self.canvas_rect.expand(CULL_PAD)
    }

    /// Lod por zoom e por tamanho: com a vista afastada, ou com o quadro
    /// pequeno na tela, basta retângulo, título e host.
    fn lod(&self, r: egui::Rect) -> bool {
        self.zoom < LOD_ZOOM || r.width() < LOD_MIN_W || r.height() < LOD_MIN_H
    }

    fn frame_at(&self, q: Pos2) -> Option<Id> {
        // o último desenhado é o de cima
        self.canvas
            .frames
            .iter()
            .rev()
            .find(|f| self.frame_rect(f.id).is_some_and(|r| r.contains(q)))
            .map(|f| f.id)
    }

    fn fit(&mut self) {
        let Some(b) = self.canvas.bounds() else {
            self.zoom = 1.0;
            self.pan = self.canvas_rect.size() / 2.0 - egui::vec2(360.0, 260.0);
            return;
        };
        let b = WorldRect { x: b.x - 60.0, y: b.y - 60.0, w: b.w + 120.0, h: b.h + 120.0 };
        self.zoom = (self.canvas_rect.width() / b.w as f32)
            .min(self.canvas_rect.height() / b.h as f32)
            .clamp(0.05, 1.5);
        self.pan = self.canvas_rect.size() / 2.0
            - egui::vec2((b.x + b.w / 2.0) as f32, (b.y + b.h / 2.0) as f32) * self.zoom;
        self.changed();
    }

    fn go_to(&mut self, id: Id) {
        if !self.canvas_rect.is_positive() {
            self.selected = Some(id);
            self.pulse = Some((id, Instant::now()));
            return;
        }
        if let Some(f) = self.canvas.frame(id) {
            let c = egui::vec2((f.x + f.w / 2.0) as f32, (f.y + f.h / 2.0) as f32);
            if self.zoom < 0.6 {
                self.zoom = 0.8;
            }
            self.pan = self.canvas_rect.size() / 2.0 - c * self.zoom;
            self.selected = Some(id);
            self.pulse = Some((id, Instant::now()));
            self.changed();
        }
    }

    // ── quadros vivos ────────────────────────────────────────────────────

    /// Decide quem vive, cria/destrói backends e pede miniaturas de quem
    /// saiu de vista. Nada carrega antes de existir quadro visível.
    fn update_live(&mut self) {
        if !Backend::available() {
            self.live.clear();
            return;
        }
        let live = self.canvas.live_set(self.viewport_world(), self.zoom as f64, false, self.focus);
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

    /// Lê os snapshots: título, URL, erro, bifurcações, bloqueios,
    /// miniatura pronta, saída do foco. Bifurcar de um pai que já tem o
    /// destino aberto pula para o quadro existente em vez de duplicar.
    fn poll_native(&mut self, ctx: &egui::Context) {
        let due = self.last_poll.elapsed() > POLL;
        if due {
            self.last_poll = Instant::now();
        }
        let ids: Vec<Id> = self.backends.keys().copied().collect();
        for id in ids {
            let Some(b) = self.backends.get(&id) else { continue };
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
                self.out.push(Out::Toast(format!("bloqueado no webcanvas: {blocked}")));
            }
            for fork_url in &snap.forks {
                if let Some(existing) = self.canvas.find_by_url(fork_url) {
                    if existing != id {
                        self.go_to(existing);
                        self.out.push(Out::Toast("esse link já está aberto no canvas".into()));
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

    /// Posiciona as views nativas depois de desenhar painéis e diálogos
    /// (o app chama no fim do quadro, como `video.sync`). `covered` —
    /// paleta, configurações, diálogo abertos — esconde tudo: menu egui
    /// nunca fica por baixo de view nativa.
    pub fn sync_native(&mut self, ctx: &egui::Context, frame: &eframe::Frame, covered: bool) {
        let screen = ctx.content_rect();
        // durante o zoom, miniatura no lugar da view: redimensionar a
        // WKWebView a cada passo é reflow da página; transladar (pan) é
        // barato e acompanha o gesto.
        let zooming = self
            .last_zoom_change
            .is_some_and(|t| t.elapsed() < Duration::from_millis(140));
        if zooming {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        let placements: HashMap<Id, Placement> = self.placements.iter().copied().collect();
        for (id, b) in &mut self.backends {
            match placements.get(id) {
                Some(at) if !covered && !zooming && self.live.contains(id) => {
                    b.place(frame, screen, *at)
                }
                _ => b.hide(frame, screen),
            }
        }
    }

    /// Aba trocada/fechada, app saindo: nenhuma view fica sobre outra tela.
    pub fn hide_all(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let screen = ctx.content_rect();
        for b in self.backends.values_mut() {
            b.hide(frame, screen);
        }
        self.focus = None;
    }

    // ── comandos da paleta ───────────────────────────────────────────────

    pub fn tidy(&mut self) {
        self.canvas.tidy();
        self.changed();
    }
    pub fn open_search(&mut self) {
        self.prompt = Some((Prompt::Search, String::new()));
    }
    pub fn copy_trail(&mut self, ctx: &egui::Context) {
        ctx.copy_text(self.canvas.export_markdown());
        self.out.push(Out::Toast("trilha copiada como markdown".into()));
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
    }

    // ── interface ────────────────────────────────────────────────────────

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &Cx) -> Vec<Out> {
        let ctx = ui.ctx().clone();
        self.poll_native(&ctx);
        self.toolbar(ui, cx);
        let rect = ui.available_rect_before_wrap();
        self.canvas_rect = rect;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect);
            self.canvas_ui(ui, cx, rect);
        });
        self.maybe_save();
        std::mem::take(&mut self.out)
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, cx: &Cx) {
        let p = cx.palette;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&self.name).color(p.text).strong());
            ui.separator();
            if ui.button("novo quadro").clicked() {
                let at = if self.canvas_rect.is_positive() {
                    let (x, y) = self.to_world(self.canvas_rect.center());
                    (x - FRAME_W / 2.0, y - FRAME_H / 2.0)
                } else {
                    (0.0, 0.0)
                };
                self.prompt = Some((Prompt::NewFrame(at), String::new()));
            }
            if ui.button("nova zona").clicked() {
                let (x, y) = if self.canvas_rect.is_positive() { self.to_world(self.canvas_rect.center()) } else { (0.0, 0.0) };
                let id = self.canvas.add_zone("zona", "#7a9e7e", WorldRect { x: x - 420.0, y: y - 320.0, w: 840.0, h: 640.0 });
                self.prompt = Some((Prompt::ZoneName(id), "zona".into()));
                self.changed();
            }
            if ui.button("arrumar").clicked() {
                self.canvas.tidy();
                self.changed();
            }
            if ui.button("enquadrar").clicked() {
                self.fit();
            }
            if ui.button("copiar trilha").clicked() {
                ui.ctx().copy_text(self.canvas.export_markdown());
                self.out.push(Out::Toast("trilha copiada como markdown".into()));
            }
            if ui.button("salvar como nota").clicked() {
                self.out.push(Out::SaveNote {
                    name: self.name.clone(),
                    markdown: format!("# webcanvas · {}\n\n{}", self.name, self.canvas.export_markdown()),
                });
            }
            if !self.canvas.closed.is_empty() && ui.button("reabrir fechado").clicked() {
                if let Some(id) = self.canvas.reopen_closed(None) {
                    self.go_to(id);
                    self.changed();
                }
            }
            if ui.button("buscar").clicked() {
                self.prompt = Some((Prompt::Search, String::new()));
            }
            ui.separator();
            ui.label(egui::RichText::new(format!("{} quadros · {:.0}%", self.canvas.frames.len(), self.zoom * 100.0)).color(p.muted));
            if !Backend::available() {
                ui.label(egui::RichText::new("página viva só no macOS — aqui o quadro abre no navegador").color(p.faint));
            }
        });
    }

    fn canvas_ui(&mut self, ui: &mut egui::Ui, cx: &Cx, rect: egui::Rect) {
        let p = cx.palette;
        let ctx = ui.ctx().clone();
        if let Some(focus) = self.focus {
            self.focus_ui(ui, cx, rect, focus);
            return;
        }
        let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        self.input(ui, &resp, rect);
        self.update_live();
        self.placements.clear();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, p.bg);
        self.draw_grid(&painter, rect, p);
        self.draw_zones(&painter, p);
        self.draw_trails(&painter, p);
        // quadros: miniatura/placeholder primeiro; a view nativa cobre o
        // corpo depois, em sync_native (pós-diálogos).
        let frames: Vec<Id> = self.canvas.frames.iter().map(|f| f.id).collect();
        for id in frames {
            self.draw_frame(ui, &painter, id, p);
        }
        if let Some(Drag::Connector(from)) = self.drag {
            if let (Some(r), Some(q)) = (self.frame_rect(from), ui.input(|i| i.pointer.hover_pos())) {
                painter.line_segment([pos2(r.max.x, r.center().y), q], egui::Stroke::new(1.5_f32, p.accent_strong));
            }
        }
        if self.canvas.frames.is_empty() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "duplo clique no vazio cria um quadro\nvocê não quer abrir menos abas; quer lembrar por que as abriu",
                egui::FontId::proportional(14.0),
                p.muted,
            );
        }
        self.draw_minimap(ui, &painter, rect, p);
        self.pill_ui(ui, rect, p);
        self.prompt_ui(ui, rect, p);
        let _ = ctx;
    }

    fn draw_grid(&self, painter: &egui::Painter, rect: egui::Rect, p: crate::theme::Palette) {
        // pontos a cada 80 unidades do mundo; longe demais, some
        let step = 80.0 * self.zoom;
        if step < 18.0 {
            return;
        }
        let o = self.origin();
        let mut x = rect.min.x + (o.x - rect.min.x).rem_euclid(step);
        while x < rect.max.x {
            let mut y = rect.min.y + (o.y - rect.min.y).rem_euclid(step);
            while y < rect.max.y {
                painter.circle_filled(pos2(x, y), 1.2, p.border);
                y += step;
            }
            x += step;
        }
    }

    fn zone_color(hex: &str, p: crate::theme::Palette) -> Color32 {
        let h = hex.trim_start_matches('#');
        if h.len() == 6 {
            if let Ok(v) = u32::from_str_radix(h, 16) {
                return Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
            }
        }
        p.accent
    }

    fn draw_zones(&self, painter: &egui::Painter, p: crate::theme::Palette) {
        for z in &self.canvas.zones {
            let r = egui::Rect::from_min_size(
                self.to_screen(z.x, z.y),
                egui::vec2(z.w as f32 * self.zoom, z.h as f32 * self.zoom),
            );
            if !r.intersects(self.visible_rect()) {
                continue;
            }
            let c = Self::zone_color(&z.color, p);
            painter.rect(r, 10.0, c.gamma_multiply(0.10), egui::Stroke::new(1.0_f32, c.gamma_multiply(0.55)), egui::StrokeKind::Inside);
            painter.text(
                r.min + egui::vec2(10.0, 8.0),
                egui::Align2::LEFT_TOP,
                &z.name,
                egui::FontId::proportional(12.0),
                c,
            );
        }
    }

    fn draw_trails(&self, painter: &egui::Painter, p: crate::theme::Palette) {
        for t in &self.canvas.trails {
            let (Some(a), Some(b)) = (self.frame_rect(t.from), self.frame_rect(t.to)) else { continue };
            if !a.intersects(self.visible_rect()) && !b.intersects(self.visible_rect()) {
                continue;
            }
            let start = pos2(a.max.x, a.center().y);
            let end = pos2(b.min.x, b.center().y);
            let bend = ((end.x - start.x).abs() * 0.4).max(40.0);
            let hot = self.selected == Some(t.from) || self.selected == Some(t.to);
            let stroke = egui::Stroke::new(if hot { 2.0_f32 } else { 1.2_f32 }, if hot { p.accent_strong } else { p.muted });
            painter.add(egui::Shape::CubicBezier(egui::epaint::CubicBezierShape::from_points_stroke(
                [start, pos2(start.x + bend, start.y), pos2(end.x - bend, end.y), end],
                false,
                Color32::TRANSPARENT,
                stroke,
            )));
            painter.circle_filled(end, 3.0, stroke.color);
        }
    }

    /// Botões da barra do quadro: (rótulo, retângulo) da direita para a
    /// esquerda. O clique é resolvido à mão em `input`, antes do arrasto.
    fn header_buttons(&self, r: egui::Rect) -> Vec<(&'static str, egui::Rect)> {
        let h = (HEADER as f32 * self.zoom).min(r.height());
        let side = h.min(30.0);
        let mut x = r.max.x - 4.0;
        let mut out = Vec::new();
        for label in ["fechar", "fora", "foco", "recarregar", "avançar", "voltar"] {
            x -= side;
            out.push((label, egui::Rect::from_min_size(pos2(x, r.min.y + (h - side) / 2.0), egui::vec2(side, side))));
        }
        out
    }

    fn draw_frame(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, id: Id, p: crate::theme::Palette) {
        let Some(f) = self.canvas.frame(id).cloned() else { return };
        let Some(r) = self.frame_rect(id) else { return };
        if !r.intersects(self.visible_rect()) {
            return;
        }
        let selected = self.selected == Some(id);
        let header_h = (HEADER as f32 * self.zoom).min(r.height());
        let header = egui::Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + header_h));
        let body = egui::Rect::from_min_max(pos2(r.min.x, header.max.y), r.max);
        painter.rect(r, 8.0, p.bg_secondary, egui::Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, if selected { p.accent_strong } else { p.border }), egui::StrokeKind::Inside);
        painter.rect_filled(header, egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, if selected { p.bg_active } else { p.bg_hover });
        if let Some((pid, at)) = self.pulse {
            if pid == id && at.elapsed() < Duration::from_millis(700) {
                let a = 1.0 - at.elapsed().as_secs_f32() / 0.7;
                painter.rect(r.expand(3.0), 10.0, Color32::TRANSPARENT, egui::Stroke::new(2.5_f32, p.accent_strong.gamma_multiply(a)), egui::StrokeKind::Outside);
                ui.ctx().request_repaint();
            }
        }
        if header_h > 16.0 {
            let label = if f.title.trim().is_empty() { host_of(&f.url) } else { f.title.clone() };
            let glyph = match f.state {
                FrameState::Loading => "… ",
                FrameState::Error => "! ",
                _ => "",
            };
            painter.text(
                header.min + egui::vec2(10.0, header_h / 2.0),
                egui::Align2::LEFT_CENTER,
                format!("{glyph}{label}"),
                egui::FontId::proportional(12.5),
                p.text,
            );
            if (selected || ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| r.contains(q))) && !self.lod(r) {
                for (label, br) in self.header_buttons(r) {
                    let glyph = match label {
                        "voltar" => crate::icons::ARROW_LEFT,
                        "avançar" => crate::icons::ARROW_RIGHT,
                        "recarregar" => crate::icons::ROTATE_CW,
                        "foco" => crate::icons::MAXIMIZE_2,
                        "fora" => crate::icons::EXTERNAL_LINK,
                        _ => crate::icons::X,
                    };
                    painter.text(br.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(13.0), p.muted);
                }
            }
        }
        // corpo: miniatura ou placeholder; a view viva cobre depois
        let live_here = self.live.contains(&id) && Backend::available();
        if let Some(tex) = if self.lod(r) { None } else { self.thumbs.get(&id) } {
            painter.image(tex.id(), body, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } else {
            painter.rect_filled(body, 0.0, p.bg);
            if body.height() > 60.0 {
                painter.text(body.center() + egui::vec2(0.0, -12.0), egui::Align2::CENTER_CENTER, host_of(&f.url), egui::FontId::proportional(15.0), p.muted);
                let sub = match f.state {
                    FrameState::Error => "não carregou — recarregar na barra, ou abrir fora",
                    FrameState::Loading => "carregando…",
                    _ if !Backend::available() => "abrir no navegador do sistema (botão fora)",
                    _ => "aproxime para a página ficar viva",
                };
                painter.text(body.center() + egui::vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, sub, egui::FontId::proportional(11.5), p.faint);
            }
        }
        if live_here {
            self.placements.push((id, Placement { rect: body, clip: self.canvas_rect, visible: true, interactive: false }));
        }
        // alça de redimensionar e conector de trilha, no selecionado
        if selected {
            let handle = egui::Rect::from_min_size(r.max - egui::vec2(16.0, 16.0), egui::vec2(16.0, 16.0));
            painter.rect_filled(handle, 4.0, p.accent_soft);
            painter.circle_filled(pos2(r.max.x, r.center().y), 6.0, p.accent_strong);
        }
    }

    fn minimap_rect(&self, rect: egui::Rect) -> egui::Rect {
        let size = egui::vec2(190.0, 130.0);
        egui::Rect::from_min_size(rect.max - size - egui::vec2(14.0, 14.0), size)
    }

    fn draw_minimap(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, rect: egui::Rect, p: crate::theme::Palette) {
        let Some(b) = self.canvas.bounds() else { return };
        let map = self.minimap_rect(rect);
        painter.rect(map, 8.0, p.bg_secondary.gamma_multiply(0.92), egui::Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
        let pad = 120.0;
        let (x0, y0, w, h) = (b.x - pad, b.y - pad, b.w + pad * 2.0, b.h + pad * 2.0);
        let scale = (map.width() / w as f32).min(map.height() / h as f32);
        let at = |x: f64, y: f64| pos2(map.min.x + (x - x0) as f32 * scale, map.min.y + (y - y0) as f32 * scale);
        for z in &self.canvas.zones {
            let r = egui::Rect::from_min_size(at(z.x, z.y), egui::vec2(z.w as f32 * scale, z.h as f32 * scale));
            painter.rect_filled(r, 3.0, Self::zone_color(&z.color, p).gamma_multiply(0.25));
        }
        for f in &self.canvas.frames {
            let r = egui::Rect::from_min_size(at(f.x, f.y), egui::vec2((f.w as f32 * scale).max(3.0), (f.h as f32 * scale).max(3.0)));
            painter.rect_filled(r, 2.0, if self.selected == Some(f.id) { p.accent_strong } else { p.muted });
        }
        let vp = self.viewport_world();
        let vr = egui::Rect::from_min_size(at(vp.x, vp.y), egui::vec2(vp.w as f32 * scale, vp.h as f32 * scale));
        painter.rect(vr.intersect(map), 3.0, Color32::TRANSPARENT, egui::Stroke::new(1.2_f32, p.accent_strong), egui::StrokeKind::Inside);
        // clicar no minimapa navega
        let resp = ui.interact(map, ui.scope_id().with(("webcanvas-minimap", &self.name)), egui::Sense::click_and_drag());
        if resp.clicked() || resp.dragged() {
            if let Some(q) = resp.interact_pointer_pos() {
                let wx = x0 + ((q.x - map.min.x) / scale) as f64;
                let wy = y0 + ((q.y - map.min.y) / scale) as f64;
                self.pan = rect.size() / 2.0 - egui::vec2(wx as f32, wy as f32) * self.zoom;
                self.changed();
            }
        }
    }

    /// Pílula de entrada: botão fixo no rodapé do canvas que abre o prompt
    /// de busca/endereço. Some enquanto há prompt aberto.
    fn pill_ui(&mut self, ui: &mut egui::Ui, rect: egui::Rect, p: crate::theme::Palette) {
        if self.prompt.is_some() {
            return;
        }
        egui::Area::new(egui::Id::unique(("webcanvas-pill", &self.name)))
            .fixed_pos(pos2(rect.center().x - 150.0, rect.bottom() - 52.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::new().fill(p.bg_secondary).stroke(egui::Stroke::new(1.0_f32, p.border)).corner_radius(10.0).inner_margin(12.0).show(ui, |ui| {
                    if ui.button("buscar ou abrir endereço").clicked() {
                        self.prompt = Some((Prompt::Pill, String::new()));
                    }
                });
            });
    }

    fn prompt_ui(&mut self, ui: &mut egui::Ui, rect: egui::Rect, p: crate::theme::Palette) {
        let Some((kind, mut buf)) = self.prompt.take() else { return };
        let (title, hint) = match kind {
            Prompt::NewFrame(_) => ("endereço do quadro", "example.com ou https://…"),
            Prompt::Address(_) => ("endereço", "example.com ou https://…"),
            Prompt::ZoneName(_) => ("nome da zona", "tema"),
            Prompt::Search => ("buscar no canvas", "título ou endereço"),
            Prompt::Pill => ("buscar ou abrir endereço", "busque no canvas ou digite um endereço"),
        };
        let mut done: Option<bool> = None;
        egui::Area::new(egui::Id::unique(("webcanvas-prompt", &self.name)))
            .fixed_pos(pos2(rect.center().x - 230.0, rect.top() + 18.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::new().fill(p.bg_secondary).stroke(egui::Stroke::new(1.0_f32, p.border)).corner_radius(10.0).inner_margin(12.0).show(ui, |ui| {
                    ui.set_width(436.0);
                    ui.label(egui::RichText::new(title).color(p.muted));
                    let r = ui.add(egui::TextEdit::singleline(&mut buf).hint_text(hint).desired_width(f32::INFINITY));
                    r.request_focus();
                    if matches!(kind, Prompt::Search | Prompt::Pill) {
                        // busca ao vivo: Enter pula para o próximo acerto
                        self.search_hits = self.canvas.search(&buf);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("confirmar").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                            done = Some(true);
                        }
                        if ui.button("cancelar").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            done = Some(false);
                        }
                        if matches!(kind, Prompt::Search | Prompt::Pill) && !self.search_hits.is_empty() {
                            ui.label(egui::RichText::new(format!("{} acertos", self.search_hits.len())).color(p.faint));
                        }
                    });
                });
            });
        match done {
            Some(true) => self.confirm_prompt(kind, buf),
            Some(false) => {}
            None => self.prompt = Some((kind, buf)),
        }
    }

    fn confirm_prompt(&mut self, kind: Prompt, buf: String) {
        match kind {
            Prompt::NewFrame(at) => match self.canvas.add_frame(&buf, at, None) {
                Some(id) => {
                    self.selected = Some(id);
                    self.canvas.touch(id);
                    self.changed();
                }
                None => self.out.push(Out::Toast("endereço inválido — só http, https ou um domínio".into())),
            },
            Prompt::Address(id) => {
                if normalize_url(&buf).is_some() && self.canvas.set_url(id, &buf) {
                    self.loaded_url.remove(&id);
                    self.changed();
                } else {
                    self.out.push(Out::Toast("endereço inválido — só http, https ou um domínio".into()));
                }
            }
            Prompt::ZoneName(id) => {
                if let Some(z) = self.canvas.zones.iter_mut().find(|z| z.id == id) {
                    if !buf.trim().is_empty() {
                        z.name = buf.trim().to_string();
                    }
                }
                self.changed();
            }
            Prompt::Search => {
                if !self.search_hits.is_empty() {
                    let id = self.search_hits[self.search_at % self.search_hits.len()];
                    self.search_at += 1;
                    self.go_to(id);
                }
            }
            Prompt::Pill => {
                let texto = buf.trim().to_string();
                let parece_endereco = texto.contains('.') || texto.to_lowercase().starts_with("http");
                if parece_endereco && normalize_url(&texto).is_some() {
                    let at = if self.canvas_rect.is_positive() {
                        self.to_world(self.canvas_rect.center())
                    } else {
                        (0.0, 0.0)
                    };
                    match self.canvas.add_frame(&texto, at, None) {
                        Some(id) => {
                            self.selected = Some(id);
                            self.canvas.touch(id);
                            self.changed();
                        }
                        None => self.out.push(Out::Toast("endereço inválido — só http, https ou um domínio".into())),
                    }
                } else if !self.search_hits.is_empty() {
                    let id = self.search_hits[self.search_at % self.search_hits.len()];
                    self.search_at += 1;
                    self.go_to(id);
                }
            }
        }
    }

    fn focus_ui(&mut self, ui: &mut egui::Ui, cx: &Cx, rect: egui::Rect, focus: Id) {
        let p = cx.palette;
        self.update_live();
        self.placements.clear();
        let strip = egui::Rect::from_min_max(rect.min, pos2(rect.max.x, rect.min.y + FOCUS_STRIP));
        let body = egui::Rect::from_min_max(pos2(rect.min.x, strip.max.y), rect.max);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, p.bg);
        painter.rect_filled(strip, 0.0, p.bg_secondary);
        let label = self.canvas.frame(focus).map(|f| if f.title.trim().is_empty() { host_of(&f.url) } else { f.title.clone() }).unwrap_or_default();
        painter.text(strip.min + egui::vec2(14.0, FOCUS_STRIP / 2.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.0), p.text);
        let mut exit = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(strip), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(strip.width() - 300.0);
                if ui.button("voltar").clicked() {
                    self.backend_command(focus, native::CMD_BACK);
                }
                if ui.button("avançar").clicked() {
                    self.backend_command(focus, native::CMD_FORWARD);
                }
                if ui.button("recarregar").clicked() {
                    self.backend_command(focus, native::CMD_RELOAD);
                }
                if ui.button("voltar ao canvas (esc)").clicked() {
                    exit = true;
                }
            });
        });
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            exit = true;
        }
        if Backend::available() {
            self.placements.push((focus, Placement { rect: body, clip: rect, visible: true, interactive: true }));
        } else if let Some(f) = self.canvas.frame(focus) {
            painter.text(body.center(), egui::Align2::CENTER_CENTER, format!("{}\n\npágina viva só no macOS", f.url), egui::FontId::proportional(14.0), p.muted);
        }
        if exit {
            self.focus = None;
        }
    }

    fn backend_command(&mut self, id: Id, command: i32) {
        if let Some(b) = self.backends.get_mut(&id) {
            b.command(command);
        }
    }

    fn header_action(&mut self, id: Id, label: &str) {
        match label {
            "voltar" => self.backend_command(id, native::CMD_BACK),
            "avançar" => self.backend_command(id, native::CMD_FORWARD),
            "recarregar" => {
                self.loaded_url.remove(&id);
                self.backend_command(id, native::CMD_RELOAD);
                if let Some(f) = self.canvas.frame_mut(id) {
                    f.state = FrameState::Loading;
                }
            }
            "foco" => {
                self.canvas.touch(id);
                self.focus = Some(id);
            }
            "fora" => {
                if let Some(f) = self.canvas.frame(id) {
                    let _ = open::that(&f.url);
                }
            }
            "fechar" => {
                if self.canvas.close_frame(id) {
                    if self.selected == Some(id) {
                        self.selected = None;
                    }
                    self.changed();
                }
            }
            _ => {}
        }
    }

    fn input(&mut self, ui: &mut egui::Ui, resp: &egui::Response, rect: egui::Rect) {
        let hover = ui.input(|i| i.pointer.hover_pos()).filter(|q| rect.contains(*q));
        let typing = self.prompt.is_some() || ui.ctx().egui_wants_keyboard_input();
        // zoom no ponteiro: roda e pinça, como no quadro
        if resp.hovered() && !typing {
            let scroll = ui.input(|i| i.smooth_scroll_delta);
            let pinch = ui.input(|i| i.zoom_delta());
            let factor = if pinch != 1.0 { pinch } else { (1.0 + scroll.y * 0.0025).clamp(0.5, 2.0) };
            if factor != 1.0 {
                if let Some(q) = hover {
                    let before = self.to_world(q);
                    self.zoom = (self.zoom * factor).clamp(0.05, 3.0);
                    self.pan = q - rect.min - egui::vec2(before.0 as f32, before.1 as f32) * self.zoom;
                    self.last_zoom_change = Some(Instant::now());
                    self.changed();
                }
            }
            if scroll.x != 0.0 && pinch == 1.0 {
                self.pan.x += scroll.x;
            }
        }
        // teclado do canvas (fora do foco e de campos de texto)
        if !typing {
            let (space, esc, del, find, fit, plus, minus, reopen) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                    i.modifiers.command && i.key_pressed(egui::Key::F),
                    i.modifiers.shift && i.key_pressed(egui::Key::Num1),
                    i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                    i.key_pressed(egui::Key::Minus),
                    i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::T),
                )
            });
            if find {
                self.prompt = Some((Prompt::Search, String::new()));
            } else if space {
                // o gesto do Canvas Browser: Espaço sobre o quadro entra;
                // sobre o vazio, Espaço+arrastar move a vista (abaixo).
                if let Some(id) = hover.and_then(|q| self.frame_at(q)) {
                    self.canvas.touch(id);
                    self.selected = Some(id);
                    self.focus = Some(id);
                    return;
                }
            } else if esc {
                self.selected = None;
            } else if del {
                if let Some(id) = self.selected.take() {
                    self.canvas.close_frame(id);
                    self.changed();
                }
            } else if fit {
                self.fit();
            } else if plus || minus {
                let f = if plus { 1.2 } else { 1.0 / 1.2 };
                let c = rect.center();
                let before = self.to_world(c);
                self.zoom = (self.zoom * f).clamp(0.05, 3.0);
                self.pan = c - rect.min - egui::vec2(before.0 as f32, before.1 as f32) * self.zoom;
                self.last_zoom_change = Some(Instant::now());
                self.changed();
            } else if reopen {
                if let Some(id) = self.canvas.reopen_closed(None) {
                    self.go_to(id);
                    self.changed();
                }
            }
        }
        // ponteiro
        let space_down = !typing && ui.input(|i| i.key_down(egui::Key::Space));
        if resp.double_clicked() && !typing {
            if let Some(q) = hover {
                if let Some(id) = self.frame_at(q) {
                    // duplo clique na barra edita o endereço; no corpo, foca
                    let r = self.frame_rect(id).unwrap_or(rect);
                    if q.y < r.min.y + HEADER as f32 * self.zoom {
                        let url = self.canvas.frame(id).map(|f| f.url.clone()).unwrap_or_default();
                        self.prompt = Some((Prompt::Address(id), url));
                    } else {
                        self.focus = Some(id);
                    }
                } else if let Some(t) = self.trail_at(q) {
                    self.canvas.disconnect(t.from, t.to);
                    self.changed();
                } else {
                    let at = self.to_world(q);
                    self.prompt = Some((Prompt::NewFrame(at), String::new()));
                }
                return;
            }
        }
        if resp.drag_started() {
            if let Some(q) = hover {
                self.drag = Some(self.drag_target(q, space_down, ui));
            }
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            match self.drag {
                Some(Drag::Pan) => {
                    self.pan += d;
                    self.changed();
                }
                Some(Drag::Move(id)) => {
                    let (dx, dy) = (d.x as f64 / self.zoom as f64, d.y as f64 / self.zoom as f64);
                    if let Some(f) = self.canvas.frame(id) {
                        let (x, y) = (f.x + dx, f.y + dy);
                        self.canvas.move_frame(id, x, y);
                    }
                    self.changed();
                }
                Some(Drag::Resize(id)) => {
                    if let Some(f) = self.canvas.frame(id) {
                        let (w, h) = (f.w + d.x as f64 / self.zoom as f64, f.h + d.y as f64 / self.zoom as f64);
                        self.canvas.resize_frame(id, w, h);
                    }
                    self.last_zoom_change = Some(Instant::now()); // miniatura durante o gesto
                    self.changed();
                }
                Some(Drag::Zone(id)) => {
                    self.canvas.move_zone(id, d.x as f64 / self.zoom as f64, d.y as f64 / self.zoom as f64);
                    self.changed();
                }
                Some(Drag::Connector(_)) | None => {}
            }
        }
        if resp.drag_stopped() {
            if let Some(Drag::Connector(from)) = self.drag {
                if let Some(to) = hover.and_then(|q| self.frame_at(q)) {
                    if self.canvas.connect(from, to) {
                        self.changed();
                    }
                }
            }
            self.drag = None;
        }
        if resp.clicked() && !typing {
            if let Some(q) = hover.filter(|q| !self.minimap_rect(rect).contains(*q)) {
                // botões da barra primeiro
                let mut acted = false;
                if let Some(id) = self.frame_at(q) {
                    if let Some(r) = self.frame_rect(id) {
                        for (label, br) in self.header_buttons(r) {
                            if br.contains(q) && (self.selected == Some(id) || r.contains(q)) {
                                self.selected = Some(id);
                                self.header_action(id, label);
                                acted = true;
                                break;
                            }
                        }
                    }
                }
                if !acted {
                    self.selected = self.frame_at(q);
                    if let Some(id) = self.selected {
                        self.canvas.touch(id);
                    }
                }
            }
        }
    }

    fn drag_target(&mut self, q: Pos2, space_down: bool, ui: &egui::Ui) -> Drag {
        let middle = ui.input(|i| i.pointer.middle_down());
        if middle || (space_down && self.frame_at(q).is_none()) {
            return Drag::Pan;
        }
        if let Some(id) = self.frame_at(q) {
            self.selected = Some(id);
            self.canvas.touch(id);
            if let Some(r) = self.frame_rect(id) {
                if q.distance(pos2(r.max.x, r.center().y)) < 12.0 {
                    return Drag::Connector(id);
                }
                if q.x > r.max.x - 18.0 && q.y > r.max.y - 18.0 {
                    return Drag::Resize(id);
                }
            }
            return Drag::Move(id);
        }
        // rótulo da zona arrasta a zona (e carrega os contidos)
        for z in self.canvas.zones.clone() {
            let r = egui::Rect::from_min_size(self.to_screen(z.x, z.y), egui::vec2(z.w as f32 * self.zoom, 28.0));
            if r.contains(q) {
                return Drag::Zone(z.id);
            }
        }
        Drag::Pan
    }

    fn trail_at(&self, q: Pos2) -> Option<Trail> {
        // perto do meio da curva, com tolerância generosa
        self.canvas.trails.iter().copied().find(|t| {
            let (Some(a), Some(b)) = (self.frame_rect(t.from), self.frame_rect(t.to)) else { return false };
            let mid = pos2((a.max.x + b.min.x) / 2.0, (a.center().y + b.center().y) / 2.0);
            q.distance(mid) < 14.0
        })
    }
}
