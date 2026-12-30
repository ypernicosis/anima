//! Aba **mapsynth** do workspace Jogo 3D (Engine do dev studio).
//!
//! A aba cresce materiais PBR proceduralmente com o MapSynth
//! (`techne_core::synth`), sem foto e sem GPU:
//! 1. escolhe um preset entre os ~120 compilados (casca, rocha, chão, alvenaria);
//! 2. ajusta seed e resolução (256 a 2048 px) e dispara a geração numa thread
//!    de fundo — a interface continua respondendo;
//! 3. o resultado chega por mpsc com cinco mapas (albedo, normal OpenGL,
//!    rugosidade, oclusão e altura) que podem ser vistos em `textura` ou
//!    repetidos 2×2 em `telha`;
//! 4. **aplicar no nó selecionado** grava os PNGs em `assets/texturas/`, cria
//!    ou atualiza o `.tmat` e aponta o nó alvo para ele, como o peel.

use super::peel::{self, slug_texture};
use techne_gui::icons;
use techne_gui::kit;
use techne_gui::chrome;
use techne_gui::theme::Palette;
use eframe::egui::{self, Color32, RichText, Stroke};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use techne_core::peel::Bitmap;
use techne_core::synth::{self, PresetInfo, SynthMaps};

fn preset_list() -> &'static [PresetInfo] {
    static LIST: OnceLock<Vec<PresetInfo>> = OnceLock::new();
    LIST.get_or_init(synth::presets)
}

fn default_preset() -> String {
    let list = preset_list();
    if list.iter().any(|p| p.name == "forest_floor") {
        "forest_floor".into()
    } else {
        list.first()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "forest_floor".into())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SynthView {
    #[default]
    Textura,
    Telha,
}

impl SynthView {
    pub fn index(self) -> usize {
        match self {
            SynthView::Textura => 0,
            SynthView::Telha => 1,
        }
    }

    pub fn from_index(i: usize) -> SynthView {
        match i {
            1 => SynthView::Telha,
            _ => SynthView::Textura,
        }
    }
}

pub struct SynthResult {
    pub maps: SynthMaps,
    pub preset: String,
    pub seed: u64,
    pub size: usize,
    pub elapsed_ms: u128,
}

struct SynthDone {
    preset: String,
    seed: u64,
    size: usize,
    result: Result<SynthMaps, String>,
    elapsed_ms: u128,
}

/// O que a aba pede ao workspace depois de gravar os PNGs.
#[derive(Clone, Debug)]
pub enum SynthAction {
    Apply {
        target: Option<String>,
        material_rel: String,
        textures: peel::TextureSet,
        name: String,
    },
}

/// Nó que pode receber a textura (id, nome, material atual).
pub struct SynthCtx<'a> {
    pub project_dir: &'a Path,
    pub assets_dir: &'a str,
    pub targets: &'a [(String, String, Option<String>)],
    pub selected: Option<&'a str>,
}

pub struct Synth {
    pub preset: String,
    pub search: String,
    pub seed: u64,
    pub size: usize,
    /// Nome-base dos arquivos e do material novo.
    pub texture_name: String,
    auto_name: String,
    /// Caminho relativo do `.tmat` de destino.
    pub material_path: String,
    auto_material: String,
    pub target: Option<String>,
    pub map_view: peel::MapKind,
    pub view: SynthView,
    pub result: Option<SynthResult>,
    pub status: String,
    pub generating: bool,
    rx: Option<Receiver<SynthDone>>,
    tex_rev: u64,
    result_tex: Option<egui::TextureHandle>,
    result_tex_key: Option<(u64, peel::MapKind)>,
}

impl Default for Synth {
    fn default() -> Self {
        let preset = default_preset();
        Synth {
            auto_name: preset.clone(),
            texture_name: preset.clone(),
            preset,
            search: String::new(),
            seed: 7,
            size: 1024,
            material_path: String::new(),
            auto_material: String::new(),
            target: None,
            map_view: peel::MapKind::Cor,
            view: SynthView::Textura,
            result: None,
            status: String::new(),
            generating: false,
            rx: None,
            tex_rev: 0,
            result_tex: None,
            result_tex_key: None,
        }
    }
}

fn random_seed() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut z = now ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    let z = z ^ (z >> 31);
    if z == 0 {
        1
    } else {
        z
    }
}

impl Synth {
    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    fn select_preset(&mut self, name: String) {
        if self.texture_name.trim().is_empty() || self.texture_name == self.auto_name {
            self.texture_name = name.clone();
        }
        self.auto_name = name.clone();
        self.preset = name;
    }

    fn sync_defaults(&mut self, ctx: &SynthCtx<'_>) {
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

    /// Dispara a geração numa thread de fundo; o resultado chega por mpsc e a
    /// interface é acordada com `ctx.request_repaint`.
    pub fn start_generation(&mut self, ctx: &egui::Context) {
        if self.generating {
            return;
        }
        let preset = self.preset.trim().to_string();
        if preset.is_empty() {
            self.status = "escolha um preset do mapsynth".into();
            return;
        }
        let seed = self.seed;
        let size = self.size;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.generating = true;
        self.status = format!("gerando {preset} · {size}×{size} · seed {seed}…");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = synth::grow_maps(&preset, size, seed);
            let elapsed_ms = started.elapsed().as_millis();
            let _ = tx.send(SynthDone {
                preset,
                seed,
                size,
                result,
                elapsed_ms,
            });
            ctx.request_repaint();
        });
    }

    /// Verifica se a thread de fundo terminou e incorpora o resultado.
    pub fn poll_generation(&mut self) {
        let Some(rx) = &self.rx else {
            return;
        };
        let done = match rx.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                self.generating = false;
                self.status = "geração do mapsynth interrompida".into();
                return;
            }
        };
        self.rx = None;
        self.generating = false;
        match done.result {
            Ok(maps) => {
                let w = maps.albedo.w;
                self.status = format!(
                    "{} · {w}×{w} · seed {} · {} ms",
                    done.preset, done.seed, done.elapsed_ms
                );
                self.result = Some(SynthResult {
                    maps,
                    preset: done.preset,
                    seed: done.seed,
                    size: done.size,
                    elapsed_ms: done.elapsed_ms,
                });
                self.tex_rev = self.tex_rev.wrapping_add(1);
                self.result_tex = None;
                self.result_tex_key = None;
            }
            Err(e) => {
                self.status = format!("mapsynth: {e}");
            }
        }
    }

    fn current_bitmap(&self) -> Option<&Bitmap> {
        let maps = &self.result.as_ref()?.maps;
        Some(match self.map_view {
            peel::MapKind::Cor => &maps.albedo,
            peel::MapKind::Normal => &maps.normal,
            peel::MapKind::Roughness => &maps.roughness,
            peel::MapKind::Ao => &maps.ao,
            peel::MapKind::Height => &maps.height,
        })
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
        self.result_tex = Some(ctx.load_texture("synth-result", img, egui::TextureOptions::LINEAR));
        self.result_tex_key = Some(key);
    }

    /// Grava os cinco mapas do resultado atual numa pasta qualquer.
    pub fn export_pngs(&self, dir: &Path, stem: &str) -> Result<Vec<PathBuf>, String> {
        let result = self
            .result
            .as_ref()
            .ok_or_else(|| "gere os mapas primeiro".to_string())?;
        let mut out = Vec::new();
        for (kind, bitmap) in [
            (peel::MapKind::Cor, &result.maps.albedo),
            (peel::MapKind::Normal, &result.maps.normal),
            (peel::MapKind::Roughness, &result.maps.roughness),
            (peel::MapKind::Ao, &result.maps.ao),
            (peel::MapKind::Height, &result.maps.height),
        ] {
            let p = dir.join(format!("{stem}{}.png", kind.suffix()));
            bitmap.save_png(&p)?;
            out.push(p);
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
    ) -> Result<peel::TextureSet, String> {
        let result = self
            .result
            .as_ref()
            .ok_or_else(|| "gere os mapas primeiro".to_string())?;
        let set = synth::save_synth_textures(project_dir, assets_dir, stem, &result.maps)?;
        Ok(peel::TextureSet {
            albedo: set.albedo,
            normal: set.normal,
            roughness: set.roughness,
            ao: set.ao,
            height: set.height,
        })
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &SynthCtx<'_>, p: Palette) -> Option<SynthAction> {
        self.poll_generation();
        if self.generating {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        self.sync_defaults(ctx);

        // Atalhos 1/2 trocam a vista quando nenhum campo tem foco.
        if !ui.ctx().egui_wants_keyboard_input() {
            let mut switch = None;
            ui.ctx().input_mut(|i| {
                for (key, idx) in [(egui::Key::Num1, 0), (egui::Key::Num2, 1)] {
                    if i.consume_key(egui::Modifiers::NONE, key) {
                        switch = Some(idx);
                    }
                }
            });
            if let Some(i) = switch {
                self.view = SynthView::from_index(i);
            }
        }

        self.top_bar(ui, p);
        kit::hairline(ui, p);

        let full = fill_rect(ui);
        let side_w = 304.0;
        let mut action = None;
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
                    .id_salt("synth-narrow")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        action = self.side_ui(ui, ctx, p);
                    });
            });
        }
        if self.generating {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        action
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, p: Palette) {
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            let engine = preset_list()
                .iter()
                .find(|info| info.name == self.preset)
                .map(|info| info.engine.as_str())
                .unwrap_or("preset");
            ui.label(
                RichText::new(format!("{} · {}", self.preset, engine))
                    .monospace()
                    .size(9.5)
                    .color(p.muted),
            );
            if self.generating {
                ui.spinner();
                ui.label(RichText::new("gerando em CPU…").size(9.5).color(p.faint));
            } else if let Some(r) = &self.result {
                ui.label(
                    RichText::new(format!("→ {}×{} · seed {}", r.size, r.size, r.seed))
                        .monospace()
                        .size(9.5)
                        .color(p.faint),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                let items = [("", "textura"), ("", "telha")];
                if let Some(i) = kit::segmented(ui, &items, self.view.index(), p) {
                    self.view = SynthView::from_index(i);
                }
                if !self.status.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(&self.status).size(9.5).color(p.faint));
                }
            });
        });
    }

    fn stage_ui(&mut self, ui: &mut egui::Ui, p: Palette) {
        let rect = ui.available_rect_before_wrap();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(0x10, 0x11, 0x14));
        self.ensure_result_tex(ui.ctx());
        let Some(bitmap) = self.current_bitmap() else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "escolha um preset e clique em gerar mapas",
                egui::FontId::proportional(12.0),
                p.faint,
            );
            painter.text(
                rect.center() + egui::vec2(0.0, 20.0),
                egui::Align2::CENTER_CENTER,
                "albedo, normal, rugosidade, oclusão e altura crescidos por simulação",
                egui::FontId::proportional(10.0),
                p.faint,
            );
            if self.generating {
                painter.text(
                    rect.center() + egui::vec2(0.0, 42.0),
                    egui::Align2::CENTER_CENTER,
                    "gerando…",
                    egui::FontId::proportional(10.0),
                    p.muted,
                );
            }
            return;
        };
        let Some(tex) = self.result_tex.as_ref() else {
            return;
        };
        let (bw, bh) = (bitmap.w as f32, bitmap.h as f32);
        if self.view == SynthView::Textura {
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
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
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
        let title = match &self.result {
            Some(r) => format!(
                "{} · {}×{} · {} · seed {} · {} ms",
                self.map_view.label(),
                bitmap.w,
                bitmap.h,
                r.preset,
                r.seed,
                r.elapsed_ms
            ),
            None => format!("{} · {}×{}", self.map_view.label(), bitmap.w, bitmap.h),
        };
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
            if self.view == SynthView::Telha {
                "2×2 repetido · a superfície já nasce repetível"
            } else {
                "prévia do material · 1 textura 2 telha"
            },
            egui::FontId::proportional(10.0),
            Color32::from_rgba_unmultiplied(170, 175, 185, 190),
        );
    }

    fn side_ui(&mut self, ui: &mut egui::Ui, ctx: &SynthCtx, p: Palette) -> Option<SynthAction> {
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("synth-side")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                chrome::panel_head(ui, Some(icons::SPARKLES), "mapsynth · materiais procedurais", p);
                ui.label(
                    RichText::new("superfícies crescidas por simulação em CPU: albedo, normal, rugosidade, oclusão e altura")
                        .size(9.5)
                        .color(p.faint),
                );
                ui.add_space(4.0);

                // ── preset ───────────────────────────────────────────────
                kit::section(ui, "preset", p);
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(ui.available_width())
                        .hint_text("buscar preset…"),
                );
                let selected_label = match preset_list()
                    .iter()
                    .find(|info| info.name == self.preset)
                {
                    Some(info) => format!("{} · {}", info.name, info.engine),
                    None => self.preset.clone(),
                };
                egui::ComboBox::from_id_salt("synth-preset")
                    .width(ui.available_width())
                    .selected_text(selected_label)
                    .show_ui(ui, |ui| {
                        let query = self.search.trim().to_ascii_lowercase();
                        let mut shown = 0usize;
                        egui::ScrollArea::vertical()
                            .id_salt("synth-preset-list")
                            .max_height(280.0)
                            .show(ui, |ui| {
                                for info in preset_list() {
                                    if !query.is_empty()
                                        && !info.name.to_ascii_lowercase().contains(&query)
                                        && !info.engine.to_ascii_lowercase().contains(&query)
                                    {
                                        continue;
                                    }
                                    shown += 1;
                                    let selected = self.preset == info.name;
                                    let label = format!("{} · {}", info.name, info.engine);
                                    if ui.selectable_label(selected, label).clicked() && !selected {
                                        self.select_preset(info.name.clone());
                                    }
                                }
                            });
                        if shown == 0 {
                            ui.label(
                                RichText::new("nenhum preset com esse filtro")
                                    .size(9.5)
                                    .color(p.faint),
                            );
                        }
                    });
                ui.label(
                    RichText::new(format!(
                        "{} presets compilados · motores bark, ground, rock e masonry",
                        preset_list().len()
                    ))
                    .size(9.0)
                    .color(p.faint),
                );

                ui.add_space(6.0);
                // ── seed e resolução ─────────────────────────────────────
                kit::section(ui, "seed e resolução", p);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("seed").size(10.0).color(p.faint));
                    ui.add(egui::DragValue::new(&mut self.seed).speed(1.0));
                    if ui
                        .button(RichText::new("aleatório").size(10.0))
                        .clicked()
                    {
                        self.seed = random_seed();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("resolução").size(10.0).color(p.faint));
                    egui::ComboBox::from_id_salt("synth-size")
                        .width(86.0)
                        .selected_text(format!("{} px", self.size))
                        .show_ui(ui, |ui| {
                            for side in [256usize, 512, 1024, 2048] {
                                if ui
                                    .selectable_label(self.size == side, format!("{side} px"))
                                    .clicked()
                                {
                                    self.size = side;
                                }
                            }
                        });
                });
                if self.size >= 2048 {
                    ui.label(
                        RichText::new(
                            "2048×2048 é caro em CPU (dezenas de segundos e centenas de MB): use 512 ou 1024 para testar e 2048 só no final",
                        )
                        .size(9.0)
                        .color(p.accent_strong),
                    );
                }
                ui.label(
                    RichText::new(
                        "a geração roda em thread de fundo; a mesma seed e o mesmo preset dão sempre os mesmos bytes",
                    )
                    .size(9.0)
                    .color(p.faint),
                );
                if ui
                    .add_enabled(
                        !self.generating && !self.preset.trim().is_empty(),
                        egui::Button::new(
                            RichText::new(if self.generating {
                                "gerando…"
                            } else {
                                "gerar mapas"
                            })
                            .size(11.0),
                        ),
                    )
                    .clicked()
                {
                    self.start_generation(ui.ctx());
                }
                if self.generating {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("gerando mapas em CPU…").size(9.5).color(p.muted));
                    });
                }

                ui.add_space(6.0);
                // ── visualização ─────────────────────────────────────────
                kit::section(ui, "visualização", p);
                ui.horizontal_wrapped(|ui| {
                    for kind in [
                        peel::MapKind::Cor,
                        peel::MapKind::Normal,
                        peel::MapKind::Roughness,
                        peel::MapKind::Ao,
                        peel::MapKind::Height,
                    ] {
                        if kit::chip(ui, None, kind.label(), self.map_view == kind, p).clicked() {
                            self.map_view = kind;
                        }
                    }
                });
                ui.label(
                    RichText::new(
                        "normal em OpenGL (verde para cima) · mapas RGBA8 · a prévia 3D do motor amostra o albedo",
                    )
                    .size(9.0)
                    .color(p.faint),
                );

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
                    egui::ComboBox::from_id_salt("synth-target")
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
                                action = Some(SynthAction::Apply {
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
                        "grava os cinco PNGs em assets/texturas/ e aponta o .tmat (albedo, normal, rugosidade, oclusão e altura)",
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
                        "grava <nome>.png e _normal, _roughness, _ao e _height ao lado",
                    )
                    .size(9.0)
                    .color(p.faint),
                );

                if !self.status.is_empty() {
                    ui.add_space(6.0);
                    kit::hairline(ui, p);
                    ui.label(RichText::new(&self.status).size(9.5).color(p.muted));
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
    fn default_usa_preset_shipped_e_material_automatico() {
        let mut s = Synth::default();
        assert_eq!(s.size, 1024);
        assert!(preset_list().iter().any(|info| info.name == s.preset));
        let targets = vec![(
            "chao".to_string(),
            "Chão".to_string(),
            Some("assets/materiais/chao.tmat".to_string()),
        )];
        let ctx = SynthCtx {
            project_dir: Path::new("/tmp"),
            assets_dir: "assets",
            targets: &targets,
            selected: Some("chao"),
        };
        s.sync_defaults(&ctx);
        assert_eq!(s.target.as_deref(), Some("chao"));
        assert_eq!(s.material_path, "assets/materiais/chao.tmat");
        // Sem material no alvo, cai em assets/materiais/<slug>.tmat.
        let sem = vec![("cubo".to_string(), "Cubo".to_string(), None)];
        let ctx = SynthCtx {
            project_dir: Path::new("/tmp"),
            assets_dir: "assets",
            targets: &sem,
            selected: Some("cubo"),
        };
        s.texture_name = "Pedra Clara".into();
        s.sync_defaults(&ctx);
        assert_eq!(s.material_path, "assets/materiais/pedra-clara.tmat");
    }

    #[test]
    fn gera_em_thread_de_fundo_e_exporta_os_cinco_mapas() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut s = Synth::default();
        s.preset = "forest_floor".into();
        s.size = 64;
        s.seed = 7;
        s.start_generation(&ctx);
        assert!(s.generating);
        let started = Instant::now();
        while s.generating && started.elapsed() < Duration::from_secs(30) {
            s.poll_generation();
            if s.generating {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert!(!s.generating, "{}", s.status);
        let result = s.result.as_ref().expect("resultado");
        assert_eq!(result.size, 64);
        assert_eq!(result.maps.albedo.w, 64);

        let files = s.export_pngs(dir.path(), "musgo").unwrap();
        assert_eq!(files.len(), 5);
        for p in &files {
            assert!(p.is_file(), "faltou {}", p.display());
        }
        let textures = s
            .write_project_textures(dir.path(), "assets", "musgo")
            .unwrap();
        assert_eq!(textures.albedo, "assets/texturas/musgo.png");
        assert_eq!(
            textures.normal.as_deref(),
            Some("assets/texturas/musgo_normal.png")
        );
        assert!(dir
            .path()
            .join("assets/texturas/musgo_height.png")
            .is_file());
    }
}
