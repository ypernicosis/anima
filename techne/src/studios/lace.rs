//! A renda procedural do visual studio.
//!
//! A receita é um `LaceSpec` (estilo, motivo, fundo, fios, tecido, dobra). O
//! motor desenha o rapport, mapeia os fios sobre o pano e devolve um documento
//! com as polilinhas em 3D. A tela mostra o pano e os fios num viewport orbital,
//! a planta baixa do rapport, e grava SVG, OBJ+MTL, PNG e a receita JSON.

use crate::app::App;
use crate::kit;
use crate::studios::Studio;
use eframe::egui;
use std::path::{Path, PathBuf};
use techne_core::lace::{
    self, Drape, Fabric, Ground, LaceDoc, LaceSpec, Material, Motif, Style, Vec2,
};
use techne_core::mesh::Vec3;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    ThreeD,
    Plan,
    Art,
}

pub const ART_QUAD: [[f32; 2]; 4] = [[0.37, 0.24], [0.63, 0.24], [0.63, 0.50], [0.37, 0.50]];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Export {
    All,
    Svg,
    Obj,
    Png,
    Json,
    /// A renda plana com alfa, para decal/alpha no 3D ou composição 2D.
    Texture,
}

/// O desenho do personagem em que a renda será assentada.
pub struct Art {
    #[allow(dead_code)]
    pub path: PathBuf,
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub tex: egui::TextureHandle,
}

pub struct Lace {
    pub spec: LaceSpec,
    pub doc: Option<LaceDoc>,
    pub dirty: bool,
    pub view: View,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub name: String,
    pub status: String,
    pub rel: Option<String>,
    pub recipes: Vec<String>,
    pub last_ms: f32,
    pub show_help: bool,
    /* ── sobre a arte (2D) ─────────────────────────────────────────────── */
    pub art: Option<Art>,
    /// Cantos do quadrilátero em coordenadas normalizadas da arte: TL, TR, BR, BL.
    pub art_quad: [[f32; 2]; 4],
    pub art_opacity: f32,
    pub art_drag: Option<usize>,
    /// Um desenho para abrir quando o modo arte aparecer (usado por
    /// `TECHNE_LACE_ART` e por atalhos externos).
    pub pending_art: Option<PathBuf>,
    lace_tex: Option<egui::TextureHandle>,
    lace_tex_rev: u64,
    tex_rev: u64,
}

impl Default for Lace {
    fn default() -> Self {
        Lace {
            spec: LaceSpec::preset(Style::Chantilly),
            doc: None,
            dirty: true,
            view: View::ThreeD,
            yaw: -0.22,
            pitch: 0.12,
            dist: 0.0,
            name: "chantilly".into(),
            status: String::new(),
            rel: None,
            recipes: Vec::new(),
            last_ms: 0.0,
            show_help: true,
            art: None,
            art_quad: ART_QUAD,
            art_opacity: 0.90,
            art_drag: None,
            pending_art: None,
            lace_tex: None,
            lace_tex_rev: u64::MAX,
            tex_rev: 0,
        }
    }
}

impl Lace {
    pub fn ensure(&mut self) {
        if self.doc.is_none() || self.dirty {
            let doc = LaceDoc::build(&self.spec);
            self.last_ms = doc.stats.build_ms;
            self.doc = Some(doc);
            self.dirty = false;
            self.tex_rev = self.tex_rev.wrapping_add(1);
        }
    }

    pub fn frame(&mut self) {
        self.dist = self.spec.height_mm.max(self.spec.width_mm) * 1.62;
        self.yaw = -0.22;
        self.pitch = 0.10;
    }

    /// Abre o desenho do personagem para assentar a renda sobre ele.
    pub fn open_art(&mut self, ctx: &egui::Context, path: PathBuf) -> Result<(), String> {
        let img = image::open(&path)
            .map_err(|e| format!("não foi possível abrir {}: {e}", path.display()))?;
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 {
            return Err("o desenho está vazio".into());
        }
        let color =
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
        let tex = ctx.load_texture("lace-art", color, egui::TextureOptions::LINEAR);
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "desenho".into());
        self.art = Some(Art {
            path,
            name: name.clone(),
            w,
            h,
            rgba: rgba.into_raw(),
            tex,
        });
        self.art_quad = ART_QUAD;
        self.art_drag = None;
        self.status = format!("desenho aberto: {name} · {w} × {h}");
        Ok(())
    }

    /// A textura de renda para o viewport 2D; refeita só quando a receita muda.
    pub fn ensure_lace_texture(&mut self, ctx: &egui::Context) {
        if self.lace_tex.is_some() && self.lace_tex_rev == self.tex_rev {
            return;
        }
        let Some(doc) = self.doc.as_ref() else { return };
        let (rgba, w, h) = lace::render_pattern_rgba(doc, 1000, 1400);
        let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        self.lace_tex =
            Some(ctx.load_texture("lace-art-texture", color, egui::TextureOptions::LINEAR));
        self.lace_tex_rev = self.tex_rev;
    }

    /// Grava a renda aplicada ao desenho. `overlay_only` grava só a renda com
    /// alfa, no mesmo tamanho da arte, para colar em qualquer app.
    pub fn apply_art(&mut self, root: &Path, overlay_only: bool) -> Result<String, String> {
        self.ensure();
        let Some(doc) = self.doc.as_ref() else {
            return Err("a renda ainda não foi gerada".into());
        };
        let Some(art) = self.art.as_ref() else {
            return Err("abra um desenho primeiro".into());
        };
        let quad_px: [[f32; 2]; 4] = self
            .art_quad
            .map(|q| [q[0] * art.w as f32, q[1] * art.h as f32]);
        let (lace_rgba, lw, lh) = lace::render_pattern_rgba(doc, 1800, 2400);
        let out = if overlay_only {
            lace::warp_lace_overlay(&lace_rgba, lw, lh, art.w, art.h, &quad_px, self.art_opacity)
        } else {
            lace::composite_on_drawing(
                &art.rgba,
                art.w,
                art.h,
                &lace_rgba,
                lw,
                lh,
                &quad_px,
                self.art_opacity,
            )
        };
        let stem = techne_core::techne::slug(if art.name.trim().is_empty() {
            "arte"
        } else {
            art.name.trim()
        });
        let dir = root.join("Imagens/Renda");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(format!(
            "{stem}-{}.png",
            if overlay_only { "overlay" } else { "renda" }
        ));
        image::save_buffer(&file, &out, art.w, art.h, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())?;
        self.status = format!(
            "salvo em Imagens/Renda/{}",
            file.file_name().unwrap_or_default().to_string_lossy()
        );
        Ok(file.to_string_lossy().into_owned())
    }

    pub fn refresh(&mut self, root: &Path) {
        self.recipes = techne_core::vault::list(root)
            .into_iter()
            .filter(|e| !e.folder && e.path.to_lowercase().ends_with(".renda.json"))
            .map(|e| e.path)
            .collect();
        self.recipes.sort_by_key(|p| p.to_lowercase());
    }

    pub fn open(&mut self, root: &Path, rel: &str) -> Result<(), String> {
        let text = std::fs::read_to_string(root.join(rel)).map_err(|e| e.to_string())?;
        let spec = LaceSpec::from_json(&text)?;
        self.spec = spec;
        self.dirty = true;
        self.doc = None;
        self.rel = None;
        self.name = rel
            .rsplit('/')
            .next()
            .unwrap_or(rel)
            .trim_end_matches(".renda.json")
            .to_string();
        self.frame();
        Ok(())
    }

    /// Grava os produtos no cofre, em `Modelos/Renda/<slug>.*`.
    pub fn save(&mut self, root: &Path, what: Export) -> Result<String, String> {
        self.ensure();
        let Some(doc) = self.doc.as_ref() else {
            return Err("nada para salvar".into());
        };
        let slug = techne_core::techne::slug(if self.name.trim().is_empty() {
            "renda"
        } else {
            self.name.trim()
        });
        let dir = root.join("Modelos/Renda");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut written = Vec::new();
        if matches!(what, Export::All | Export::Svg) {
            let p = dir.join(format!("{slug}.svg"));
            std::fs::write(&p, lace::to_svg(doc)).map_err(|e| e.to_string())?;
            written.push(format!("{slug}.svg"));
        }
        if matches!(what, Export::All | Export::Obj) {
            let model = doc.model();
            let p = dir.join(format!("{slug}.obj"));
            std::fs::write(&p, model.to_obj(&slug)).map_err(|e| e.to_string())?;
            std::fs::write(dir.join(format!("{slug}.mtl")), model.to_mtl())
                .map_err(|e| e.to_string())?;
            written.push(format!("{slug}.obj"));
            written.push(format!("{slug}.mtl"));
            self.rel = Some(format!("Modelos/Renda/{slug}.obj"));
        }
        if matches!(what, Export::All | Export::Png) {
            doc.save_png(&dir.join(format!("{slug}.png")), 1200, 900)?;
            written.push(format!("{slug}.png"));
        }
        if matches!(what, Export::All | Export::Json) {
            std::fs::write(dir.join(format!("{slug}.renda.json")), doc.recipe_json())
                .map_err(|e| e.to_string())?;
            written.push(format!("{slug}.renda.json"));
        }
        if matches!(what, Export::Texture) {
            let (rgba, tw, th) = lace::render_pattern_rgba(doc, 1800, 2400);
            let name = format!("{slug}-textura.png");
            image::save_buffer(dir.join(&name), &rgba, tw, th, image::ColorType::Rgba8)
                .map_err(|e| e.to_string())?;
            written.push(name);
        }
        self.status = format!("salvo em Modelos/Renda/ · {}", written.join(" · "));
        Ok(self.status.clone())
    }
}

/* ───────────────────────────── câmera do viewport ─────────────────────── */

struct Cam {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    f: f32,
}

impl Cam {
    fn new(target: Vec3, yaw: f32, pitch: f32, dist: f32) -> Cam {
        let offset = Vec3::new(
            dist * pitch.cos() * yaw.sin(),
            dist * pitch.sin(),
            dist * pitch.cos() * yaw.cos(),
        );
        let eye = target.add(offset);
        let fwd = target.sub(eye).normalized();
        let world_up = if fwd.y.abs() > 0.98 {
            Vec3::new(0.0, 0.0, 1.0)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        let right = fwd.cross(world_up).normalized();
        let up = right.cross(fwd).normalized();
        Cam {
            eye,
            right,
            up,
            fwd,
            f: 2.414,
        }
    }

    fn project(&self, p: Vec3, rect: egui::Rect) -> Option<(egui::Pos2, f32)> {
        let d = p.sub(self.eye);
        let z = d.dot(self.fwd);
        if z < 0.05 {
            return None;
        }
        let x = d.dot(self.right);
        let y = d.dot(self.up);
        let s = rect.height() * 0.5 * self.f;
        Some((
            egui::pos2(rect.center().x + x / z * s, rect.center().y - y / z * s),
            z,
        ))
    }
}

fn color(c: [f32; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(
        (c[0] * 255.0).clamp(0.0, 255.0) as u8,
        (c[1] * 255.0).clamp(0.0, 255.0) as u8,
        (c[2] * 255.0).clamp(0.0, 255.0) as u8,
    )
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn rgb(c: [u8; 3]) -> [f32; 3] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
    ]
}

fn tint(c: [f32; 3], s: f32) -> [f32; 3] {
    [
        (c[0] * s).clamp(0.0, 1.0),
        (c[1] * s).clamp(0.0, 1.0),
        (c[2] * s).clamp(0.0, 1.0),
    ]
}

fn bounds_center(doc: &LaceDoc) -> Vec3 {
    let mut lo = Vec3::new(f32::MAX, f32::MAX, f32::MAX);
    let mut hi = Vec3::new(f32::MIN, f32::MIN, f32::MIN);
    for v in &doc.cloth.verts {
        lo = Vec3::new(lo.x.min(v.x), lo.y.min(v.y), lo.z.min(v.z));
        hi = Vec3::new(hi.x.max(v.x), hi.y.max(v.y), hi.z.max(v.z));
    }
    lo.add(hi).mul(0.5)
}

/* ─────────────────────────────── tela ─────────────────────────────────── */

impl App {
    pub(crate) fn visual_lace(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        let full = ui.available_rect_before_wrap();
        let compact = full.width() < 940.0;
        let left_w = 286.0;
        let right_w = if compact { 0.0 } else { 244.0 };
        let gap = 10.0;
        let left = egui::Rect::from_min_max(
            full.min,
            egui::pos2((full.min.x + left_w).min(full.max.x), full.max.y),
        );
        let right = egui::Rect::from_min_max(
            egui::pos2((full.max.x - right_w).max(left.max.x), full.min.y),
            full.max,
        );
        let view = egui::Rect::from_min_max(
            egui::pos2(left.max.x + gap, full.min.y),
            egui::pos2(right.min.x - gap, full.max.y),
        );
        let view = if view.width() < 120.0 {
            egui::Rect::from_min_max(egui::pos2(left.max.x, full.min.y), right.min)
        } else {
            view
        };

        // controles à esquerda (a receita é editada antes de gerar a prévia)
        let before = st.lace.spec.clone();
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(left.shrink2(egui::vec2(12.0, 0.0))),
            |ui| {
                ui.set_max_width((left.width() - 24.0).max(120.0));
                egui::ScrollArea::vertical()
                    .id_salt("lace-controls")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.lace_controls(st, ui, &root, compact);
                    });
            },
        );
        if st.lace.spec != before {
            st.lace.dirty = true;
        }
        if st.lace.dist <= 0.0 {
            st.lace.frame();
        }
        st.lace.ensure();

        // viewport
        self.lace_viewport(st, ui, view);

        // inspector à direita
        if !compact {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(right.shrink2(egui::vec2(12.0, 0.0))),
                |ui| {
                    ui.set_max_width((right.width() - 24.0).max(120.0));
                    egui::ScrollArea::vertical()
                        .id_salt("lace-inspector")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.lace_inspector(st, ui, &root);
                        });
                },
            );
        }

        // divisórias
        ui.painter().vline(
            view.left() - gap * 0.5,
            full.y_range(),
            egui::Stroke::new(1.0_f32, p.border),
        );
        if !compact {
            ui.painter().vline(
                view.right() + gap * 0.5,
                full.y_range(),
                egui::Stroke::new(1.0_f32, p.border),
            );
        }
    }

    fn lace_controls(&mut self, st: &mut Studio, ui: &mut egui::Ui, root: &Path, compact: bool) {
        let p = self.palette;
        ui.spacing_mut().slider_width = 112.0;
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("renda")
                    .font(kit::bold(13.0))
                    .color(p.text),
            );
            ui.label(egui::RichText::new("procedural").size(10.5).color(p.faint));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button(
                    ui,
                    crate::icons::DOWNLOAD,
                    "salvar tudo em Modelos/Renda",
                    false,
                    p,
                )
                .clicked()
                {
                    match st.lace.save(root, Export::All) {
                        Ok(s) => {
                            st.lace.status = s;
                            if let Some(v) = self.vault.as_mut() {
                                v.rescan();
                            }
                            st.lace.refresh(root);
                        }
                        Err(e) => st.lace.status = e,
                    }
                }
                if kit::icon_button(ui, crate::icons::SHUFFLE, "outra semente", false, p).clicked()
                {
                    st.lace.spec.seed = st
                        .lace
                        .spec
                        .seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                }
            });
        });
        ui.add_space(4.0);

        if st.lace.view == View::Art {
            self.lace_art_controls(st, ui, root);
        }

        // estilos
        kit::section(ui, "o estilo", p);
        ui.horizontal_wrapped(|ui| {
            for s in Style::ALL {
                if kit::chip(ui, None, s.label(), st.lace.spec.style == s, p).clicked()
                    && st.lace.spec.style != s
                {
                    st.lace.spec.set_style(s);
                    st.lace.frame();
                    st.lace.doc = None;
                }
            }
        });
        ui.label(
            egui::RichText::new(st.lace.spec.style.note())
                .size(10.5)
                .color(p.faint),
        );
        ui.add_space(6.0);

        // motivo e fundo
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("motivo").size(11.0).color(p.muted));
            egui::ComboBox::from_id_salt("lace-motif")
                .width(128.0)
                .selected_text(st.lace.spec.motif.label())
                .show_ui(ui, |ui| {
                    for m in Motif::ALL {
                        ui.selectable_value(&mut st.lace.spec.motif, m, m.label());
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("fundo").size(11.0).color(p.muted));
            egui::ComboBox::from_id_salt("lace-ground")
                .width(128.0)
                .selected_text(st.lace.spec.ground.label())
                .show_ui(ui, |ui| {
                    for g in Ground::ALL {
                        ui.selectable_value(&mut st.lace.spec.ground, g, g.label());
                    }
                });
        });
        ui.add_space(6.0);

        kit::section(ui, "o rapport", p);
        ui.add(egui::Slider::new(&mut st.lace.spec.width_mm, 60.0..=300.0).text("largura mm"));
        ui.add(egui::Slider::new(&mut st.lace.spec.height_mm, 60.0..=420.0).text("altura mm"));
        ui.add(egui::Slider::new(&mut st.lace.spec.motif_scale, 0.35..=2.2).text("motivo"));
        ui.add(egui::Slider::new(&mut st.lace.spec.density, 0.0..=1.0).text("densidade"));
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("semente").size(11.0).color(p.muted));
            ui.add(egui::DragValue::new(&mut st.lace.spec.seed).speed(1.0));
        });
        ui.add(egui::Slider::new(&mut st.lace.spec.humanize, 0.0..=1.0).text("mão"));
        ui.add_space(6.0);

        kit::section(ui, "os fios", p);
        ui.add(egui::Slider::new(&mut st.lace.spec.thread_mm, 0.08..=0.9).text("fio mm"));
        ui.add(egui::Slider::new(&mut st.lace.spec.cordonnet_mm, 0.2..=2.2).text("cordonnet mm"));
        if !matches!(st.lace.spec.ground, Ground::Bars | Ground::None) {
            ui.add(
                egui::Slider::new(&mut st.lace.spec.ground_step_mm, 3.0..=16.0).text("malha mm"),
            );
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut st.lace.spec.picot, "picô");
            ui.checkbox(&mut st.lace.spec.border, "borda");
            ui.checkbox(&mut st.lace.spec.show_cloth, "pano");
        });
        ui.add(egui::Slider::new(&mut st.lace.spec.sides, 3..=7).text("lados do fio"));
        ui.add_space(6.0);

        kit::section(ui, "o tecido", p);
        ui.horizontal_wrapped(|ui| {
            for f in Fabric::ALL {
                if kit::chip(ui, None, f.label(), st.lace.spec.fabric == f, p).clicked()
                    && st.lace.spec.fabric != f
                {
                    st.lace.spec.fabric = f;
                    st.lace.spec.apply_fabric_drape();
                }
            }
        });
        ui.label(
            egui::RichText::new(st.lace.spec.fabric.note())
                .size(10.5)
                .color(p.faint),
        );
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("cor").size(11.0).color(p.muted));
            color_button(ui, &mut st.lace.spec.cloth_color);
            ui.label(
                egui::RichText::new(format!(
                    "rigidez {:.0}% · brilho {:.0}% · opacidade {:.0}%",
                    st.lace.spec.fabric.stiffness() * 100.0,
                    st.lace.spec.fabric.sheen() * 100.0,
                    st.lace.spec.fabric.opacity() * 100.0
                ))
                .size(9.5)
                .color(p.faint),
            );
        });
        ui.add_space(6.0);

        kit::section(ui, "a dobra", p);
        ui.horizontal_wrapped(|ui| {
            for d in Drape::ALL {
                if kit::chip(ui, None, d.label(), st.lace.spec.drape == d, p).clicked() {
                    st.lace.spec.drape = d;
                }
            }
        });
        ui.label(
            egui::RichText::new(st.lace.spec.drape.note())
                .size(10.5)
                .color(p.faint),
        );
        ui.add(egui::Slider::new(&mut st.lace.spec.fold_amp_mm, 0.0..=55.0).text("amplitude mm"));
        ui.add(egui::Slider::new(&mut st.lace.spec.fold_freq, 0.3..=7.0).text("frequência"));
        ui.add(egui::Slider::new(&mut st.lace.spec.sag_mm, 0.0..=90.0).text("caimento mm"));
        ui.add(egui::Slider::new(&mut st.lace.spec.twist, -1.2..=1.2).text("torção"));
        if st.lace.spec.drape == Drape::Body {
            ui.add(
                egui::Slider::new(&mut st.lace.spec.wrap_deg, 50.0..=165.0).text("envoltório °"),
            );
        }
        ui.add_space(6.0);

        kit::section(ui, "a cor do fio", p);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("fio").size(11.0).color(p.muted));
            color_button(ui, &mut st.lace.spec.thread_color);
            ui.add_space(4.0);
            for (name, c) in lace::THREAD_COLORS {
                if swatch(ui, c, p).on_hover_text(name).clicked() {
                    st.lace.spec.thread_color = c;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("pano").size(11.0).color(p.muted));
            for (name, c) in lace::CLOTH_COLORS {
                if swatch(ui, c, p).on_hover_text(name).clicked() {
                    st.lace.spec.cloth_color = c;
                }
            }
        });
        ui.add_space(8.0);

        if kit::quiet(ui, Some(crate::icons::REFRESH_CW), "restaurar o estilo", p).clicked() {
            let s = st.lace.spec.style;
            let (w, h, seed) = (
                st.lace.spec.width_mm,
                st.lace.spec.height_mm,
                st.lace.spec.seed,
            );
            st.lace.spec = LaceSpec::preset(s);
            st.lace.spec.width_mm = w;
            st.lace.spec.height_mm = h;
            st.lace.spec.seed = seed;
            st.lace.frame();
        }

        if compact {
            ui.add_space(10.0);
            kit::hairline(ui, p);
            self.lace_exports(st, ui, root);
        }

        // receitas guardadas
        ui.add_space(10.0);
        kit::section(ui, "receitas no cofre", p);
        if st.lace.recipes.is_empty() {
            ui.label(
                egui::RichText::new("nenhuma .renda.json ainda")
                    .size(10.5)
                    .color(p.faint),
            );
        } else {
            egui::ComboBox::from_id_salt("lace-recipes")
                .width(230.0)
                .selected_text("abrir uma receita")
                .show_ui(ui, |ui| {
                    for r in st.lace.recipes.clone() {
                        let name = r
                            .rsplit('/')
                            .next()
                            .unwrap_or(&r)
                            .trim_end_matches(".renda.json")
                            .to_string();
                        if ui.selectable_label(false, name).clicked() {
                            if let Err(e) = st.lace.open(root, &r) {
                                st.lace.status = e;
                            }
                        }
                    }
                });
        }
        ui.add_space(10.0);
        ui.label(egui::RichText::new("A mesma receita e a mesma semente dão sempre o mesmo desenho. O botão direito gira a câmera; a roda aproxima; o duplo clique enquadra.").size(10.0).color(p.faint));
    }

    fn lace_art_controls(&mut self, st: &mut Studio, ui: &mut egui::Ui, root: &Path) {
        let p = self.palette;
        kit::section(ui, "sobre a arte", p);
        if let Some(art) = st.lace.art.as_ref() {
            ui.label(
                egui::RichText::new(format!("{} · {} × {}", art.name, art.w, art.h))
                    .size(10.5)
                    .color(p.muted),
            );
        }
        if kit::button(ui, Some(crate::icons::IMAGE), "abrir desenho…", p).clicked() {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("imagens", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
            {
                let ctx = ui.ctx().clone();
                if let Err(e) = st.lace.open_art(&ctx, f) {
                    st.lace.status = e;
                }
            }
        }
        if st.lace.art.is_some() {
            ui.add(egui::Slider::new(&mut st.lace.art_opacity, 0.05..=1.0).text("opacidade"));
            ui.horizontal_wrapped(|ui| {
                if kit::button(ui, Some(crate::icons::SAVE), "aplicar no desenho", p).clicked() {
                    match st.lace.apply_art(root, false) {
                        Ok(_) => {
                            if let Some(v) = self.vault.as_mut() {
                                v.rescan();
                            }
                            st.lace.refresh(root);
                        }
                        Err(e) => st.lace.status = e,
                    }
                }
                if kit::quiet(ui, Some(crate::icons::DOWNLOAD), "overlay PNG", p).clicked() {
                    match st.lace.apply_art(root, true) {
                        Ok(_) => {
                            if let Some(v) = self.vault.as_mut() {
                                v.rescan();
                            }
                            st.lace.refresh(root);
                        }
                        Err(e) => st.lace.status = e,
                    }
                }
            });
            if kit::quiet(ui, Some(crate::icons::X), "remover desenho", p).clicked() {
                st.lace.art = None;
                st.lace.art_drag = None;
            }
            if !st.lace.status.is_empty() {
                ui.label(
                    egui::RichText::new(&st.lace.status)
                        .size(9.5)
                        .color(p.muted),
                );
            }
            ui.add_space(2.0);
            ui.label(egui::RichText::new("A sobreposição sai no mesmo tamanho do desenho, com alfa, pronta para colar em qualquer app; o composto já sai com a renda queimada no PNG.").size(9.5).color(p.faint));
        } else {
            ui.label(egui::RichText::new("Abra o desenho do personagem e arraste os quatro cantos da renda sobre a roupa. A prévia mostra a textura em perspectiva.").size(10.0).color(p.faint));
        }
        ui.add_space(4.0);
        kit::hairline(ui, p);
        ui.add_space(4.0);
    }

    fn lace_viewport(&mut self, st: &mut Studio, ui: &mut egui::Ui, rect: egui::Rect) {
        let p = self.palette;
        let painter = ui.painter_at(rect);
        // fundo de estúdio
        let top = egui::Color32::from_rgb(15, 17, 22);
        let bottom = egui::Color32::from_rgb(26, 28, 34);
        let mut bg = egui::Mesh::default();
        bg.colored_vertex(rect.left_top(), top);
        bg.colored_vertex(rect.right_top(), top);
        bg.colored_vertex(rect.right_bottom(), bottom);
        bg.colored_vertex(rect.left_bottom(), bottom);
        bg.add_triangle(0, 1, 2);
        bg.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(bg));

        let resp = ui.interact(
            rect,
            egui::Id::unique("lace-viewport"),
            egui::Sense::click_and_drag(),
        );
        if st.lace.view != View::Art {
            if resp.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.0 {
                    st.lace.dist = (st.lace.dist * (1.0 - scroll * 0.0015)).clamp(20.0, 4000.0);
                }
            }
            if resp.dragged() {
                let d = resp.drag_delta();
                st.lace.yaw -= d.x * 0.008;
                st.lace.pitch = (st.lace.pitch + d.y * 0.008).clamp(-1.35, 1.35);
            }
            if resp.double_clicked() {
                st.lace.frame();
            }
        } else {
            if st.lace.art.is_none() {
                if let Some(path) = st.lace.pending_art.take() {
                    if let Err(e) = st.lace.open_art(ui.ctx(), path) {
                        st.lace.status = e;
                    }
                }
            }
            st.lace.ensure_lace_texture(ui.ctx());
            if st.lace.art.is_some() {
                handle_art_drag(&mut st.lace, &resp, rect);
            }
            if resp.double_clicked() {
                st.lace.art_quad = ART_QUAD;
            }
        }

        let Some(doc) = st.lace.doc.as_ref() else {
            return;
        };
        match st.lace.view {
            View::ThreeD => draw_3d(ui, &painter, rect, doc, &st.lace),
            View::Plan => draw_plan(&painter, rect, doc, p),
            View::Art => draw_art(&painter, rect, doc, &st.lace),
        }

        // etiquetas por cima
        let title = match st.lace.view {
            View::Art => st
                .lace
                .art
                .as_ref()
                .map(|a| format!("sobre a arte · {}", a.name))
                .unwrap_or_else(|| "sobre a arte".into()),
            _ => format!(
                "{} · {} · {}",
                doc.spec.style.label(),
                doc.spec.fabric.label(),
                doc.spec.drape.label()
            ),
        };
        painter.text(
            rect.left_top() + egui::vec2(12.0, 10.0),
            egui::Align2::LEFT_TOP,
            title,
            egui::FontId::proportional(11.5),
            egui::Color32::from_rgba_unmultiplied(230, 230, 235, 220),
        );
        let hint = match st.lace.view {
            View::ThreeD => "arraste para girar · roda aproxima · duplo clique enquadra",
            View::Plan => "planta do rapport em milímetros",
            View::Art => "arraste os quatro cantos para assentar a renda · duplo clique restaura",
        };
        painter.text(
            rect.left_bottom() + egui::vec2(12.0, -10.0),
            egui::Align2::LEFT_BOTTOM,
            hint,
            egui::FontId::proportional(10.0),
            egui::Color32::from_rgba_unmultiplied(170, 175, 185, 180),
        );

        // botões de vista, no canto superior direito
        let ov = egui::Rect::from_min_size(
            rect.right_top() + egui::vec2(-316.0, 8.0),
            egui::vec2(306.0, 30.0),
        );
        painter.rect_filled(ov.expand(5.0), 16.0, egui::Color32::from_black_alpha(105));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(ov)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                if view_chip(ui, "3D", st.lace.view == View::ThreeD).clicked() {
                    st.lace.view = View::ThreeD;
                }
                if view_chip(ui, "plano", st.lace.view == View::Plan).clicked() {
                    st.lace.view = View::Plan;
                }
                if view_chip(ui, "arte", st.lace.view == View::Art).clicked() {
                    st.lace.view = View::Art;
                }
                if kit::quiet(ui, Some(crate::icons::TARGET), "enquadrar", p).clicked() {
                    if st.lace.view == View::Art {
                        st.lace.art_quad = ART_QUAD;
                    } else {
                        st.lace.frame();
                    }
                }
            },
        );
    }

    fn lace_inspector(&mut self, st: &mut Studio, ui: &mut egui::Ui, root: &Path) {
        let p = self.palette;
        ui.add_space(2.0);
        if st.lace.view != View::Art {
            let label = if st.lace.art.is_some() {
                "voltar à arte 2D"
            } else {
                "aplicar sobre um desenho"
            };
            if kit::quiet(ui, Some(crate::icons::IMAGE), label, p).clicked() {
                st.lace.view = View::Art;
            }
            ui.add_space(4.0);
            kit::hairline(ui, p);
        }
        kit::section(ui, "a peça", p);
        if let Some(doc) = st.lace.doc.as_ref() {
            let s = &doc.stats;
            ui.label(
                egui::RichText::new(format!(
                    "{:.0} × {:.0} mm",
                    doc.spec.width_mm, doc.spec.height_mm
                ))
                .font(kit::medium(13.0))
                .color(p.text),
            );
            ui.add_space(3.0);
            for (k, v) in [
                ("fios", format!("{}", s.threads)),
                ("motivos", format!("{}", s.motifs)),
                ("pontos", format!("{}", s.points)),
                ("comprimento", format!("{:.1} m", s.length_mm / 1000.0)),
                ("triângulos", format!("{}", s.triangles)),
                ("ilhas", format!("{}", s.holes)),
                ("geração", format!("{:.0} ms", s.build_ms)),
            ] {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(k).size(10.5).color(p.faint));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(v).size(10.5).color(p.muted));
                    });
                });
            }
        }
        ui.add_space(10.0);
        kit::hairline(ui, p);
        self.lace_exports(st, ui, root);
        ui.add_space(10.0);
        kit::section(ui, "o que é", p);
        ui.label(egui::RichText::new("Renda é fio com buracos desenhados: fundo de tule, motivos, cordonnet, barras e picôs. Aqui o rapport vira geometria sobre um pano com dobras — o OBJ abre no Blender, no Forma ou em qualquer visualizador; o SVG sai em milímetros para laser, bordado ou plotter.").size(10.0).color(p.faint));
        ui.add_space(6.0);
        ui.label(egui::RichText::new("3D: o OBJ é o painel de fios; no Blender/Forma use Shrinkwrap ou Surface Deform para colar na roupa, ou a textura PNG como decal. 2D: a vista arte assenta o padrão sobre o desenho e grava o composto.").size(9.5).color(p.faint));
        ui.add_space(8.0);
        if kit::quiet(ui, Some(crate::icons::INFO), "como usar", p).clicked() {
            st.lace.show_help = !st.lace.show_help;
        }
        if st.lace.show_help {
            ui.label(egui::RichText::new("1. escolha o estilo e o tecido; 2. ajuste as dobras; 3. salve. Cada estilo muda a construção, não só a textura. A semente varia o desenho sem perder a receita.").size(10.0).color(p.faint));
        }
    }

    fn lace_exports(&mut self, st: &mut Studio, ui: &mut egui::Ui, root: &Path) {
        let p = self.palette;
        kit::section(ui, "os arquivos", p);
        ui.add(
            egui::TextEdit::singleline(&mut st.lace.name)
                .desired_width(f32::INFINITY)
                .hint_text("nome da peça"),
        );
        ui.add_space(2.0);
        if kit::primary(ui, "salvar tudo", p).clicked() {
            match st.lace.save(root, Export::All) {
                Ok(s) => {
                    st.lace.status = s;
                    if let Some(v) = self.vault.as_mut() {
                        v.rescan();
                    }
                    st.lace.refresh(root);
                }
                Err(e) => st.lace.status = e,
            }
        }
        ui.horizontal_wrapped(|ui| {
            for (e, label) in [
                (Export::Svg, "SVG"),
                (Export::Obj, "OBJ"),
                (Export::Png, "PNG"),
                (Export::Json, "JSON"),
                (Export::Texture, "textura"),
            ] {
                if kit::quiet(ui, Some(crate::icons::DOWNLOAD), label, p).clicked() {
                    match st.lace.save(root, e) {
                        Ok(s) => {
                            st.lace.status = s;
                            if let Some(v) = self.vault.as_mut() {
                                v.rescan();
                            }
                            st.lace.refresh(root);
                        }
                        Err(err) => st.lace.status = err,
                    }
                }
            }
        });
        if !st.lace.status.is_empty() {
            ui.label(
                egui::RichText::new(&st.lace.status)
                    .size(10.0)
                    .color(p.faint),
            );
        }
        if st.lace.rel.is_some() {
            if kit::quiet(ui, Some(crate::icons::EXTERNAL_LINK), "abrir OBJ no 3D", p)
                .on_hover_text("Abrir o painel no Blender, Forma ou app associado")
                .clicked()
            {
                if let Some(rel) = st.lace.rel.clone() {
                    if let Err(e) = open::that(root.join(&rel)) {
                        st.lace.status = format!("não foi possível abrir o OBJ: {e}");
                    }
                }
            }
        }
        ui.add_space(6.0);
        ui.label(egui::RichText::new("OBJ + MTL levam os materiais (pano, fundo, motivo, cordonnet, barras, picôs). O PNG é uma prévia de estúdio; o SVG é o padrão plano. A textura PNG sai com alfa, para decal/alpha no 3D ou para colar num desenho.").size(9.5).color(p.faint));
    }
}

fn color_button(ui: &mut egui::Ui, c: &mut [u8; 3]) -> bool {
    let mut col = egui::Color32::from_rgb(c[0], c[1], c[2]);
    let r = ui.color_edit_button_srgba(&mut col);
    if r.changed() {
        *c = [col.r(), col.g(), col.b()];
    }
    r.changed()
}

/// Um chip legível sobre o fundo escuro do viewport (o chip da interface é
/// pensado para o papel claro das barras laterais).
fn view_chip(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let fg = if active {
        egui::Color32::from_rgb(24, 27, 34)
    } else {
        egui::Color32::from_rgb(228, 231, 238)
    };
    let fill = if active {
        egui::Color32::from_rgb(228, 231, 238)
    } else {
        egui::Color32::TRANSPARENT
    };
    let r = ui.add(
        egui::Button::new(egui::RichText::new(label).size(11.5).color(fg))
            .fill(fill)
            .stroke(egui::Stroke::new(
                1.0_f32,
                egui::Color32::from_rgb(120, 126, 138),
            ))
            .corner_radius(14.0)
            .min_size(egui::vec2(0.0, 24.0)),
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

fn swatch(ui: &mut egui::Ui, c: [u8; 3], p: crate::theme::Palette) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(17.0, 17.0), egui::Sense::click());
    let col = egui::Color32::from_rgb(c[0], c[1], c[2]);
    ui.painter().rect_filled(rect.shrink(1.5), 4.0, col);
    ui.painter().rect_stroke(
        rect.shrink(1.5),
        4.0,
        egui::Stroke::new(1.0_f32, if r.hovered() { p.text } else { p.border }),
        egui::StrokeKind::Inside,
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/* ─────────────────────────── desenho do viewport ──────────────────────── */

fn draw_3d(ui: &egui::Ui, painter: &egui::Painter, rect: egui::Rect, doc: &LaceDoc, lace: &Lace) {
    let aspect = (rect.width() / rect.height().max(1.0)).clamp(0.2, 4.0);
    let fit = if aspect < 0.78 {
        (0.78 / aspect).powf(0.82)
    } else {
        1.0
    };
    let cam = Cam::new(
        bounds_center(doc),
        lace.yaw,
        lace.pitch,
        lace.dist.max(20.0) * fit,
    );
    let light = Vec3::new(-0.4, 0.62, 0.70).normalized();
    let bg = [0.058, 0.063, 0.080];
    let cloth_base = tint(
        mix(
            rgb(doc.spec.cloth_color),
            bg,
            (1.0 - doc.spec.fabric.opacity()) * 0.34,
        ),
        1.28,
    );
    let sheen = doc.spec.fabric.sheen();
    let mut items: Vec<(f32, egui::Shape)> = Vec::new();

    if doc.spec.show_cloth {
        for f in &doc.cloth.faces {
            let mut pts = Vec::with_capacity(4);
            let mut depth = 0.0;
            let mut n = Vec3::default();
            let mut ok = true;
            for &idx in f {
                let v = doc.cloth.verts[idx as usize];
                match cam.project(v, rect) {
                    Some((q, z)) => {
                        pts.push(q);
                        depth += z;
                    }
                    None => {
                        ok = false;
                        break;
                    }
                }
                n = n.add(doc.cloth.normals[idx as usize]);
            }
            if !ok || pts.len() < 3 {
                continue;
            }
            depth /= f.len() as f32;
            let n = n.normalized();
            let view = cam.eye.sub(doc.cloth.verts[f[0] as usize]).normalized();
            let fres = (1.0 - n.dot(view).abs()).clamp(0.0, 1.0).powf(2.0);
            let shading = 0.52 + 0.58 * n.dot(light).abs();
            let mut c = tint(cloth_base, shading);
            let s = sheen * fres * 0.45;
            c = [c[0] + s * 0.6, c[1] + s * 0.55, c[2] + s * 0.46];
            let col = color(c);
            items.push((
                depth,
                egui::Shape::convex_polygon(pts, col, egui::Stroke::new(0.45_f32, col)),
            ));
        }
    }

    for t in &doc.threads {
        let mut pts = Vec::with_capacity(t.pts.len() + 1);
        let mut depth = 0.0;
        let mut ok = true;
        for v in &t.pts {
            match cam.project(*v, rect) {
                Some((q, z)) => {
                    pts.push(q);
                    depth += z;
                }
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok || pts.len() < 2 {
            continue;
        }
        depth /= t.pts.len() as f32;
        if t.closed {
            pts.push(pts[0]);
        }
        let scale = rect.height() * 0.5 * cam.f / depth.max(1.0);
        let w = if t.kind == lace::ThreadKind::Ground {
            (t.radius * 2.0 * scale).clamp(0.45, 3.2)
        } else {
            (t.radius * 2.0 * scale).clamp(0.55, 6.0)
        };
        let m = Material::from_thread(t.kind);
        let mut base = lace::material_color(&doc.spec, m);
        if t.kind == lace::ThreadKind::Ground {
            base = tint(base, 0.78);
        }
        let col = color(base);
        if !matches!(t.kind, lace::ThreadKind::Ground | lace::ThreadKind::Stitch) {
            let shadow: Vec<egui::Pos2> = pts.iter().map(|q| *q + egui::vec2(1.0, 1.4)).collect();
            items.push((
                depth + 0.002,
                egui::Shape::line(
                    shadow,
                    egui::Stroke::new(w + 0.9, egui::Color32::from_black_alpha(80)),
                ),
            ));
        }
        items.push((depth, egui::Shape::line(pts, egui::Stroke::new(w, col))));
    }

    items.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, shape) in items {
        painter.add(shape);
    }
    let _ = ui;
}

fn draw_plan(painter: &egui::Painter, rect: egui::Rect, doc: &LaceDoc, p: crate::theme::Palette) {
    let spec = &doc.spec;
    let w = spec.width_mm;
    let h = spec.height_mm;
    let pad = 16.0;
    let scale = ((rect.width() - pad * 2.0) / (w + 24.0))
        .min((rect.height() - pad * 2.0) / (h + 24.0))
        .max(0.05);
    let origin = rect.center() - egui::vec2(w * scale * 0.5, h * scale * 0.5);
    let map = |q: Vec2| egui::pos2(origin.x + q.x * scale, origin.y + (h - q.y) * scale);
    let paper = egui::Rect::from_min_size(
        origin + egui::vec2(-7.0 * scale, -7.0 * scale),
        egui::vec2((w + 14.0) * scale, (h + 14.0) * scale),
    );
    painter.rect_filled(paper, 3.0, egui::Color32::from_rgb(244, 242, 236));
    painter.rect_stroke(
        paper,
        3.0,
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(200, 198, 190)),
        egui::StrokeKind::Inside,
    );
    let cloth_rect = egui::Rect::from_min_size(origin, egui::vec2(w * scale, h * scale));
    let cloth = rgb(spec.cloth_color);
    painter.rect_filled(cloth_rect, 0.0, color(mix(cloth, [0.95, 0.94, 0.91], 0.55)));
    // no eyelet a planta mostra os furos do pano
    for hole in &doc.cloth.holes {
        let c = map(hole.center);
        painter.circle_filled(
            c,
            hole.radius * scale,
            egui::Color32::from_rgb(244, 242, 236),
        );
    }
    let mut threads: Vec<&lace::Thread2> = doc.pattern.threads.iter().collect();
    threads.sort_by_key(|t| match t.kind {
        lace::ThreadKind::Ground => 0,
        lace::ThreadKind::Stitch => 1,
        lace::ThreadKind::Bar => 2,
        lace::ThreadKind::HoleRing => 3,
        lace::ThreadKind::Motif => 4,
        lace::ThreadKind::Cordonnet => 5,
        lace::ThreadKind::Picot => 6,
    });
    for t in threads {
        let pts: Vec<egui::Pos2> = t.pts.iter().map(|q| map(*q)).collect();
        if pts.len() < 2 {
            continue;
        }
        let mut pts = pts;
        if t.closed {
            pts.push(pts[0]);
        }
        let m = Material::from_thread(t.kind);
        let width = (doc.spec.thread_radius(t.kind) * 2.0 * scale).clamp(0.35, 5.0);
        painter.add(egui::Shape::line(
            pts,
            egui::Stroke::new(width, color(lace::material_color(&doc.spec, m))),
        ));
    }
    let _ = p;
}

fn art_rect(art: &Art, rect: egui::Rect) -> egui::Rect {
    let pad = 18.0;
    let scale = ((rect.width() - pad * 2.0) / art.w as f32)
        .min((rect.height() - pad * 2.0) / art.h as f32)
        .max(0.01);
    egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(art.w as f32 * scale, art.h as f32 * scale),
    )
}

fn handle_art_drag(lace: &mut Lace, resp: &egui::Response, rect: egui::Rect) {
    let Some(art) = lace.art.as_ref() else { return };
    let ir = art_rect(art, rect);
    let pts: Vec<egui::Pos2> = lace
        .art_quad
        .iter()
        .map(|q| egui::pos2(ir.left() + q[0] * ir.width(), ir.top() + q[1] * ir.height()))
        .collect();
    if resp.drag_started() {
        if let Some(p) = resp.interact_pointer_pos() {
            let mut best: Option<(f32, usize)> = None;
            for (i, q) in pts.iter().enumerate() {
                let d = q.distance(p);
                if d < 26.0 && best.map_or(true, |(bd, _)| d < bd) {
                    best = Some((d, i));
                }
            }
            lace.art_drag = best.map(|(_, i)| i);
        }
    }
    if resp.dragged() {
        if let (Some(i), Some(p)) = (lace.art_drag, resp.interact_pointer_pos()) {
            lace.art_quad[i] = [
                ((p.x - ir.left()) / ir.width()).clamp(0.0, 1.0),
                ((p.y - ir.top()) / ir.height()).clamp(0.0, 1.0),
            ];
        }
    }
    if resp.drag_stopped() {
        lace.art_drag = None;
    }
}

fn draw_art(painter: &egui::Painter, rect: egui::Rect, _doc: &LaceDoc, lace: &Lace) {
    let Some(art) = lace.art.as_ref() else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "abra um desenho no painel à esquerda",
            egui::FontId::proportional(13.0),
            egui::Color32::from_rgba_unmultiplied(180, 185, 195, 200),
        );
        painter.text(
            rect.center() + egui::vec2(0.0, 20.0),
            egui::Align2::CENTER_CENTER,
            "a renda será assentada sobre a roupa do personagem",
            egui::FontId::proportional(10.5),
            egui::Color32::from_rgba_unmultiplied(130, 135, 145, 180),
        );
        return;
    };
    let ir = art_rect(art, rect);
    painter.rect_filled(ir.expand(5.0), 4.0, egui::Color32::from_black_alpha(90));
    painter.image(
        art.tex.id(),
        ir,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
    painter.rect_stroke(
        ir,
        2.0,
        egui::Stroke::new(
            1.0_f32,
            egui::Color32::from_rgba_unmultiplied(180, 185, 200, 90),
        ),
        egui::StrokeKind::Inside,
    );

    let pts: Vec<egui::Pos2> = lace
        .art_quad
        .iter()
        .map(|q| egui::pos2(ir.left() + q[0] * ir.width(), ir.top() + q[1] * ir.height()))
        .collect();
    if let Some(tex) = lace.lace_tex.as_ref() {
        let mut mesh = egui::Mesh::default();
        mesh.texture_id = tex.id();
        let alpha = (lace.art_opacity * 255.0) as u8;
        let uvs = [
            egui::pos2(0.0, 0.0),
            egui::pos2(1.0, 0.0),
            egui::pos2(1.0, 1.0),
            egui::pos2(0.0, 1.0),
        ];
        for (i, p) in pts.iter().enumerate() {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: *p,
                uv: uvs[i],
                color: egui::Color32::from_white_alpha(alpha),
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    }
    // guias do quadrilátero
    let mut outline = pts.clone();
    outline.push(pts[0]);
    painter.add(egui::Shape::line(
        outline,
        egui::Stroke::new(
            1.2_f32,
            egui::Color32::from_rgba_unmultiplied(238, 240, 246, 200),
        ),
    ));
    for (i, p) in pts.iter().enumerate() {
        let active = lace.art_drag == Some(i);
        painter.circle_filled(
            *p,
            if active { 7.0 } else { 5.0 },
            egui::Color32::from_rgb(235, 237, 242),
        );
        painter.circle_stroke(
            *p,
            if active { 7.0 } else { 5.0 },
            egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(30, 34, 42)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renda_salva_obj_svg_png_e_receita_no_cofre() {
        let d = tempfile::tempdir().unwrap();
        let mut l = Lace::default();
        l.name = "teste".into();
        let status = l.save(d.path(), Export::All).unwrap();
        assert!(status.contains("teste.obj"), "{status}");
        let dir = d.path().join("Modelos/Renda");
        for f in [
            "teste.obj",
            "teste.mtl",
            "teste.svg",
            "teste.png",
            "teste.renda.json",
        ] {
            assert!(dir.join(f).is_file(), "faltou {f}");
        }
        assert_eq!(l.rel.as_deref(), Some("Modelos/Renda/teste.obj"));
        let obj = std::fs::read_to_string(dir.join("teste.obj")).unwrap();
        let mesh = techne_core::mesh::Mesh::from_obj(&obj).unwrap();
        assert!(mesh.faces.len() > 10_000);
        let svg = std::fs::read_to_string(dir.join("teste.svg")).unwrap();
        assert!(svg.contains("<svg") && svg.contains("cordonnet"));
        let recipe = std::fs::read_to_string(dir.join("teste.renda.json")).unwrap();
        let spec = LaceSpec::from_json(&recipe).unwrap();
        assert_eq!(spec.style, l.spec.style);
        let (w, h) = image::image_dimensions(dir.join("teste.png")).unwrap();
        assert_eq!((w, h), (1200, 900));
        // reabrir a receita devolve a mesma peça
        l.open(d.path(), "Modelos/Renda/teste.renda.json").unwrap();
        assert_eq!(l.spec.style, Style::Chantilly);
        assert_eq!(l.name, "teste");
    }

    #[test]
    fn a_renda_entra_na_obra_como_produto_3d() {
        let mut l = Lace::default();
        l.rel = Some("Modelos/Renda/teste.obj".into());
        assert_eq!(l.spec.drape, Drape::Curtain);
        assert_eq!(l.spec.fabric, Fabric::Chiffon);
        assert!(l.spec.width_mm > 0.0);
    }
    #[test]
    fn a_renda_assenta_sobre_um_desenho_2d() {
        let d = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let rgba = [30u8, 60, 90, 255].repeat(80 * 120);
        let color = egui::ColorImage::from_rgba_unmultiplied([80, 120], &rgba);
        let tex = ctx.load_texture("arte-teste", color, egui::TextureOptions::LINEAR);
        let mut l = Lace::default();
        l.art = Some(Art {
            path: PathBuf::from("personagem.png"),
            name: "personagem".into(),
            w: 80,
            h: 120,
            rgba,
            tex,
        });
        l.view = View::Art;
        l.art_quad = ART_QUAD;
        l.art_opacity = 0.9;
        let composto = l.apply_art(d.path(), false).unwrap();
        assert!(Path::new(&composto).is_file());
        let img = image::open(&composto).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (80, 120));
        let overlay = l.apply_art(d.path(), true).unwrap();
        let img2 = image::open(&overlay).unwrap().to_rgba8();
        assert!(
            img2.pixels().any(|p| p[3] == 0),
            "o overlay precisa ser transparente"
        );
        assert!(
            img2.pixels().any(|p| p[3] > 0),
            "o overlay precisa ter renda"
        );
        let textura = l.save(d.path(), Export::Texture).unwrap();
        assert!(textura.contains("textura"));
        assert!(d
            .path()
            .join("Modelos/Renda/chantilly-textura.png")
            .is_file());
    }
}
