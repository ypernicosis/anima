//! Pré-visualização real da placa no estúdio EDA.
//!
//! Em 2D usa o renderizador próprio `techne_render` (Kelvin/wgpu com fallback
//! CPU); em 3D usa o raytracer Kelvin via `techne_eda_3d`. Ambos rodam numa
//! thread de fundo para não travar a UI. O estado guarda o PNG final, os
//! metadados do render e a textura egui exibida no modal, além de disparar a
//! exportação do pacote de fabricação (`techne_eda_fab`) em thread própria.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui;
use techne_eda_3d::{Board3dMeta, Board3dOptions, Board3dQuality, Board3dSide};
use techne_eda_fab::FabOptions;
use techne_render::{
    decode_png_rgba, PcbRenderer, RenderBackend, RenderConfig, RenderMeta, RenderPalette,
    RenderSide, RgbaImage,
};

use crate::icons;
use crate::kit;
use crate::theme::Palette;

const DEFAULT_WIDTH: u32 = 1200;
const DEFAULT_HEIGHT: u32 = 900;
const DEFAULT_3D_WIDTH: u32 = 800;
const DEFAULT_3D_HEIGHT: u32 = 600;
const PREVIEW_POLL: Duration = Duration::from_millis(50);
const MIN_ZOOM: f32 = 1.0;
const MAX_ZOOM: f32 = 8.0;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Modo de visualização do modal: prévia 2D (`techne_render`) ou 3D
/// (raytracing Kelvin via `techne_eda_3d`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum PreviewMode {
    #[default]
    Board2d,
    Render3d,
}

impl PreviewMode {
    fn is_3d(self) -> bool {
        matches!(self, PreviewMode::Render3d)
    }
}

/// Metadados do render atual, variando conforme o modo.
#[derive(Clone, Debug)]
pub(crate) enum PreviewMeta {
    Board2d(RenderMeta),
    Board3d(Board3dMeta),
}

impl PreviewMeta {
    fn mode(&self) -> PreviewMode {
        match self {
            PreviewMeta::Board2d(_) => PreviewMode::Board2d,
            PreviewMeta::Board3d(_) => PreviewMode::Render3d,
        }
    }

    fn summary(&self) -> String {
        match self {
            PreviewMeta::Board2d(meta) => format!(
                "{}×{} px · backend {} · {} primitivas · carregar {:.0} ms · construir {:.0} ms · desenhar {:.0} ms · {:.2} px/mm · PNG {} bytes",
                meta.width,
                meta.height,
                meta.backend,
                meta.primitives,
                meta.load_ms,
                meta.build_ms,
                meta.draw_ms,
                meta.output_px_per_mm,
                meta.png_bytes,
            ),
            PreviewMeta::Board3d(meta) => format!(
                "{}×{} px · lado {} · qualidade {} · backend {} · {} triângulos · {} stand-ins · carregar {:.0} ms · render {:.0} ms · total {:.0} ms · PNG {} bytes",
                meta.width,
                meta.height,
                meta.side,
                meta.quality,
                meta.backend,
                meta.triangles,
                meta.synthesized_parts,
                meta.load_ms,
                meta.render_ms,
                meta.elapsed_ms,
                meta.png_bytes,
            ),
        }
    }

    fn warnings(&self) -> &[String] {
        match self {
            PreviewMeta::Board2d(meta) => &meta.warnings,
            PreviewMeta::Board3d(meta) => &meta.warnings,
        }
    }
}

/// Resultado decodificado de um render, pronto para virar textura egui.
pub(crate) struct PreviewReady {
    pub png: Vec<u8>,
    pub rgba: RgbaImage,
    pub meta: PreviewMeta,
}

pub(crate) struct PreviewMsg {
    generation: u64,
    result: Result<PreviewReady, String>,
}

/// Resumo da exportação de fabricação concluída pelo worker.
pub(crate) struct FabDone {
    pub zip_path: PathBuf,
    pub files: usize,
    pub bytes: u64,
}

pub(crate) struct FabMsg {
    generation: u64,
    result: Result<FabDone, String>,
}

/// Estado da janela de pré-visualização da placa.
pub(crate) struct PcbPreviewState {
    pub open: bool,
    pub mode: PreviewMode,
    /// Modo do último render pedido (o worker captura a config daquele modo).
    pub last_mode: PreviewMode,
    /// Dimensões ativas do modo atual (2D: 1200×900; 3D: 800×600 por padrão).
    pub width: u32,
    pub height: u32,
    pub size_2d: (u32, u32),
    pub size_3d: (u32, u32),
    /// Incrementada a cada pedido; respostas de gerações antigas são descartadas.
    pub generation: u64,
    pub status: Option<String>,
    pub error: Option<String>,
    pub texture: Option<egui::TextureHandle>,
    pub image_size: (u32, u32),
    pub png: Vec<u8>,
    pub meta: Option<PreviewMeta>,
    pub side: RenderSide,
    pub palette: RenderPalette,
    pub side_3d: Board3dSide,
    pub quality_3d: Board3dQuality,
    pub rendering: bool,
    pub receiver: Option<Receiver<PreviewMsg>>,
    pub fabricating: bool,
    pub fab_status: Option<String>,
    pub fab_error: Option<String>,
    pub fab_generation: u64,
    pub fab_receiver: Option<Receiver<FabMsg>>,
    pub board_name: String,
    pub zoom: f32,
    pub pan: egui::Vec2,
}

impl Default for PcbPreviewState {
    fn default() -> Self {
        Self {
            open: false,
            mode: PreviewMode::Board2d,
            last_mode: PreviewMode::Board2d,
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            size_2d: (DEFAULT_WIDTH, DEFAULT_HEIGHT),
            size_3d: (DEFAULT_3D_WIDTH, DEFAULT_3D_HEIGHT),
            generation: 0,
            status: None,
            error: None,
            texture: None,
            image_size: (0, 0),
            png: Vec::new(),
            meta: None,
            side: RenderSide::Front,
            palette: RenderPalette::Kicad,
            side_3d: Board3dSide::Top,
            quality_3d: Board3dQuality::Basic,
            rendering: false,
            receiver: None,
            fabricating: false,
            fab_status: None,
            fab_error: None,
            fab_generation: 0,
            fab_receiver: None,
            board_name: "placa".into(),
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
        }
    }
}

impl PcbPreviewState {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Configuração 2D (sempre nas dimensões guardadas para o modo 2D).
    pub(crate) fn config(&self) -> RenderConfig {
        RenderConfig {
            width: self.size_2d.0,
            height: self.size_2d.1,
            palette: self.palette,
            side: Some(self.side),
            backend: RenderBackend::Auto,
            ..RenderConfig::default()
        }
    }

    /// Opções 3D (dimensões do modo 3D, lado top/bottom e qualidade atuais).
    pub(crate) fn config_3d(&self) -> Board3dOptions {
        Board3dOptions {
            width: self.size_3d.0,
            height: self.size_3d.1,
            side: self.side_3d,
            quality: self.quality_3d,
            ..Board3dOptions::default()
        }
    }

    fn reset_view(&mut self) {
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
    }

    fn set_mode(&mut self, mode: PreviewMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        match mode {
            PreviewMode::Board2d => {
                self.width = self.size_2d.0;
                self.height = self.size_2d.1;
            }
            PreviewMode::Render3d => {
                self.width = self.size_3d.0;
                self.height = self.size_3d.1;
            }
        }
        self.reset_view();
    }

    /// Abre a pré-visualização e dispara o render inicial numa thread de fundo.
    #[cfg(test)]
    pub(crate) fn open_with(&mut self, pcb_text: &str, width: u32, height: u32) {
        self.open_with_named(pcb_text, width, height, "placa");
    }

    /// Como [`Self::open_with`], guardando o nome da placa para o ZIP sugerido.
    pub(crate) fn open_with_named(
        &mut self,
        pcb_text: &str,
        width: u32,
        height: u32,
        board_name: &str,
    ) {
        self.open = true;
        self.board_name = if board_name.trim().is_empty() {
            "placa".into()
        } else {
            board_name.trim().to_string()
        };
        self.size_2d = (
            width.clamp(16, techne_render::MAX_SIDE),
            height.clamp(16, techne_render::MAX_SIDE),
        );
        self.mode = PreviewMode::Board2d;
        self.last_mode = PreviewMode::Board2d;
        self.width = self.size_2d.0;
        self.height = self.size_2d.1;
        self.texture = None;
        self.image_size = (0, 0);
        self.png.clear();
        self.meta = None;
        self.error = None;
        self.status = None;
        self.rendering = false;
        self.receiver = None;
        self.reset_view();
        self.generation = self.generation.wrapping_add(1);
        self.fab_generation = self.fab_generation.wrapping_add(1);
        self.fab_receiver = None;
        self.fabricating = false;
        self.fab_status = None;
        self.fab_error = None;
        if pcb_text.trim().is_empty() {
            self.error = Some("a placa atual está vazia — nada para renderizar.".into());
            return;
        }
        self.start_render(pcb_text.to_string());
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
        self.generation = self.generation.wrapping_add(1);
        self.mode = PreviewMode::Board2d;
        self.last_mode = PreviewMode::Board2d;
        self.width = self.size_2d.0;
        self.height = self.size_2d.1;
        self.receiver = None;
        self.rendering = false;
        self.status = None;
        self.error = None;
        self.texture = None;
        self.image_size = (0, 0);
        self.png.clear();
        self.meta = None;
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        self.fab_generation = self.fab_generation.wrapping_add(1);
        self.fab_receiver = None;
        self.fabricating = false;
        self.fab_status = None;
        self.fab_error = None;
    }

    fn start_render(&mut self, pcb_text: String) {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let mode = self.mode;
        self.last_mode = mode;
        let (width, height) = match mode {
            PreviewMode::Board2d => self.size_2d,
            PreviewMode::Render3d => self.size_3d,
        };
        self.width = width;
        self.height = height;
        let cfg_2d = (mode == PreviewMode::Board2d).then(|| self.config());
        let opts_3d = mode.is_3d().then(|| self.config_3d());
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.rendering = true;
        self.status = Some(match mode {
            PreviewMode::Board2d => "renderizando 2D…".into(),
            PreviewMode::Render3d => "renderizando 3D (raytracing Kelvin)…".into(),
        });
        self.error = None;
        self.texture = None;
        self.image_size = (0, 0);
        self.png.clear();
        self.meta = None;
        let spawned = std::thread::Builder::new()
            .name("techne-pcb-preview".into())
            .spawn(move || {
                let result = match (cfg_2d.as_ref(), opts_3d.as_ref()) {
                    (Some(cfg), _) => render_preview_blocking(&pcb_text, cfg),
                    (_, Some(opts)) => render_preview_3d_blocking(&pcb_text, opts),
                    _ => Err("configuração de render ausente".into()),
                };
                let _ = tx.send(PreviewMsg { generation, result });
            });
        if let Err(err) = spawned {
            self.receiver = None;
            self.rendering = false;
            self.status = None;
            self.error = Some(format!("não consegui iniciar a renderização: {err}"));
        }
    }

    fn start_fab(&mut self, pcb_text: String, zip_path: PathBuf) {
        self.fab_generation = self.fab_generation.wrapping_add(1);
        let generation = self.fab_generation;
        let (tx, rx) = mpsc::channel();
        self.fab_receiver = Some(rx);
        self.fabricating = true;
        self.fab_status = Some("gerando pacote de fabricação…".into());
        self.fab_error = None;
        let spawned = std::thread::Builder::new()
            .name("techne-pcb-fab".into())
            .spawn(move || {
                let result = export_fab_blocking(&pcb_text, &zip_path);
                let _ = tx.send(FabMsg { generation, result });
            });
        if let Err(err) = spawned {
            self.fab_receiver = None;
            self.fabricating = false;
            self.fab_status = None;
            self.fab_error = Some(format!(
                "não consegui iniciar a exportação de fabricação: {err}"
            ));
        }
    }

    fn pick_fab_zip_and_start(&mut self, pcb_text: &str) {
        if pcb_text.trim().is_empty() {
            self.fab_status = None;
            self.fab_error = Some("a placa atual está vazia — nada para fabricar.".into());
            return;
        }
        let stem = if self.board_name.trim().is_empty() {
            "placa".to_string()
        } else {
            techne_core::techne::slug(self.board_name.trim())
        };
        let default_name = format!("{stem}-fab.zip");
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ZIP", &["zip"])
            .set_file_name(default_name)
            .save_file()
        {
            self.start_fab(pcb_text.to_string(), path);
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        self.poll_render(ctx);
        self.poll_fab();
        if self.rendering || self.fabricating {
            ctx.request_repaint_after(PREVIEW_POLL);
        }
    }

    fn poll_render(&mut self, ctx: &egui::Context) {
        let received = match self.receiver.as_ref() {
            Some(rx) => match rx.try_recv() {
                Ok(msg) => Ok(Some(msg)),
                Err(TryRecvError::Empty) => Ok(None),
                Err(TryRecvError::Disconnected) => Err(()),
            },
            None => Ok(None),
        };
        match received {
            Ok(Some(msg)) => {
                if msg.generation != self.generation {
                    // Resposta de um pedido já substituído: descarta.
                    self.receiver = None;
                    self.rendering = false;
                    self.status = None;
                } else {
                    self.receiver = None;
                    self.rendering = false;
                    match msg.result {
                        Ok(ready) => self.apply_ready(ctx, ready),
                        Err(err) => {
                            self.status = None;
                            self.error = Some(err);
                        }
                    }
                }
            }
            Err(()) => {
                self.receiver = None;
                self.rendering = false;
                self.status = None;
                if self.error.is_none() {
                    self.error = Some("a renderização foi interrompida antes de terminar.".into());
                }
            }
            Ok(None) => {}
        }
    }

    fn poll_fab(&mut self) {
        let received = match self.fab_receiver.as_ref() {
            Some(rx) => match rx.try_recv() {
                Ok(msg) => Ok(Some(msg)),
                Err(TryRecvError::Empty) => Ok(None),
                Err(TryRecvError::Disconnected) => Err(()),
            },
            None => Ok(None),
        };
        match received {
            Ok(Some(msg)) => {
                if msg.generation != self.fab_generation {
                    self.fab_receiver = None;
                    self.fabricating = false;
                } else {
                    self.fab_receiver = None;
                    self.fabricating = false;
                    match msg.result {
                        Ok(done) => {
                            self.fab_error = None;
                            self.fab_status = Some(format!(
                                "ZIP de fabricação salvo em {} ({} arquivos, {:.1} KB)",
                                done.zip_path.display(),
                                done.files,
                                done.bytes as f64 / 1024.0,
                            ));
                        }
                        Err(err) => {
                            self.fab_status = None;
                            self.fab_error = Some(format!("não consegui fabricar o ZIP: {err}"));
                        }
                    }
                }
            }
            Err(()) => {
                self.fab_receiver = None;
                self.fabricating = false;
                if self.fab_error.is_none() && self.fab_status.is_none() {
                    self.fab_error = Some(
                        "a exportação de fabricação foi interrompida antes de terminar.".into(),
                    );
                }
            }
            Ok(None) => {}
        }
    }

    fn apply_ready(&mut self, ctx: &egui::Context, ready: PreviewReady) {
        let (w, h) = (ready.rgba.width, ready.rgba.height);
        let expected = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if w == 0 || h == 0 || ready.rgba.pixels.len() != expected {
            self.status = None;
            self.error = Some("o renderizador devolveu uma imagem inválida.".into());
            return;
        }
        let image =
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &ready.rgba.pixels);
        self.texture = Some(ctx.load_texture("pcb-preview", image, egui::TextureOptions::LINEAR));
        self.image_size = (w, h);
        self.png = ready.png;
        self.last_mode = ready.meta.mode();
        self.meta = Some(ready.meta);
        self.error = None;
        self.status = Some("pronto".into());
    }

    fn save_png_dialog(&mut self) {
        if self.png.is_empty() {
            return;
        }
        let default_name = match self.meta.as_ref() {
            Some(PreviewMeta::Board3d(meta)) => {
                format!("placa-previa-3d-{}.png", meta.side.name())
            }
            _ => format!("placa-previa-{}.png", self.side.name()),
        };
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG", &["png"])
            .set_file_name(default_name)
            .save_file()
        {
            match std::fs::write(&path, &self.png) {
                Ok(()) => {
                    self.status = Some(format!("PNG salvo em {}", path.display()));
                    self.error = None;
                }
                Err(err) => {
                    self.status = None;
                    self.error = Some(format!("não consegui salvar o PNG: {err}"));
                }
            }
        }
    }

    /// Desenha o modal e processa o resultado do worker. Deve ser chamado a
    /// cada quadro enquanto a janela estiver aberta (para o poll do canal).
    pub(crate) fn ui(&mut self, ctx: &egui::Context, p: Palette, board_text: &str) {
        self.poll(ctx);
        if !self.open {
            return;
        }
        if !self.rendering
            && self.texture.is_none()
            && self.receiver.is_none()
            && self.error.is_none()
            && !board_text.trim().is_empty()
        {
            self.start_render(board_text.to_string());
        }

        let screen = ctx.content_rect();
        let win_w = (screen.width() * 0.78).clamp(520.0, 1180.0);
        let win_h = (screen.height() * 0.84).clamp(380.0, 860.0);
        let texture = self.texture.clone();
        let mut close = false;
        let mut rerender = false;
        let mut reset_view = false;
        let mut save_png = false;
        let mut fab_clicked = false;

        egui::Window::new("pré-visualização da placa")
            .id(egui::Id::unique("pcb-preview"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size([win_w, win_h])
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("pré-visualização da placa")
                            .font(kit::medium(14.0))
                            .color(p.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::quiet(ui, None, "fechar", p).clicked() {
                            close = true;
                        }
                        hint(ui, "esc", "fechar", p);
                    });
                });
                let subtitle = match self.mode {
                    PreviewMode::Board2d => {
                        "2D · render próprio techne_render · GPU Kelvin com fallback CPU"
                    }
                    PreviewMode::Render3d => {
                        "3D · raytracing Kelvin (techne_eda_3d) · worker em CPU · pode demorar em debug"
                    }
                };
                ui.label(
                    egui::RichText::new(subtitle)
                        .size(9.5)
                        .color(p.muted),
                );
                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    if kit::chip(
                        ui,
                        Some(icons::IMAGE),
                        "2D",
                        self.mode == PreviewMode::Board2d,
                        p,
                    )
                    .on_hover_text("prévia 2D: GPU Kelvin com fallback CPU")
                    .clicked()
                        && self.mode != PreviewMode::Board2d
                    {
                        self.set_mode(PreviewMode::Board2d);
                        rerender = true;
                        reset_view = true;
                    }
                    if kit::chip(
                        ui,
                        Some(icons::SHAPES),
                        "3D",
                        self.mode == PreviewMode::Render3d,
                        p,
                    )
                    .on_hover_text("prévia 3D: raytracing Kelvin em worker (CPU)")
                    .clicked()
                        && self.mode != PreviewMode::Render3d
                    {
                        self.set_mode(PreviewMode::Render3d);
                        rerender = true;
                        reset_view = true;
                    }
                    ui.separator();
                    match self.mode {
                        PreviewMode::Board2d => {
                            if kit::chip(
                                ui,
                                Some(icons::LAYERS),
                                "Frente",
                                self.side == RenderSide::Front,
                                p,
                            )
                            .clicked()
                                && self.side != RenderSide::Front
                            {
                                self.side = RenderSide::Front;
                                rerender = true;
                                reset_view = true;
                            }
                            if kit::chip(
                                ui,
                                Some(icons::LAYERS),
                                "Verso",
                                self.side == RenderSide::Back,
                                p,
                            )
                            .clicked()
                                && self.side != RenderSide::Back
                            {
                                self.side = RenderSide::Back;
                                rerender = true;
                                reset_view = true;
                            }
                            ui.separator();
                            if kit::chip(
                                ui,
                                Some(icons::PALETTE),
                                "KiCad",
                                self.palette == RenderPalette::Kicad,
                                p,
                            )
                            .clicked()
                                && self.palette != RenderPalette::Kicad
                            {
                                self.palette = RenderPalette::Kicad;
                                rerender = true;
                                reset_view = true;
                            }
                            if kit::chip(
                                ui,
                                Some(icons::PALETTE),
                                "Kelvin",
                                self.palette == RenderPalette::Kelvin,
                                p,
                            )
                            .clicked()
                                && self.palette != RenderPalette::Kelvin
                            {
                                self.palette = RenderPalette::Kelvin;
                                rerender = true;
                                reset_view = true;
                            }
                        }
                        PreviewMode::Render3d => {
                            if kit::chip(
                                ui,
                                Some(icons::LAYERS),
                                "Frente",
                                self.side_3d == Board3dSide::Top,
                                p,
                            )
                            .on_hover_text("lado superior (top)")
                            .clicked()
                                && self.side_3d != Board3dSide::Top
                            {
                                self.side_3d = Board3dSide::Top;
                                rerender = true;
                                reset_view = true;
                            }
                            if kit::chip(
                                ui,
                                Some(icons::LAYERS),
                                "Verso",
                                self.side_3d == Board3dSide::Bottom,
                                p,
                            )
                            .on_hover_text("lado inferior (bottom)")
                            .clicked()
                                && self.side_3d != Board3dSide::Bottom
                            {
                                self.side_3d = Board3dSide::Bottom;
                                rerender = true;
                                reset_view = true;
                            }
                            ui.separator();
                            if kit::chip(
                                ui,
                                Some(icons::ZAP),
                                "Básica",
                                self.quality_3d == Board3dQuality::Basic,
                                p,
                            )
                            .on_hover_text("raytracing basic (mais rápido)")
                            .clicked()
                                && self.quality_3d != Board3dQuality::Basic
                            {
                                self.quality_3d = Board3dQuality::Basic;
                                rerender = true;
                                reset_view = true;
                            }
                            if kit::chip(
                                ui,
                                Some(icons::SPARKLES),
                                "Alta",
                                self.quality_3d == Board3dQuality::High,
                                p,
                            )
                            .on_hover_text("raytracing high (bem mais lento em debug)")
                            .clicked()
                                && self.quality_3d != Board3dQuality::High
                            {
                                self.quality_3d = Board3dQuality::High;
                                rerender = true;
                                reset_view = true;
                            }
                        }
                    }
                    ui.separator();
                    if kit::button(ui, Some(icons::REFRESH_CW), "atualizar", p)
                        .on_hover_text("re-renderiza o estado atual da placa")
                        .clicked()
                    {
                        rerender = true;
                    }
                    let can_adjust = texture.is_some() && !self.rendering;
                    ui.add_enabled_ui(can_adjust, |ui| {
                        if kit::button(ui, Some(icons::CROP), "ajustar", p)
                            .on_hover_text(
                                "redefine o zoom e o enquadramento (duplo clique na imagem)",
                            )
                            .clicked()
                        {
                            reset_view = true;
                        }
                    });
                    let meta_matches_mode =
                        self.meta.as_ref().is_some_and(|m| m.mode() == self.mode);
                    let can_save =
                        !self.png.is_empty() && !self.rendering && meta_matches_mode;
                    ui.add_enabled_ui(can_save, |ui| {
                        if kit::button(ui, Some(icons::DOWNLOAD), "salvar PNG…", p).clicked() {
                            save_png = true;
                        }
                    });
                    let can_fab = !board_text.trim().is_empty() && !self.fabricating;
                    ui.add_enabled_ui(can_fab, |ui| {
                        if kit::button(ui, Some(icons::ARCHIVE), "fabricar ZIP…", p)
                            .on_hover_text(
                                "exporta Gerber X2, furos, posição, BOM, CPL, SVG e manifesto num ZIP (techne_eda_fab)",
                            )
                            .clicked()
                        {
                            fab_clicked = true;
                        }
                    });
                });
                ui.add_space(4.0);
                kit::hairline(ui, p);
                ui.add_space(4.0);

                if self.rendering {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new(
                                self.status.as_deref().unwrap_or("renderizando…"),
                            )
                            .size(10.0)
                            .color(p.muted),
                        );
                    });
                } else if let Some(err) = &self.error {
                    ui.label(
                        egui::RichText::new(format!("não foi possível renderizar: {err}"))
                            .size(10.0)
                            .color(p.error),
                    );
                } else if let Some(meta) = &self.meta {
                    ui.label(
                        egui::RichText::new(meta.summary())
                            .size(9.5)
                            .color(p.muted),
                    );
                    if let Some(warning) = meta.warnings().first() {
                        ui.label(
                            egui::RichText::new(format!("aviso: {warning}"))
                                .size(9.0)
                                .color(p.muted),
                        );
                    }
                    if let Some(msg) = self.status.as_deref().filter(|s| *s != "pronto") {
                        ui.label(egui::RichText::new(msg).size(9.5).color(p.muted));
                    }
                } else {
                    ui.label(
                        egui::RichText::new("aguardando a primeira renderização…")
                            .size(10.0)
                            .color(p.faint),
                    );
                }
                if self.fabricating {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new(
                                self.fab_status
                                    .as_deref()
                                    .unwrap_or("gerando pacote de fabricação…"),
                            )
                            .size(9.5)
                            .color(p.muted),
                        );
                    });
                } else if let Some(err) = &self.fab_error {
                    ui.label(egui::RichText::new(err).size(9.5).color(p.error));
                } else if let Some(msg) = &self.fab_status {
                    ui.label(egui::RichText::new(msg).size(9.5).color(p.muted));
                }
                ui.add_space(6.0);

                let avail = ui.available_size();
                let avail = egui::vec2(
                    avail.x.max(160.0),
                    if avail.y.is_finite() {
                        avail.y.max(120.0)
                    } else {
                        win_h * 0.6
                    },
                );
                if let Some(tex) = &texture {
                    let (iw, ih) = (
                        self.image_size.0.max(1) as f32,
                        self.image_size.1.max(1) as f32,
                    );
                    let scale = (avail.x / iw).min(avail.y / ih).max(0.01);
                    let size = egui::vec2((iw * scale).max(1.0), (ih * scale).max(1.0));
                    let mut zoom = self.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
                    let mut pan = self.pan;
                    let uv_size = 1.0 / zoom;
                    let max_pan = ((1.0 - uv_size) * 0.5).max(0.0);
                    pan.x = pan.x.clamp(-max_pan, max_pan);
                    pan.y = pan.y.clamp(-max_pan, max_pan);
                    let center = egui::pos2(0.5 + pan.x, 0.5 + pan.y);
                    let uv_half = uv_size * 0.5;
                    let uv = egui::Rect::from_min_max(
                        egui::pos2(center.x - uv_half, center.y - uv_half),
                        egui::pos2(center.x + uv_half, center.y + uv_half),
                    );
                    ui.allocate_ui_with_layout(
                        avail,
                        egui::Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            let response = ui.add(
                                egui::Image::from_texture(egui::load::SizedTexture::new(
                                    tex.id(),
                                    size,
                                ))
                                .uv(uv)
                                .fit_to_exact_size(size)
                                .sense(egui::Sense::click_and_drag())
                                .bg_fill(p.bg_secondary)
                                .corner_radius(6.0),
                            );
                            if response.double_clicked() {
                                zoom = 1.0;
                                pan = egui::Vec2::ZERO;
                            } else {
                                if response.dragged() {
                                    let drag = response.drag_delta();
                                    if drag != egui::Vec2::ZERO {
                                        let uv_scale = 1.0 / zoom;
                                        let w = response.rect.width().max(1.0);
                                        let h = response.rect.height().max(1.0);
                                        pan.x -= drag.x / w * uv_scale;
                                        pan.y -= drag.y / h * uv_scale;
                                        let max_pan = ((1.0 - uv_scale) * 0.5).max(0.0);
                                        pan.x = pan.x.clamp(-max_pan, max_pan);
                                        pan.y = pan.y.clamp(-max_pan, max_pan);
                                    }
                                }
                                if response.hovered() {
                                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                                    let pinch = ui.input(|i| i.zoom_delta());
                                    let factor = if (pinch - 1.0).abs() > 1e-4 {
                                        pinch
                                    } else if scroll.abs() > 0.01 {
                                        (scroll * 0.0018).exp()
                                    } else {
                                        1.0
                                    };
                                    if (factor - 1.0).abs() > 1e-4 {
                                        let new_zoom =
                                            (zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
                                        if (new_zoom - zoom).abs() > 1e-5 {
                                            if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                                                let w = response.rect.width().max(1.0);
                                                let h = response.rect.height().max(1.0);
                                                let rel = egui::vec2(
                                                    (pos.x - response.rect.center().x) / w,
                                                    (pos.y - response.rect.center().y) / h,
                                                );
                                                let old_uv = 1.0 / zoom;
                                                let new_uv = 1.0 / new_zoom;
                                                let cursor_uv = egui::vec2(0.5 + pan.x, 0.5 + pan.y)
                                                    + rel * old_uv;
                                                let new_center = cursor_uv - rel * new_uv;
                                                let max_pan = ((1.0 - new_uv) * 0.5).max(0.0);
                                                pan = egui::vec2(
                                                    (new_center.x - 0.5)
                                                        .clamp(-max_pan, max_pan),
                                                    (new_center.y - 0.5)
                                                        .clamp(-max_pan, max_pan),
                                                );
                                            }
                                            zoom = new_zoom;
                                        }
                                    }
                                }
                            }
                            let _ = response.on_hover_text(
                                "roda: zoom · arrastar: mover · duplo clique: ajustar",
                            );
                        },
                    );
                    self.zoom = zoom;
                    self.pan = pan;
                } else {
                    ui.allocate_ui_with_layout(
                        avail,
                        egui::Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            ui.vertical_centered(|ui| {
                                if self.rendering {
                                    ui.spinner();
                                    ui.label(
                                        egui::RichText::new("renderizando…")
                                            .size(11.0)
                                            .color(p.muted),
                                    );
                                } else if let Some(err) = &self.error {
                                    ui.label(
                                        egui::RichText::new("sem imagem")
                                            .size(11.0)
                                            .color(p.muted),
                                    );
                                    ui.label(egui::RichText::new(err).size(10.0).color(p.error));
                                } else {
                                    ui.label(
                                        egui::RichText::new("sem pré-visualização ainda")
                                            .size(10.5)
                                            .color(p.faint),
                                    );
                                }
                            });
                        },
                    );
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
            });

        if rerender {
            if board_text.trim().is_empty() {
                self.status = None;
                self.error = Some("a placa atual está vazia — nada para renderizar.".into());
            } else {
                self.start_render(board_text.to_string());
            }
        }
        if reset_view {
            self.reset_view();
        }
        if save_png {
            self.save_png_dialog();
        }
        if fab_clicked {
            self.pick_fab_zip_and_start(board_text);
        }
        if close {
            self.close();
        }
    }
}

/// Renderiza e decodifica em 2D sem UI (usado pelo worker e por testes).
pub(crate) fn render_preview_blocking(
    pcb_text: &str,
    cfg: &RenderConfig,
) -> Result<PreviewReady, String> {
    let mut renderer = PcbRenderer::new().map_err(|e| e.to_string())?;
    let out = renderer
        .render_pcb_bytes(pcb_text.as_bytes(), "techne-pcb.kicad_pcb", cfg)
        .map_err(|e| e.to_string())?;
    let rgba = decode_png_rgba(&out.png).map_err(|e| e.to_string())?;
    Ok(PreviewReady {
        png: out.png,
        rgba,
        meta: PreviewMeta::Board2d(out.meta),
    })
}

/// Renderiza em 3D (raytracing Kelvin) e decodifica sem UI.
pub(crate) fn render_preview_3d_blocking(
    pcb_text: &str,
    opts: &Board3dOptions,
) -> Result<PreviewReady, String> {
    let out = techne_eda_3d::render_pcb_bytes_3d(pcb_text.as_bytes(), "techne-pcb.kicad_pcb", opts)
        .map_err(|e| e.to_string())?;
    let rgba = decode_png_rgba(&out.png).map_err(|e| e.to_string())?;
    Ok(PreviewReady {
        png: out.png,
        rgba,
        meta: PreviewMeta::Board3d(out.meta),
    })
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Result<Self, String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("{prefix}-{}-{nanos}-{seq}", std::process::id()));
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("não consegui criar o temporário {}: {e}", dir.display()))?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Exporta o pacote de fabricação sem UI (usado pelo worker e por testes).
///
/// A placa é gravada num diretório temporário próprio (limpo por RAII,
/// inclusive em erro) e o ZIP escolhido é escrito fora dele.
pub(crate) fn export_fab_blocking(pcb_text: &str, zip_path: &Path) -> Result<FabDone, String> {
    let temp = TempDirGuard::new("techne-fab-ui")?;
    let pcb_path = temp.path().join("placa.kicad_pcb");
    let out_dir = temp.path().join("out");
    std::fs::write(&pcb_path, pcb_text.as_bytes())
        .map_err(|e| format!("não consegui gravar a placa temporária: {e}"))?;
    let opts = FabOptions {
        zip_path: Some(zip_path.to_path_buf()),
        ..FabOptions::default()
    };
    let report =
        techne_eda_fab::export_pcb_fab(&pcb_path, &out_dir, &opts).map_err(|e| e.to_string())?;
    let bytes = std::fs::metadata(zip_path)
        .map_err(|e| {
            format!(
                "não encontrei o ZIP de fabricação em {}: {e}",
                zip_path.display()
            )
        })?
        .len();
    if bytes == 0 {
        return Err(format!(
            "o ZIP de fabricação ficou vazio em {}",
            zip_path.display()
        ));
    }
    Ok(FabDone {
        zip_path: zip_path.to_path_buf(),
        files: report.files.len(),
        bytes,
    })
}

fn sheet_frame(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg)
        .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
        .corner_radius(10.0)
        .inner_margin(14.0)
}

fn hint(ui: &mut egui::Ui, key: &str, label: &str, p: Palette) {
    let text = if key.is_empty() { label } else { key };
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_string(), egui::FontId::monospace(8.5), p.muted);
    let w = (galley.size().x + 8.0).max(16.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 15.0), egui::Sense::hover());
    ui.painter().rect(
        rect,
        3.0,
        p.bg_secondary,
        egui::Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, p.muted);
    if !key.is_empty() {
        ui.label(egui::RichText::new(label).size(9.0).color(p.muted));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn placa_de_teste() -> String {
        let pcb = techne_core::eda::Pcb::new("teste", 60.0, 40.0);
        techne_core::eda::kicad::export_pcb(&pcb)
    }

    fn cfg_teste() -> RenderConfig {
        RenderConfig {
            width: 320,
            height: 200,
            palette: RenderPalette::Kicad,
            side: Some(RenderSide::Front),
            backend: RenderBackend::Auto,
            ..RenderConfig::default()
        }
    }

    #[test]
    fn render_preview_blocking_gera_png_rgba_e_meta() {
        let text = placa_de_teste();
        let ready = render_preview_blocking(&text, &cfg_teste()).expect("render da placa");
        assert!(
            ready.png.len() > 100,
            "PNG muito pequeno: {}",
            ready.png.len()
        );
        assert_eq!(&ready.png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!((ready.rgba.width, ready.rgba.height), (320, 200));
        assert_eq!(ready.rgba.pixels.len(), 320 * 200 * 4);
        let PreviewMeta::Board2d(meta) = &ready.meta else {
            panic!("esperava metadados 2D");
        };
        assert_eq!((meta.width, meta.height), (320, 200));
        assert!(!meta.backend.is_empty(), "backend preenchido");
        assert_eq!(meta.png_bytes, ready.png.len());
        assert!(!meta.png_sha256.is_empty());
        assert!(meta.primitives > 0, "primitivas preenchidas");
    }

    #[test]
    fn open_with_renderiza_em_thread_e_fecha_limpo() {
        let text = placa_de_teste();
        let mut state = PcbPreviewState::default();
        assert!(!state.is_open());
        assert_eq!(state.side, RenderSide::Front);
        assert_eq!(state.palette, RenderPalette::Kicad);
        assert_eq!(state.width, DEFAULT_WIDTH);
        assert_eq!(state.height, DEFAULT_HEIGHT);

        state.open_with(&text, 320, 200);
        assert!(state.is_open());
        assert!(state.rendering);
        assert!(state.receiver.is_some());
        let msg = state
            .receiver
            .as_ref()
            .expect("canal do worker")
            .recv_timeout(Duration::from_secs(180))
            .expect("resposta do worker");
        assert_eq!(msg.generation, state.generation);
        let ready = msg.result.expect("render assíncrono");
        assert_eq!((ready.rgba.width, ready.rgba.height), (320, 200));
        let PreviewMeta::Board2d(meta) = &ready.meta else {
            panic!("esperava metadados 2D");
        };
        assert!(!meta.backend.is_empty());

        state.side = RenderSide::Back;
        state.palette = RenderPalette::Kelvin;
        let cfg = state.config();
        assert_eq!(cfg.side, Some(RenderSide::Back));
        assert_eq!(cfg.palette, RenderPalette::Kelvin);
        assert_eq!(cfg.backend, RenderBackend::Auto);

        state.close();
        assert!(!state.is_open());
        assert!(state.receiver.is_none());
        assert!(!state.rendering);
        assert!(state.texture.is_none());
        assert!(state.png.is_empty());
        assert!(state.meta.is_none());
    }

    #[test]
    fn texto_invalido_e_placa_vazia_viram_erro_legivel() {
        let err = render_preview_blocking("isto não é um kicad_pcb", &cfg_teste())
            .err()
            .expect("texto inválido deve falhar");
        assert!(!err.is_empty());

        let mut state = PcbPreviewState::default();
        state.open_with("isto não é um kicad_pcb", 320, 200);
        assert!(state.is_open());
        let msg = state
            .receiver
            .as_ref()
            .expect("canal do worker")
            .recv_timeout(Duration::from_secs(30))
            .expect("resposta do worker");
        let err = msg.result.err().expect("texto inválido deve falhar");
        assert!(!err.is_empty());

        let mut vazio = PcbPreviewState::default();
        vazio.open_with("   ", 320, 200);
        assert!(vazio.is_open());
        assert!(!vazio.rendering);
        assert!(vazio.receiver.is_none());
        assert!(vazio.error.is_some());
    }

    #[test]
    fn modo_3d_worker_gera_png_e_transicoes_fecham_limpo() {
        let text = placa_de_teste();
        let mut state = PcbPreviewState::default();
        state.size_3d = (160, 120);
        state.open_with("   ", 320, 200);
        assert!(state.is_open());
        assert_eq!(state.mode, PreviewMode::Board2d);
        assert_eq!(state.last_mode, PreviewMode::Board2d);
        assert_eq!((state.width, state.height), (320, 200));
        assert!(!state.rendering);
        assert!(state.receiver.is_none());

        state.zoom = 2.0;
        state.pan = egui::vec2(0.1, -0.05);
        state.set_mode(PreviewMode::Render3d);
        assert_eq!(state.mode, PreviewMode::Render3d);
        assert_eq!((state.width, state.height), (160, 120));
        assert_eq!(state.zoom, 1.0);
        assert_eq!(state.pan, egui::Vec2::ZERO);
        let opts = state.config_3d();
        assert_eq!((opts.width, opts.height), (160, 120));
        assert_eq!(opts.side, Board3dSide::Top);
        assert_eq!(opts.quality, Board3dQuality::Basic);
        assert_eq!(state.config().width, 320);

        state.start_render(text.clone());
        assert_eq!(state.last_mode, PreviewMode::Render3d);
        assert!(state.rendering);
        assert!(state.receiver.is_some());
        let msg = state
            .receiver
            .as_ref()
            .expect("canal do worker 3D")
            .recv_timeout(Duration::from_secs(180))
            .expect("resposta do worker 3D");
        assert_eq!(msg.generation, state.generation);
        let ready = msg.result.expect("render 3D assíncrono");
        assert!(ready.png.len() > 100);
        assert_eq!(&ready.png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!((ready.rgba.width, ready.rgba.height), (160, 120));
        assert_eq!(ready.rgba.pixels.len(), 160 * 120 * 4);
        let PreviewMeta::Board3d(meta) = &ready.meta else {
            panic!("esperava metadados 3D");
        };
        assert_eq!(meta.backend, "kelvin-raytrace-3d");
        assert_eq!(meta.backend, techne_eda_3d::BACKEND);
        assert_eq!((meta.width, meta.height), (160, 120));
        assert_eq!(meta.side, Board3dSide::Top);
        assert_eq!(meta.quality, Board3dQuality::Basic);
        assert_eq!(meta.png_bytes, ready.png.len());
        assert!(!meta.png_sha256.is_empty());
        assert!(!meta.notes.is_empty(), "notas do render 3D preenchidas");

        state.set_mode(PreviewMode::Board2d);
        assert_eq!(state.mode, PreviewMode::Board2d);
        assert_eq!((state.width, state.height), (320, 200));
        assert_eq!(state.config().width, 320);

        state.zoom = 3.0;
        state.pan = egui::vec2(0.2, 0.2);
        state.fabricating = true;
        state.fab_status = Some("gerando pacote de fabricação…".into());
        state.close();
        assert!(!state.is_open());
        assert!(state.receiver.is_none());
        assert!(!state.rendering);
        assert_eq!(state.mode, PreviewMode::Board2d);
        assert_eq!(state.last_mode, PreviewMode::Board2d);
        assert_eq!((state.width, state.height), (320, 200));
        assert!(state.texture.is_none());
        assert_eq!(state.image_size, (0, 0));
        assert!(state.png.is_empty());
        assert!(state.meta.is_none());
        assert!(!state.fabricating);
        assert!(state.fab_receiver.is_none());
        assert!(state.fab_status.is_none());
        assert!(state.fab_error.is_none());
        assert_eq!(state.zoom, 1.0);
        assert_eq!(state.pan, egui::Vec2::ZERO);
    }

    #[test]
    fn fabricacao_blocking_gera_zip_nao_vazio_e_resumo() {
        let text = placa_de_teste();
        let dir = tempfile::tempdir().expect("tempdir");
        let zip_path = dir.path().join("saida-fab.zip");
        let done = export_fab_blocking(&text, &zip_path).expect("exportação de fabricação");
        assert_eq!(done.zip_path, zip_path);
        assert!(
            done.files >= 6,
            "esperava gerbers/drill/pos/bom/cpl/svg, veio {}",
            done.files
        );
        assert!(done.bytes > 0, "ZIP vazio");
        let bytes = std::fs::read(&zip_path).expect("ler ZIP");
        assert_eq!(bytes.len() as u64, done.bytes);
        assert!(!bytes.is_empty());
        assert!(bytes.starts_with(b"PK"), "ZIP sem assinatura PK");

        let bad_zip = dir.path().join("ruim.zip");
        let err = export_fab_blocking("isto não é um kicad_pcb", &bad_zip)
            .err()
            .expect("texto inválido deve falhar");
        assert!(!err.is_empty());
        assert!(!bad_zip.exists(), "não deve gravar ZIP em erro");
    }

    #[test]
    fn fabricacao_worker_por_canal_atualiza_status_e_fechar_limpa() {
        use std::time::Instant;

        let text = placa_de_teste();
        let dir = tempfile::tempdir().expect("tempdir");
        let zip_path = dir.path().join("worker-fab.zip");
        let mut state = PcbPreviewState::default();
        state.start_fab(text, zip_path.clone());
        assert!(state.fabricating);
        assert!(state.fab_receiver.is_some());
        let deadline = Instant::now() + Duration::from_secs(60);
        while state.fabricating && Instant::now() < deadline {
            state.poll_fab();
            if state.fabricating {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        assert!(!state.fabricating, "worker de fabricação não terminou");
        assert!(state.fab_error.is_none(), "{:?}", state.fab_error);
        let status = state.fab_status.as_deref().unwrap_or("");
        assert!(
            status.contains("ZIP de fabricação salvo em"),
            "status inesperado: {status:?}"
        );
        assert!(state.fab_receiver.is_none());
        assert!(zip_path.is_file());
        assert!(std::fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(0) > 0);

        state.close();
        assert!(state.fab_status.is_none());
        assert!(!state.fabricating);
    }

    #[test]
    fn abrir_com_nome_guarda_nome_da_placa() {
        let mut state = PcbPreviewState::default();
        state.open_with_named("   ", 320, 200, "Minha Placa");
        assert_eq!(state.board_name, "Minha Placa");
        state.close();
        assert_eq!(state.mode, PreviewMode::Board2d);
    }
}
