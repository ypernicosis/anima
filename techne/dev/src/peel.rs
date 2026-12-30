//! Aba **peel** do workspace Jogo 3D (Engine do dev studio).
//!
//! A ferramenta tira texturas de fotos e assenta no modelo:
//! 1. abre a foto e arrasta os quatro cantos sobre a superfície;
//! 2. o quadrilátero é retificado por homografia, com a proporção real
//!    estimada pela perspectiva (`techne_core::peel`);
//! 3. **stitch** procura o período do padrão e mistura a emenda para a
//!    textura repetir sem corte;
//! 4. **relevo** deriva normal (OpenGL), rugosidade, oclusão e altura do
//!    brilho;
//! 5. os PNGs vão para `assets/texturas/` e o `.tmat` do nó escolhido passa
//!    a apontar para eles (a prévia 3D já mostra a textura no modelo).

use techne_gui::icons;
use techne_gui::kit;
use techne_gui::chrome;
use techne_gui::theme::Palette;
use eframe::egui::{self, Color32, RichText, Sense, Stroke};
use std::path::{Path, PathBuf};
use techne_core::peel::{self, Bitmap, ReliefMaps};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PeelView {
    #[default]
    Foto,
    Textura,
    Telha,
}

impl PeelView {
    pub fn index(self) -> usize {
        match self {
            PeelView::Foto => 0,
            PeelView::Textura => 1,
            PeelView::Telha => 2,
        }
    }

    pub fn from_index(i: usize) -> PeelView {
        match i {
            1 => PeelView::Textura,
            2 => PeelView::Telha,
            _ => PeelView::Foto,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MapKind {
    #[default]
    Cor,
    Normal,
    Roughness,
    Ao,
    Height,
}

impl MapKind {
    pub fn label(self) -> &'static str {
        match self {
            MapKind::Cor => "cor",
            MapKind::Normal => "normal",
            MapKind::Roughness => "rugos.",
            MapKind::Ao => "oclusão",
            MapKind::Height => "altura",
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            MapKind::Cor => "",
            MapKind::Normal => "_normal",
            MapKind::Roughness => "_roughness",
            MapKind::Ao => "_ao",
            MapKind::Height => "_height",
        }
    }
}

pub struct PeelPhoto {
    pub path: PathBuf,
    pub name: String,
    pub bitmap: Bitmap,
    pub tex: egui::TextureHandle,
}

pub struct PeelResult {
    pub albedo: Bitmap,
    pub maps: Option<ReliefMaps>,
    pub stitched: bool,
    pub overlap: (usize, usize),
}

/// Caminhos relativos à raiz do projeto das texturas gravadas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextureSet {
    pub albedo: String,
    pub normal: Option<String>,
    pub roughness: Option<String>,
    pub ao: Option<String>,
    pub height: Option<String>,
}

/// O que a aba pede ao workspace depois de gravar os PNGs.
#[derive(Clone, Debug)]
pub enum PeelAction {
    Apply {
        target: Option<String>,
        material_rel: String,
        textures: TextureSet,
        name: String,
    },
}

/// Nó que pode receber a textura (id, nome, material atual).
pub struct PeelCtx<'a> {
    pub project_dir: &'a Path,
    pub assets_dir: &'a str,
    pub targets: &'a [(String, String, Option<String>)],
    pub selected: Option<&'a str>,
}

pub fn default_quad() -> [[f32; 2]; 4] {
    [[0.12, 0.12], [0.88, 0.12], [0.88, 0.88], [0.12, 0.88]]
}

pub fn slug_texture(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in name.trim().chars() {
        let mapped = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            other => other.to_ascii_lowercase(),
        };
        if mapped.is_ascii_alphanumeric() {
            out.push(mapped);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "textura".into()
    } else {
        out
    }
}

pub struct Peel {
    pub photo: Option<PeelPhoto>,
    /// Cantos normalizados na foto: TL, TR, BR, BL.
    pub quad: [[f32; 2]; 4],
    drag: Option<usize>,
    pub view: PeelView,
    pub real_proportions: bool,
    pub max_side: usize,
    pub stitch: bool,
    pub relief: bool,
    pub relief_strength: f32,
    pub map_view: MapKind,
    pub result: Option<PeelResult>,
    dirty: bool,
    pub status: String,
    /// Nome-base dos arquivos e do material novo.
    pub texture_name: String,
    /// Caminho relativo do `.tmat` de destino.
    pub material_path: String,
    auto_material: String,
    pub target: Option<String>,
    tex_rev: u64,
    result_tex: Option<egui::TextureHandle>,
    result_tex_key: Option<(u64, MapKind)>,
}

impl Default for Peel {
    fn default() -> Self {
        Peel {
            photo: None,
            quad: default_quad(),
            drag: None,
            view: PeelView::Foto,
            real_proportions: true,
            max_side: 768,
            stitch: true,
            relief: false,
            relief_strength: 0.55,
            map_view: MapKind::Cor,
            result: None,
            dirty: false,
            status: String::new(),
            texture_name: "textura".into(),
            material_path: String::new(),
            auto_material: String::new(),
            target: None,
            tex_rev: 0,
            result_tex: None,
            result_tex_key: None,
        }
    }
}

impl Peel {
    pub fn open_photo(&mut self, ctx: &egui::Context, path: PathBuf) -> Result<(), String> {
        let bitmap = Bitmap::load(&path)?;
        let color = egui::ColorImage::from_rgba_unmultiplied([bitmap.w, bitmap.h], &bitmap.rgba);
        let tex = ctx.load_texture("peel-photo", color, egui::TextureOptions::LINEAR);
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "foto".into());
        self.texture_name = slug_texture(&name);
        self.photo = Some(PeelPhoto {
            path,
            name,
            bitmap,
            tex,
        });
        self.quad = default_quad();
        self.drag = None;
        self.result = None;
        self.result_tex = None;
        self.result_tex_key = None;
        self.map_view = MapKind::Cor;
        self.view = PeelView::Foto;
        self.dirty = true;
        // Um material novo (se o alvo não tiver um) nasce com o nome da textura.
        self.material_path.clear();
        self.auto_material.clear();
        self.status.clear();
        Ok(())
    }

    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    fn sync_defaults(&mut self, ctx: &PeelCtx<'_>) {
        if self
            .target
            .as_deref()
            .is_none_or(|id| !ctx.targets.iter().any(|t| t.0 == id))
        {
            self.target = ctx
                .selected
                .and_then(|sel| ctx.targets.iter().find(|t| t.0 == sel))
                .map(|t| t.0.clone());
        }
        let target_mat = self
            .target
            .as_ref()
            .and_then(|id| ctx.targets.iter().find(|t| &t.0 == id))
            .and_then(|t| t.2.clone());
        let assets = ctx.assets_dir.trim().trim_end_matches('/');
        let assets = if assets.is_empty() { "assets" } else { assets };
        let desired = target_mat.unwrap_or_else(|| {
            format!(
                "{assets}/materiais/{}.tmat",
                slug_texture(&self.texture_name)
            )
        });
        if self.material_path.trim().is_empty() || self.material_path == self.auto_material {
            self.material_path = desired.clone();
        }
        self.auto_material = desired;
    }

    /// Refaz o corte, a costura e os mapas de relevo a partir do estado atual.
    pub fn extract(&mut self) {
        self.dirty = false;
        let Some(photo) = self.photo.as_ref() else {
            self.result = None;
            return;
        };
        let (pw, ph) = (photo.bitmap.w as f32, photo.bitmap.h as f32);
        let quad_px = self.quad.map(|q| [q[0] * pw, q[1] * ph]);
        let quad64 = quad_px.map(|p| [p[0] as f64, p[1] as f64]);
        let (ow, oh) = peel::proposed_size(
            photo.bitmap.w,
            photo.bitmap.h,
            quad64,
            self.max_side,
            self.real_proportions,
        );
        let cut = peel::warp_quad(&photo.bitmap, quad_px, ow, oh);
        match cut {
            Ok(cut) => {
                let (albedo, stitched, overlap) = if self.stitch {
                    let (img, info) = peel::stitch_seamless(&cut);
                    (img, true, (info.overlap_x, info.overlap_y))
                } else {
                    (cut, false, (0, 0))
                };
                let maps = if self.relief {
                    Some(peel::relief_maps(&albedo, self.relief_strength))
                } else {
                    None
                };
                let (w, h) = (albedo.w, albedo.h);
                self.status = if stitched {
                    format!("textura {w}×{h} · costura {}×{} px", overlap.0, overlap.1)
                } else {
                    format!("textura {w}×{h} · sem emenda")
                };
                self.result = Some(PeelResult {
                    albedo,
                    maps,
                    stitched,
                    overlap,
                });
                self.tex_rev = self.tex_rev.wrapping_add(1);
                self.result_tex = None;
                self.result_tex_key = None;
            }
            Err(e) => {
                self.status = format!("corte: {e}");
                self.result = None;
                self.result_tex = None;
                self.result_tex_key = None;
            }
        }
    }

    fn current_bitmap(&self) -> Option<&Bitmap> {
        let r = self.result.as_ref()?;
        let b = match self.map_view {
            MapKind::Cor => &r.albedo,
            MapKind::Normal => r.maps.as_ref().map(|m| &m.normal).unwrap_or(&r.albedo),
            MapKind::Roughness => r.maps.as_ref().map(|m| &m.roughness).unwrap_or(&r.albedo),
            MapKind::Ao => r.maps.as_ref().map(|m| &m.ao).unwrap_or(&r.albedo),
            MapKind::Height => r.maps.as_ref().map(|m| &m.height).unwrap_or(&r.albedo),
        };
        Some(b)
    }

    fn ensure_result_tex(&mut self, ctx: &egui::Context) {
        let key = (self.tex_rev, self.map_view);
        if self.result_tex.is_some() && self.result_tex_key == Some(key) {
            return;
        }
        let Some(bitmap) = self.current_bitmap() else {
            self.result_tex = None;
            self.result_tex_key = None;
            return;
        };
        let img = egui::ColorImage::from_rgba_unmultiplied([bitmap.w, bitmap.h], &bitmap.rgba);
        self.result_tex = Some(ctx.load_texture("peel-result", img, egui::TextureOptions::LINEAR));
        self.result_tex_key = Some(key);
    }

    /// Grava o mapa principal e, quando há relevo, os quatro mapas ao lado.
    pub fn export_pngs(&self, dir: &Path, stem: &str) -> Result<Vec<PathBuf>, String> {
        let result = self
            .result
            .as_ref()
            .ok_or_else(|| "extraia a textura primeiro".to_string())?;
        let mut out = Vec::new();
        let main = dir.join(format!("{stem}.png"));
        result.albedo.save_png(&main)?;
        out.push(main);
        if let Some(maps) = &result.maps {
            for (kind, bitmap) in [
                (MapKind::Normal, &maps.normal),
                (MapKind::Roughness, &maps.roughness),
                (MapKind::Ao, &maps.ao),
                (MapKind::Height, &maps.height),
            ] {
                let p = dir.join(format!("{stem}{}.png", kind.suffix()));
                bitmap.save_png(&p)?;
                out.push(p);
            }
        }
        Ok(out)
    }

    /// Grava as texturas dentro do projeto (`<assets>/texturas/`) e devolve
    /// os caminhos relativos que o `.tmat` deve referenciar.
    pub fn write_project_textures(
        &self,
        project_dir: &Path,
        assets_dir: &str,
        stem: &str,
    ) -> Result<TextureSet, String> {
        let assets_rel =
            motor::project::safe_relative(assets_dir).unwrap_or_else(|| PathBuf::from("assets"));
        let dir = project_dir.join(&assets_rel).join("texturas");
        self.export_pngs(&dir, stem)?;
        let prefix = assets_rel.to_string_lossy().replace('\\', "/");
        let rel = |suffix: &str| format!("{prefix}/texturas/{stem}{suffix}.png");
        let has_maps = self.result.as_ref().is_some_and(|r| r.maps.is_some());
        Ok(TextureSet {
            albedo: rel(""),
            normal: has_maps.then(|| rel("_normal")),
            roughness: has_maps.then(|| rel("_roughness")),
            ao: has_maps.then(|| rel("_ao")),
            height: has_maps.then(|| rel("_height")),
        })
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &PeelCtx<'_>, p: Palette) -> Option<PeelAction> {
        let mut action = None;
        self.sync_defaults(ctx);

        // Foto arrastada para a janela (substitui a atual).
        let dropped: Option<PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .find(|f| !f.path().as_os_str().is_empty())
                .map(|f| f.path().to_path_buf())
        });
        if let Some(path) = dropped {
            if let Err(e) = self.open_photo(ui.ctx(), path) {
                self.status = e;
            }
        }

        // Atalhos 1/2/3 trocam a vista quando nenhum campo tem foco.
        if !ui.ctx().egui_wants_keyboard_input() {
            let mut switch = None;
            ui.ctx().input_mut(|i| {
                for (key, idx) in [
                    (egui::Key::Num1, 0),
                    (egui::Key::Num2, 1),
                    (egui::Key::Num3, 2),
                ] {
                    if i.consume_key(egui::Modifiers::NONE, key) {
                        switch = Some(idx);
                    }
                }
            });
            if let Some(i) = switch {
                self.view = PeelView::from_index(i);
            }
        }

        self.top_bar(ui, p);
        kit::hairline(ui, p);

        if self.dirty {
            self.extract();
        }

        let full = fill_rect(ui);
        let side_w = 304.0;
        if full.width() > side_w + 80.0 {
            let side =
                egui::Rect::from_min_max(egui::pos2(full.max.x - side_w, full.min.y), full.max);
            let stage =
                egui::Rect::from_min_max(full.min, egui::pos2(side.min.x - 1.0, full.max.y));
            ui.painter()
                .vline(side.min.x, full.y_range(), Stroke::new(1.0_f32, p.border));
            ui.scope_builder(egui::UiBuilder::new().max_rect(stage), |ui| {
                self.stage_ui(ui, p);
            });
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(side.shrink2(egui::vec2(10.0, 6.0))),
                |ui| {
                    action = self.side_ui(ui, ctx, p);
                },
            );
        } else {
            ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("peel-narrow")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        action = self.side_ui(ui, ctx, p);
                    });
            });
        }
        if self.dirty {
            ui.ctx().request_repaint();
        }
        action
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, p: Palette) {
        let mut open = false;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            if kit::quiet(ui, Some(icons::IMAGE), "abrir foto…", p).clicked() {
                open = true;
            }
            if let Some(photo) = &self.photo {
                ui.label(
                    RichText::new(format!(
                        "{} · {}×{}",
                        photo.name, photo.bitmap.w, photo.bitmap.h
                    ))
                    .monospace()
                    .size(9.5)
                    .color(p.muted),
                )
                .on_hover_text(photo.path.display().to_string());
            } else {
                ui.label(
                    RichText::new("arraste uma foto para cá ou abra pelo botão")
                        .size(9.5)
                        .color(p.faint),
                );
            }
            if let Some(r) = &self.result {
                ui.label(
                    RichText::new(format!("→ {}×{}", r.albedo.w, r.albedo.h))
                        .monospace()
                        .size(9.5)
                        .color(p.faint),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                let items = [("", "foto"), ("", "textura"), ("", "telha")];
                if let Some(i) = kit::segmented(ui, &items, self.view.index(), p) {
                    self.view = PeelView::from_index(i);
                }
                if !self.status.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(&self.status).size(9.5).color(p.faint));
                }
            });
        });
        if open {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Abrir foto para extrair textura")
                .add_filter("fotos", &["png", "jpg", "jpeg", "webp", "gif"])
                .pick_file()
            {
                if let Err(e) = self.open_photo(ui.ctx(), path) {
                    self.status = e;
                }
            }
        }
    }

    fn stage_ui(&mut self, ui: &mut egui::Ui, p: Palette) {
        let rect = ui.available_rect_before_wrap();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(0x10, 0x11, 0x14));
        let resp = ui.interact(
            rect,
            egui::Id::unique("peel-stage"),
            Sense::click_and_drag(),
        );

        match self.view {
            PeelView::Foto => {
                let Some(photo) = self.photo.as_ref() else {
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "abra uma foto de uma parede, piso, tijolo, tecido…",
                        egui::FontId::proportional(12.0),
                        p.faint,
                    );
                    painter.text(
                        rect.center() + egui::vec2(0.0, 20.0),
                        egui::Align2::CENTER_CENTER,
                        "depois arraste os quatro cantos sobre a superfície",
                        egui::FontId::proportional(10.0),
                        p.faint,
                    );
                    return;
                };
                let ir = fit_rect(rect, photo.bitmap.w as f32, photo.bitmap.h as f32, 18.0);
                painter.rect_filled(ir.expand(4.0), 2.0, Color32::from_black_alpha(70));
                painter.image(
                    photo.tex.id(),
                    ir,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                painter.rect_stroke(
                    ir,
                    0.0,
                    Stroke::new(1.0_f32, p.border),
                    egui::StrokeKind::Inside,
                );
                let pts: Vec<egui::Pos2> = self
                    .quad
                    .iter()
                    .map(|q| {
                        egui::pos2(ir.left() + q[0] * ir.width(), ir.top() + q[1] * ir.height())
                    })
                    .collect();
                // Quadrilátero de corte.
                let accent = Color32::from_rgb(0x9B, 0xD3, 0xEA);
                for i in 0..4 {
                    painter.line_segment([pts[i], pts[(i + 1) % 4]], Stroke::new(1.5_f32, accent));
                }
                for (i, pos) in pts.iter().enumerate() {
                    let active = self.drag == Some(i);
                    let r = if active { 7.0 } else { 5.5 };
                    painter.circle_filled(*pos, r + 1.5, Color32::from_black_alpha(150));
                    painter.circle_filled(*pos, r, if active { accent } else { Color32::WHITE });
                    painter.circle_stroke(*pos, r, Stroke::new(1.2_f32, accent));
                    painter.text(
                        *pos + egui::vec2(9.0, -9.0),
                        egui::Align2::LEFT_BOTTOM,
                        ["1", "2", "3", "4"][i],
                        egui::FontId::monospace(9.5),
                        accent,
                    );
                }
                // Arrastar cantos.
                if resp.drag_started() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let mut best: Option<(f32, usize)> = None;
                        for (i, q) in pts.iter().enumerate() {
                            let d = q.distance(pos);
                            if d < 26.0 && best.is_none_or(|(bd, _)| d < bd) {
                                best = Some((d, i));
                            }
                        }
                        self.drag = best.map(|(_, i)| i);
                    }
                }
                if resp.dragged() {
                    if let (Some(i), Some(pos)) = (self.drag, resp.interact_pointer_pos()) {
                        self.quad[i] = [
                            ((pos.x - ir.left()) / ir.width().max(1.0)).clamp(0.0, 1.0),
                            ((pos.y - ir.top()) / ir.height().max(1.0)).clamp(0.0, 1.0),
                        ];
                    }
                }
                if resp.drag_stopped() {
                    if self.drag.is_some() {
                        self.dirty = true;
                    }
                    self.drag = None;
                }
                if resp.double_clicked() {
                    self.quad = default_quad();
                    self.dirty = true;
                }
                if self.drag.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                } else if resp
                    .hover_pos()
                    .is_some_and(|h| pts.iter().any(|q| q.distance(h) < 26.0))
                {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                painter.text(
                    rect.left_bottom() + egui::vec2(12.0, -10.0),
                    egui::Align2::LEFT_BOTTOM,
                    "arraste os quatro cantos · duplo clique restaura o retângulo",
                    egui::FontId::proportional(10.0),
                    Color32::from_rgba_unmultiplied(170, 175, 185, 190),
                );
            }
            PeelView::Textura | PeelView::Telha => {
                self.ensure_result_tex(ui.ctx());
                let Some(bitmap) = self.current_bitmap() else {
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "abra uma foto e ajuste os quatro cantos",
                        egui::FontId::proportional(12.0),
                        p.faint,
                    );
                    return;
                };
                let Some(tex) = self.result_tex.as_ref() else {
                    return;
                };
                let (bw, bh) = (bitmap.w as f32, bitmap.h as f32);
                if self.view == PeelView::Textura {
                    let ir = fit_rect(rect, bw, bh, 22.0);
                    painter.rect_filled(ir.expand(4.0), 2.0, Color32::from_black_alpha(70));
                    painter.image(
                        tex.id(),
                        ir,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    painter.rect_stroke(
                        ir,
                        0.0,
                        Stroke::new(1.0_f32, p.border),
                        egui::StrokeKind::Inside,
                    );
                } else {
                    let cell = fit_rect(rect, bw, bh, 34.0);
                    let cell = egui::Rect::from_center_size(
                        cell.center(),
                        egui::vec2(cell.width() * 0.5, cell.height() * 0.5),
                    );
                    let total = egui::Rect::from_center_size(
                        rect.center(),
                        egui::vec2(cell.width() * 2.0, cell.height() * 2.0),
                    );
                    for gy in 0..2 {
                        for gx in 0..2 {
                            let c = egui::Rect::from_min_size(
                                egui::pos2(
                                    total.left() + gx as f32 * cell.width(),
                                    total.top() + gy as f32 * cell.height(),
                                ),
                                cell.size(),
                            );
                            painter.image(
                                tex.id(),
                                c,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                Color32::WHITE,
                            );
                        }
                    }
                    painter.rect_stroke(
                        total,
                        0.0,
                        Stroke::new(1.0_f32, p.border),
                        egui::StrokeKind::Inside,
                    );
                }
                let title = format!(
                    "{} · {}×{} · {}",
                    self.map_view.label(),
                    bitmap.w,
                    bitmap.h,
                    match &self.result {
                        Some(r) if r.stitched => format!("costura {}×{}", r.overlap.0, r.overlap.1),
                        Some(_) => "sem emenda".into(),
                        None => String::new(),
                    }
                );
                painter.text(
                    rect.left_top() + egui::vec2(12.0, 10.0),
                    egui::Align2::LEFT_TOP,
                    title,
                    egui::FontId::monospace(10.0),
                    Color32::from_rgba_unmultiplied(220, 224, 230, 220),
                );
                painter.text(
                    rect.left_bottom() + egui::vec2(12.0, -10.0),
                    egui::Align2::LEFT_BOTTOM,
                    if self.view == PeelView::Telha {
                        "2×2 repetido · a emenda não tem onde se esconder"
                    } else {
                        "prévia do corte · 1 foto 2 textura 3 telha"
                    },
                    egui::FontId::proportional(10.0),
                    Color32::from_rgba_unmultiplied(170, 175, 185, 190),
                );
            }
        }
    }

    fn side_ui(&mut self, ui: &mut egui::Ui, ctx: &PeelCtx, p: Palette) -> Option<PeelAction> {
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("peel-side")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                chrome::panel_head(ui, Some(icons::CROP), "peel · texturas de foto", p);
                ui.label(
                    RichText::new("corte em perspectiva, costura e relevo para o material do modelo")
                        .size(9.5)
                        .color(p.faint),
                );
                ui.add_space(4.0);

                // ── corte ────────────────────────────────────────────────
                kit::section(ui, "corte em perspectiva", p);
                if let Some(photo) = &self.photo {
                    let quad_px = self.quad.map(|q| {
                        [q[0] as f64 * photo.bitmap.w as f64, q[1] as f64 * photo.bitmap.h as f64]
                    });
                    let aspect = peel::estimate_aspect(
                        quad_px,
                        photo.bitmap.w as f64,
                        photo.bitmap.h as f64,
                    );
                    let (ow, oh) = peel::proposed_size(
                        photo.bitmap.w,
                        photo.bitmap.h,
                        quad_px,
                        self.max_side,
                        self.real_proportions,
                    );
                    ui.label(
                        RichText::new(format!(
                            "proporção {:.2}:1 · saída {ow}×{oh}",
                            aspect
                        ))
                        .monospace()
                        .size(9.5)
                        .color(p.muted),
                    );
                } else {
                    ui.label(
                        RichText::new("nenhuma foto aberta")
                            .size(10.0)
                            .color(p.faint),
                    );
                }
                ui.horizontal(|ui| {
                    let r = kit::toggle(ui, &mut self.real_proportions, p);
                    ui.label(RichText::new("proporções reais").size(10.0).color(p.muted));
                    if r.changed() {
                        self.mark_dirty();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::ComboBox::from_id_salt("peel-max-side")
                            .width(72.0)
                            .selected_text(format!("{} px", self.max_side))
                            .show_ui(ui, |ui| {
                                for side in [256usize, 512, 768, 1024, 2048] {
                                    if ui
                                        .selectable_label(self.max_side == side, format!("{side} px"))
                                        .clicked()
                                        && self.max_side != side
                                    {
                                        self.max_side = side;
                                        self.mark_dirty();
                                    }
                                }
                            });
                        ui.label(RichText::new("resolução").size(10.0).color(p.faint));
                    });
                });
                ui.label(
                    RichText::new(
                        "a proporção vem dos pontos de fuga da perspectiva; desligue para forçar quadrado",
                    )
                    .size(9.0)
                    .color(p.faint),
                );

                ui.add_space(6.0);
                // ── emenda ───────────────────────────────────────────────
                kit::section(ui, "emenda", p);
                ui.horizontal(|ui| {
                    if kit::toggle(ui, &mut self.stitch, p).changed() {
                        self.mark_dirty();
                    }
                    ui.label(
                        RichText::new("stitch · costura automática")
                            .size(10.5)
                            .color(p.text),
                    );
                });
                ui.label(
                    RichText::new(
                        "procura onde o padrão se repete, sobrepõe as bordas e mistura a emenda; a textura encolhe o que foi sobreposto",
                    )
                    .size(9.0)
                    .color(p.faint),
                );

                ui.add_space(6.0);
                // ── relevo ───────────────────────────────────────────────
                kit::section(ui, "relevo", p);
                ui.horizontal(|ui| {
                    if kit::toggle(ui, &mut self.relief, p).changed() {
                        if !self.relief {
                            self.map_view = MapKind::Cor;
                        }
                        self.mark_dirty();
                    }
                    ui.label(
                        RichText::new("gerar relevo do brilho")
                            .size(10.5)
                            .color(p.text),
                    );
                });
                if self.relief {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("força").size(10.0).color(p.faint));
                        let r = ui.add(
                            egui::Slider::new(&mut self.relief_strength, 0.05..=1.0)
                                .show_value(false),
                        );
                        ui.label(
                            RichText::new(format!("{:.2}", self.relief_strength))
                                .monospace()
                                .size(9.5)
                                .color(p.muted),
                        );
                        if r.drag_stopped() || (r.changed() && !r.dragged()) {
                            self.mark_dirty();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for kind in [
                            MapKind::Cor,
                            MapKind::Normal,
                            MapKind::Roughness,
                            MapKind::Ao,
                            MapKind::Height,
                        ] {
                            if kit::chip(ui, None, kind.label(), self.map_view == kind, p)
                                .clicked()
                            {
                                self.map_view = kind;
                            }
                        }
                    });
                    ui.label(
                        RichText::new(
                            "claro = alto, escuro = fundo · normal em OpenGL (verde para cima); o relevo é uma leitura do brilho",
                        )
                        .size(9.0)
                        .color(p.faint),
                    );
                }

                ui.add_space(6.0);
                // ── aplicar ──────────────────────────────────────────────
                kit::section(ui, "aplicar no modelo", p);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("nó").size(10.0).color(p.faint));
                    let selected_name = self
                        .target
                        .as_deref()
                        .and_then(|id| ctx.targets.iter().find(|t| t.0 == id))
                        .map(|t| t.1.clone())
                        .unwrap_or_else(|| "nenhum".into());
                    egui::ComboBox::from_id_salt("peel-target")
                        .width(180.0)
                        .selected_text(selected_name)
                        .show_ui(ui, |ui| {
                            for (id, name, material) in ctx.targets {
                                let label = match material {
                                    Some(m) => format!("{name} · {m}"),
                                    None => format!("{name} · sem material"),
                                };
                                if ui
                                    .selectable_label(
                                        self.target.as_deref() == Some(id.as_str()),
                                        label,
                                    )
                                    .clicked()
                                {
                                    self.target = Some(id.clone());
                                    let assets = ctx.assets_dir.trim().trim_end_matches('/');
                                    let assets = if assets.is_empty() { "assets" } else { assets };
                                    let desired = material.clone().unwrap_or_else(|| {
                                        format!(
                                            "{assets}/materiais/{}.tmat",
                                            slug_texture(&self.texture_name)
                                        )
                                    });
                                    if self.material_path == self.auto_material
                                        || self.material_path.trim().is_empty()
                                    {
                                        self.material_path = desired.clone();
                                    }
                                    self.auto_material = desired;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("nome").size(10.0).color(p.faint));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.texture_name)
                            .desired_width(150.0)
                            .hint_text("nome da textura"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("material").size(10.0).color(p.faint));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.material_path)
                            .desired_width(190.0)
                            .hint_text("assets/materiais/x.tmat"),
                    );
                });
                let has_result = self.result.is_some();
                let can_apply = has_result
                    && !self.texture_name.trim().is_empty()
                    && motor::project::safe_relative(self.material_path.trim()).is_some();
                if ui
                    .add_enabled(
                        can_apply,
                        egui::Button::new(
                            RichText::new(if self.target.is_some() {
                                "aplicar no nó selecionado"
                            } else {
                                "salvar material e texturas"
                            })
                            .size(11.0),
                        ),
                    )
                    .clicked()
                {
                    let stem = slug_texture(&self.texture_name);
                    match self.write_project_textures(ctx.project_dir, ctx.assets_dir, &stem) {
                        Ok(textures) => {
                            let name = self.texture_name.trim().to_string();
                            let name = if name.is_empty() { stem.clone() } else { name };
                            let material_rel = self.material_path.trim().to_string();
                            if motor::project::safe_relative(&material_rel).is_none() {
                                self.status =
                                    format!("caminho de material inválido: {material_rel:?}");
                            } else {
                                action = Some(PeelAction::Apply {
                                    target: self.target.clone(),
                                    material_rel,
                                    textures,
                                    name,
                                });
                            }
                        }
                        Err(e) => self.status = e,
                    }
                }
                ui.label(
                    RichText::new(
                        "grava os PNGs em assets/texturas/ e aponta o .tmat (albedo + normal, rugosidade, oclusão e altura quando há relevo)",
                    )
                    .size(9.0)
                    .color(p.faint),
                );

                ui.add_space(6.0);
                // ── exportar ─────────────────────────────────────────────
                kit::section(ui, "exportar", p);
                if ui
                    .add_enabled(
                        has_result,
                        egui::Button::new(RichText::new("exportar PNGs…").size(11.0)),
                    )
                    .clicked()
                {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("Exportar texturas (PNG)")
                        .pick_folder()
                    {
                        let stem = slug_texture(&self.texture_name);
                        match self.export_pngs(&dir, &stem) {
                            Ok(files) => {
                                self.status = format!(
                                    "{} PNG(s) exportado(s) em {}",
                                    files.len(),
                                    dir.display()
                                )
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
                ui.label(
                    RichText::new(
                        "um PNG principal e, com relevo, _normal, _roughness, _ao e _height ao lado",
                    )
                    .size(9.0)
                    .color(p.faint),
                );

                if !self.status.is_empty() {
                    ui.add_space(6.0);
                    kit::hairline(ui, p);
                    ui.label(
                        RichText::new(&self.status)
                            .size(9.5)
                            .color(p.muted),
                    );
                }
            });
        action
    }
}

fn fill_rect(ui: &egui::Ui) -> egui::Rect {
    let mut r = ui.available_rect_before_wrap();
    let bottom = ui.ctx().content_rect().bottom() - 14.0;
    if bottom.is_finite() && bottom > r.min.y {
        r.max.y = bottom;
    }
    r
}

fn fit_rect(outer: egui::Rect, w: f32, h: f32, margin: f32) -> egui::Rect {
    let avail = outer.shrink(margin);
    let aw = avail.width().max(1.0);
    let ah = avail.height().max(1.0);
    let scale = (aw / w.max(1.0)).min(ah / h.max(1.0)).max(1e-4);
    let size = egui::vec2(w * scale, h * scale);
    egui::Rect::from_center_size(outer.center(), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_de_nome_de_textura() {
        assert_eq!(slug_texture("Parede de Tijolo.JPG"), "parede-de-tijolo-jpg");
        assert_eq!(slug_texture("  "), "textura");
        assert_eq!(slug_texture("ação"), "acao");
    }

    #[test]
    fn abrir_extrair_e_exportar_grava_os_mapas() {
        let dir = tempfile::tempdir().unwrap();
        let photo_path = dir.path().join("foto.png");
        // foto 64×64 com um quadriculado simples dentro do quadrilátero padrão
        let mut photo = Bitmap::new(64, 64, [40, 40, 40, 255]);
        for y in 0..64 {
            for x in 0..64 {
                let c = if ((x / 8) + (y / 8)) % 2 == 0 {
                    [180, 120, 70, 255]
                } else {
                    [70, 60, 50, 255]
                };
                photo.set(x, y, c);
            }
        }
        photo.save_png(&photo_path).unwrap();

        let ctx = egui::Context::default();
        let mut peel = Peel::default();
        peel.open_photo(&ctx, photo_path).unwrap();
        assert_eq!(peel.texture_name, "foto");
        peel.stitch = false;
        peel.relief = true;
        peel.extract();
        let result = peel.result.as_ref().expect("resultado");
        assert!(result.albedo.w >= 16 && result.albedo.h >= 16);
        assert!(result.maps.is_some());

        let files = peel.export_pngs(dir.path(), "parede").unwrap();
        assert_eq!(files.len(), 5);
        for p in &files {
            assert!(p.is_file(), "faltou {}", p.display());
        }
        let textures = peel
            .write_project_textures(dir.path(), "assets", "parede")
            .unwrap();
        assert_eq!(textures.albedo, "assets/texturas/parede.png");
        assert_eq!(
            textures.normal.as_deref(),
            Some("assets/texturas/parede_normal.png")
        );
        assert!(dir.path().join("assets/texturas/parede_ao.png").is_file());
    }
}
