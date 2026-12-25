//! Visual → retícula: the print filter gallery.
//!
//! A picture from the vault goes through a stack of filters — Photoshop's
//! Halftone Pattern (circle, dot or line, with size, contrast and the ink and
//! paper colours) and Torn Edges (balance, smoothness, contrast, the same two
//! colours) — with a live preview. **aplicar e salvar** writes the result as a
//! new PNG beside the original, and the library picks it up on the next scan.
//!
//! The filters live in `techne_core::halftone`; the cinema studio applies the
//! same ones as layer effects.

use crate::icons;
use crate::kit;
use crate::theme::Palette;
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use techne_core::halftone::{self, Halftone, Pattern, Print, TornEdges};
use techne_core::images::{self, ImageEntry};

const PREVIEW_MAX: u32 = 900;

/// One filter of the gallery: a print and whether it is on.
pub struct Filter {
    pub on: bool,
    pub print: Print,
}

struct Base {
    key: String,
    w: usize,
    h: usize,
    /// The picture's own size, before the preview's reduction.
    full_w: u32,
    full_h: u32,
    rgba: Vec<u8>,
}

/// The gallery's state, kept while the app runs.
pub struct PrintRoom {
    /// The key of the picture being printed.
    pub source: Option<String>,
    pub filters: Vec<Filter>,
    /// The filter whose parameters are open.
    pub sel: usize,
    /// The file name, without the folder.
    pub name: String,
    pub status: String,
    base: Option<Base>,
    tex: Option<egui::TextureHandle>,
    /// Bumped whenever a filter changes; the preview follows it.
    rev: u64,
    shown: u64,
}

impl Default for PrintRoom {
    fn default() -> Self {
        PrintRoom {
            source: None,
            filters: vec![
                Filter {
                    on: true,
                    print: Print::Halftone {
                        settings: Halftone::default(),
                    },
                },
                // the analog pass of the reference sheet: it roughens the
                // screen's boundary but is off until the user asks for it
                Filter {
                    on: false,
                    print: Print::TornEdges {
                        settings: TornEdges::default(),
                    },
                },
            ],
            sel: 0,
            name: String::new(),
            status: String::new(),
            base: None,
            tex: None,
            rev: 1,
            shown: 0,
        }
    }
}

impl PrintRoom {
    /// Points the gallery at a picture (a key of the library).
    pub fn open(&mut self, key: &str) {
        self.source = Some(key.to_string());
        self.base = None;
        self.name = default_name(key);
        self.status.clear();
        self.rev += 1;
    }

    fn prints(&self) -> Vec<Print> {
        self.filters
            .iter()
            .filter(|f| f.on)
            .map(|f| f.print.clone())
            .collect()
    }

    /// The picture, decoded once at preview size.
    fn ensure_base(&mut self, entries: &[ImageEntry]) {
        let Some(key) = self.source.clone() else {
            self.base = None;
            return;
        };
        if self.base.as_ref().is_some_and(|b| b.key == key) {
            return;
        }
        let Some(entry) = entries.iter().find(|e| e.key == key) else {
            self.base = None;
            return;
        };
        match images::open_oriented(Path::new(&entry.abs)) {
            Ok(img) => {
                let (full_w, full_h) = (img.width().max(1), img.height().max(1));
                let img = if full_w.max(full_h) > PREVIEW_MAX {
                    img.thumbnail(PREVIEW_MAX, PREVIEW_MAX)
                } else {
                    img
                };
                let rgba = img.to_rgba8();
                let (w, h) = (rgba.width() as usize, rgba.height() as usize);
                self.base = Some(Base {
                    key,
                    w,
                    h,
                    full_w,
                    full_h,
                    rgba: rgba.into_raw(),
                });
                self.rev += 1;
            }
            Err(e) => {
                self.base = None;
                self.status = format!("Não consegui abrir {}: {e}", entry.name);
            }
        }
    }

    fn ensure_texture(&mut self, ctx: &egui::Context) {
        if self.shown == self.rev {
            return;
        }
        self.shown = self.rev;
        self.tex = None;
        let Some(base) = &self.base else {
            return;
        };
        let mut px = base.rgba.clone();
        // At preview size every length is multiplied by the preview's share
        // of the picture; the save runs at scale 1.
        let scale = base.w as f32 / base.full_w as f32;
        let prints = self.prints();
        halftone::apply_stack(&mut px, base.w, base.h, &prints, scale);
        let ci = egui::ColorImage::from_rgba_unmultiplied([base.w, base.h], &px);
        self.tex = Some(ctx.load_texture(
            format!("print-preview-{}", self.rev),
            ci,
            egui::TextureOptions::LINEAR,
        ));
    }

    /// Draws the gallery and, when **aplicar e salvar** is pressed, writes the
    /// full picture and returns the new file.
    pub fn ui(&mut self, ui: &mut egui::Ui, p: Palette, entries: &[ImageEntry]) -> Option<PathBuf> {
        if self.source.is_none() {
            if let Some(e) = entries.first() {
                self.open(&e.key);
            }
        }
        self.ensure_base(entries);
        let mut saved = None;
        let mut pick: Option<String> = None;
        let mut do_save = false;

        ui.horizontal(|ui| {
            ui.add_space(2.0);
            ui.label(kit::icon(icons::FILTER, 15.0).color(p.muted));
            ui.label(
                RichText::new("retícula e bordas rasgadas")
                    .font(kit::medium(13.5))
                    .color(p.text),
            );
            ui.add_space(10.0);
            let current = self
                .source
                .as_deref()
                .and_then(|k| entries.iter().find(|e| e.key == k))
                .map(|e| e.name.clone())
                .unwrap_or_else(|| "escolha uma imagem".into());
            egui::ComboBox::from_id_salt("print-source")
                .width(220.0)
                .selected_text(truncate(&current, 28))
                .show_ui(ui, |ui| {
                    let mut shown = 0;
                    for e in entries.iter() {
                        if ui
                            .selectable_label(
                                self.source.as_deref() == Some(e.key.as_str()),
                                truncate(&e.name, 48),
                            )
                            .clicked()
                        {
                            pick = Some(e.key.clone());
                            ui.close();
                        }
                        shown += 1;
                        if shown >= 300 {
                            break;
                        }
                    }
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::primary_icon(ui, icons::SAVE, "aplicar e salvar", p).clicked() {
                    do_save = true;
                }
                ui.add_space(6.0);
                let name = ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .hint_text("nome do arquivo")
                        .desired_width(190.0),
                );
                if name.changed() {
                    self.status.clear();
                }
            });
        });
        if do_save {
            saved = self.save(entries);
        }
        if let Some(key) = pick {
            self.open(&key);
        }
        if let Some(path) = &saved {
            self.status = format!("Salvo em {}", path.display());
        }
        if self.base.is_none() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(kit::icon(icons::IMAGE, 30.0).color(p.faint));
                ui.add_space(10.0);
                if self.status.is_empty() {
                    ui.label(
                        RichText::new(
                            "Nenhuma imagem na biblioteca. Salve uma no cofre para começar.",
                        )
                        .size(12.5)
                        .color(p.faint),
                    );
                } else {
                    ui.label(RichText::new(&self.status).size(12.0).color(p.muted));
                }
            });
            return saved;
        }
        self.ensure_texture(ui.ctx());

        ui.add_space(8.0);
        let full = ui.available_rect_before_wrap();
        let panel_w = 322.0_f32.min(full.width() * 0.42);
        let stage = egui::Rect::from_min_max(
            full.min,
            egui::pos2(
                (full.max.x - panel_w - 10.0).max(full.min.x + 80.0),
                full.max.y,
            ),
        );
        let panel = egui::Rect::from_min_max(egui::pos2(stage.max.x + 10.0, full.min.y), full.max);
        ui.painter().rect_filled(stage, 10.0, p.bg_secondary);
        if let Some(tex) = &self.tex {
            let size = tex.resolution_vec2();
            let room = stage.shrink(16.0);
            let fit = (room.width() / size.x).min(room.height() / size.y);
            let dst = egui::Rect::from_center_size(room.center(), size * fit);
            ui.painter().image(
                tex.id(),
                dst,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        // a quiet label with the preview's resolution and the picture's own
        if let Some(b) = &self.base {
            let saved_txt = format!(
                "prévia {} × {} · original {} × {}",
                b.w, b.h, b.full_w, b.full_h
            );
            ui.painter().text(
                egui::pos2(stage.left() + 12.0, stage.bottom() - 8.0),
                egui::Align2::LEFT_BOTTOM,
                saved_txt,
                egui::FontId::proportional(10.0),
                p.faint,
            );
        }

        ui.scope_builder(egui::UiBuilder::new().max_rect(panel), |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.panel_ui(ui, p);
                });
        });
        saved
    }

    fn panel_ui(&mut self, ui: &mut egui::Ui, p: Palette) {
        kit::section(ui, "galeria de filtros", p);
        let mut remove = None;
        let mut move_up = None;
        let mut move_down = None;
        for (i, f) in self.filters.iter_mut().enumerate() {
            let selected = self.sel == i;
            let row = egui::Frame::new()
                .fill(if selected {
                    p.accent_soft
                } else {
                    Color32::TRANSPARENT
                })
                .corner_radius(5.0)
                .inner_margin(egui::Margin {
                    left: 4,
                    right: 4,
                    top: 2,
                    bottom: 2,
                });
            row.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let eye = if f.on { icons::EYE } else { icons::EYE_OFF };
                    if kit::quiet(ui, Some(eye), "", p)
                        .on_hover_text(if f.on { "Desligar" } else { "Ligar" })
                        .clicked()
                    {
                        f.on = !f.on;
                        self.rev += 1;
                    }
                    let name = ui.add(
                        egui::Label::new(
                            RichText::new(truncate(f.print.label(), 18))
                                .size(11.5)
                                .color(if f.on { p.text } else { p.faint }),
                        )
                        .sense(egui::Sense::click()),
                    );
                    if name.clicked() {
                        self.sel = i;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::quiet(ui, Some(icons::X), "", p)
                            .on_hover_text("Tirar da galeria")
                            .clicked()
                        {
                            remove = Some(i);
                        }
                        if kit::quiet(ui, Some(icons::ARROW_DOWN), "", p)
                            .on_hover_text("Descer")
                            .clicked()
                        {
                            move_down = Some(i);
                        }
                        if kit::quiet(ui, Some(icons::ARROW_UP), "", p)
                            .on_hover_text("Subir")
                            .clicked()
                        {
                            move_up = Some(i);
                        }
                    });
                });
            });
        }
        if let Some(i) = remove {
            self.filters.remove(i);
            self.sel = self.sel.min(self.filters.len().saturating_sub(1));
            self.rev += 1;
        }
        if let Some(i) = move_up {
            if i > 0 {
                self.filters.swap(i, i - 1);
                self.sel = i - 1;
                self.rev += 1;
            }
        }
        if let Some(i) = move_down {
            if i + 1 < self.filters.len() {
                self.filters.swap(i, i + 1);
                self.sel = i + 1;
                self.rev += 1;
            }
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if kit::quiet(ui, Some(icons::PLUS), "retícula", p).clicked() {
                let mut h = Halftone::default();
                if let Some((ink, paper)) = self.last_colors() {
                    h.ink = ink;
                    h.paper = paper;
                }
                self.filters.push(Filter {
                    on: true,
                    print: Print::Halftone { settings: h },
                });
                self.sel = self.filters.len() - 1;
                self.rev += 1;
            }
            if kit::quiet(ui, Some(icons::PLUS), "bordas rasgadas", p).clicked() {
                let mut t = TornEdges::default();
                if let Some((ink, paper)) = self.last_colors() {
                    t.ink = ink;
                    t.paper = paper;
                }
                self.filters.push(Filter {
                    on: true,
                    print: Print::TornEdges { settings: t },
                });
                self.sel = self.filters.len() - 1;
                self.rev += 1;
            }
        });

        let Some(f) = self.filters.get_mut(self.sel) else {
            return;
        };
        ui.add_space(10.0);
        match &mut f.print {
            Print::Halftone { settings } => {
                kit::section(ui, "retícula", p);
                ui.label(RichText::new("tipo de padrão").size(10.5).color(p.faint));
                ui.horizontal_wrapped(|ui| {
                    for pattern in Pattern::ALL {
                        if kit::chip(ui, None, pattern.label(), settings.pattern == pattern, p)
                            .clicked()
                        {
                            settings.pattern = pattern;
                            self.rev += 1;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("tamanho").size(11.0).color(p.muted));
                    ui.spacing_mut().slider_width = 150.0;
                    if ui
                        .add(egui::Slider::new(&mut settings.size, 1.0..=64.0))
                        .changed()
                    {
                        self.rev += 1;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("contraste").size(11.0).color(p.muted));
                    ui.spacing_mut().slider_width = 150.0;
                    if ui
                        .add(egui::Slider::new(&mut settings.contrast, 0.0..=100.0))
                        .changed()
                    {
                        self.rev += 1;
                    }
                });
                if colors_ui(ui, p, &mut settings.ink, &mut settings.paper) {
                    self.rev += 1;
                }
            }
            Print::TornEdges { settings } => {
                kit::section(ui, "bordas rasgadas", p);
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("equilíbrio").size(11.0).color(p.muted));
                    ui.spacing_mut().slider_width = 142.0;
                    changed |= ui
                        .add(egui::Slider::new(&mut settings.balance, 0.0..=100.0))
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("suavidade").size(11.0).color(p.muted));
                    ui.spacing_mut().slider_width = 142.0;
                    changed |= ui
                        .add(egui::Slider::new(&mut settings.smoothness, 0.0..=50.0))
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("contraste").size(11.0).color(p.muted));
                    ui.spacing_mut().slider_width = 142.0;
                    changed |= ui
                        .add(egui::Slider::new(&mut settings.contrast, 0.0..=50.0))
                        .changed();
                });
                changed |= colors_ui(ui, p, &mut settings.ink, &mut settings.paper);
                if changed {
                    self.rev += 1;
                }
            }
        }
        ui.add_space(10.0);
        if !self.status.is_empty() {
            ui.label(RichText::new(&self.status).size(10.5).color(p.faint));
        }
        if self.filters.iter().all(|f| !f.on) {
            ui.label(
                RichText::new("todos os filtros estão desligados: a prévia é a imagem original.")
                    .size(10.5)
                    .color(p.faint),
            );
        }
    }

    fn last_colors(&self) -> Option<([f32; 4], [f32; 4])> {
        self.filters.last().map(|f| f.print.colors())
    }

    /// Applies the gallery to the full picture and writes a PNG beside it.
    fn save(&mut self, entries: &[ImageEntry]) -> Option<PathBuf> {
        let key = self.source.clone()?;
        let entry = entries.iter().find(|e| e.key == key)?;
        let img = match images::open_oriented(Path::new(&entry.abs)) {
            Ok(i) => i,
            Err(e) => {
                self.status = format!("Não consegui abrir a imagem: {e}");
                return None;
            }
        };
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        let mut px = rgba.into_raw();
        halftone::apply_stack(&mut px, w, h, &self.prints(), 1.0);
        let src = Path::new(&entry.abs);
        let dir = src.parent()?;
        let mut stem = self.name.trim().trim_end_matches(".png").trim().to_string();
        if stem.is_empty() {
            stem = format!(
                "{} retícula",
                src.file_stem().and_then(|s| s.to_str()).unwrap_or("imagem")
            );
        }
        stem = stem.replace(['/', '\\', ':'], "-");
        let mut path = dir.join(format!("{stem}.png"));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{stem} {n}.png"));
            n += 1;
        }
        match image::save_buffer(&path, &px, w as u32, h as u32, image::ColorType::Rgba8) {
            Ok(()) => {
                self.status = format!("Salvo em {}", path.display());
                Some(path)
            }
            Err(e) => {
                self.status = format!("Não consegui salvar: {e}");
                None
            }
        }
    }
}

fn default_name(key: &str) -> String {
    let stem = Path::new(key)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imagem");
    format!("{stem} retícula")
}

/// The two colour wells of a print filter. Returns whether one changed.
fn colors_ui(ui: &mut egui::Ui, p: Palette, ink: &mut [f32; 4], paper: &mut [f32; 4]) -> bool {
    let mut changed = false;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("tinta").size(11.0).color(p.muted));
        let mut c = egui::Color32::from_rgba_unmultiplied(
            (ink[0] * 255.0) as u8,
            (ink[1] * 255.0) as u8,
            (ink[2] * 255.0) as u8,
            255,
        );
        if ui.color_edit_button_srgba(&mut c).changed() {
            let v = c.to_srgba_unmultiplied();
            *ink = [
                v[0] as f32 / 255.0,
                v[1] as f32 / 255.0,
                v[2] as f32 / 255.0,
                1.0,
            ];
            changed = true;
        }
        ui.add_space(12.0);
        ui.label(RichText::new("papel").size(11.0).color(p.muted));
        let mut c = egui::Color32::from_rgba_unmultiplied(
            (paper[0] * 255.0) as u8,
            (paper[1] * 255.0) as u8,
            (paper[2] * 255.0) as u8,
            255,
        );
        if ui.color_edit_button_srgba(&mut c).changed() {
            let v = c.to_srgba_unmultiplied();
            *paper = [
                v[0] as f32 / 255.0,
                v[1] as f32 / 255.0,
                v[2] as f32 / 255.0,
                1.0,
            ];
            changed = true;
        }
    });
    changed
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut s: String = text.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(name: &str) -> (PathBuf, ImageEntry) {
        let dir = std::env::temp_dir().join(format!("techne-print-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.png"));
        image::RgbaImage::from_fn(64, 48, |x, y| {
            image::Rgba([(x * 4) as u8, (y * 5) as u8, 80, 255])
        })
        .save(&path)
        .unwrap();
        let entry = ImageEntry {
            key: format!("{name}.png"),
            abs: path.to_string_lossy().into_owned(),
            name: format!("{name}.png"),
            folder: String::new(),
            mtime: 0,
            created: 0,
            size: 0,
            width: 64,
            height: 48,
            external: false,
            origin: images::Origin::Vault,
        };
        (dir, entry)
    }

    #[test]
    fn the_gallery_saves_the_print_beside_the_picture() {
        let (dir, entry) = picture("retinula");
        let entries = vec![entry.clone()];
        let mut room = PrintRoom::default();
        room.open(&entry.key);
        room.name = "retícula de teste".into();
        room.filters[1].on = true;
        let out = room.save(&entries).expect("the print should be saved");
        assert!(out.exists(), "{}", out.display());
        assert_eq!(
            out.file_name().and_then(|n| n.to_str()),
            Some("retícula de teste.png")
        );
        let printed = image::open(&out).unwrap().to_rgba8();
        assert_eq!(printed.dimensions(), (64, 48));
        let source = image::open(&entry.abs).unwrap().to_rgba8();
        assert_ne!(
            printed.as_raw(),
            source.as_raw(),
            "the print must change the picture"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_gallery_draws_its_preview_and_its_panel() {
        let (dir, entry) = picture("previa");
        let entries = vec![entry.clone()];
        let mut room = PrintRoom::default();
        room.open(&entry.key);
        let ctx = egui::Context::default();
        let p = crate::theme::Palette::new(&crate::config::Appearance::default());
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 760.0));
        crate::testutil::run_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| {
                let _ = room.ui(ui, p, &entries);
            },
        );
        assert!(room.base.is_some());
        assert!(room.tex.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
