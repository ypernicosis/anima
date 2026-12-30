//! Capa: the book's open cover as a native editorial screen. The left column
//! edits the cover's text, art, colour, paper, binding and spine (with a page
//! simulation); the stage shows the real 3D book and the open cover rendered in
//! the background by the same typeset engine used for export. The layer
//! compositor is embedded for full control over every layer.

use super::style;
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::sc::compositor::{Compositor, Event};
use crate::sc::library::Cx;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke,
};
use serde_json::{json, Value as Json};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};
use techne_core::scriptorium::book::{self, Book, PAPERS};
use techne_core::scriptorium::capa::{self, CoverPics};
use techne_core::typeset::compose::{self, Env};
use techne_core::typeset::raster;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CoverView {
    Book3D,
    Open,
    Both,
}

pub struct CoverState {
    pub dirty: bool,
    loaded: bool,
    model: Json,
    edited: Option<Instant>,
    want_at: Option<Instant>,
    job: Option<Receiver<(String, egui::ColorImage)>>,
    tex: Option<(String, egui::TextureHandle)>,
    shown_key: String,
    images_open: bool,
    image_filter: String,
    out: Option<Receiver<Result<PathBuf, String>>>,
    sim_on: bool,
    sim_pages: usize,
    view: CoverView,
    guides: bool,
    yaw: f32,
    pitch: f32,
    edit: Option<Compositor>,
}

#[cfg(test)]
impl CoverState {
    /// For the visual QA fixture: preview 1200 pages even with a manual spine.
    pub(super) fn simular_paginas_para_teste(&mut self, pages: usize) {
        self.sim_on = true;
        self.sim_pages = pages.clamp(16, 1200);
    }
}

impl Default for CoverState {
    fn default() -> CoverState {
        CoverState {
            dirty: false,
            loaded: false,
            model: Json::Null,
            edited: None,
            want_at: None,
            job: None,
            tex: None,
            shown_key: String::new(),
            images_open: false,
            image_filter: String::new(),
            out: None,
            sim_on: false,
            sim_pages: 0,
            view: CoverView::Both,
            guides: true,
            yaw: 32.0,
            pitch: -6.0,
            edit: None,
        }
    }
}

fn image_path(p: &str) -> bool {
    let l = p.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg", ".clip"]
        .iter()
        .any(|e| l.ends_with(e))
}

fn layer<'a>(model: &'a Json, id: &str) -> Option<&'a Json> {
    model["camadas"]
        .as_array()?
        .iter()
        .find(|l| l["id"] == id)
}

fn has_layer(model: &Json, id: &str) -> bool {
    layer(model, id).is_some()
}

fn layer_text(model: &Json, id: &str) -> String {
    layer(model, id)
        .and_then(|l| l["texto"].as_str())
        .unwrap_or("")
        .to_string()
}

fn set_layer_text(model: &mut Json, id: &str, text: String) -> bool {
    let Some(arr) = model["camadas"].as_array_mut() else {
        return false;
    };
    let Some(l) = arr.iter_mut().find(|l| l["id"] == id) else {
        return false;
    };
    if l["texto"] == Json::String(text.clone()) {
        return false;
    }
    l["texto"] = json!(text);
    true
}

fn cover_image(model: &Json) -> String {
    layer(model, "arte-capa")
        .and_then(|l| l["img"].as_str())
        .unwrap_or("")
        .to_string()
}

fn set_cover_image(model: &mut Json, img: String) -> bool {
    let Some(arr) = model["camadas"].as_array_mut() else {
        return false;
    };
    if let Some(l) = arr.iter_mut().find(|l| l["id"] == "arte-capa") {
        if l["img"] == Json::String(img.clone()) {
            return false;
        }
        l["img"] = json!(img);
        return true;
    }
    arr.insert(
        0,
        json!({
            "t": "imagem", "id": "arte-capa", "zona": "capa",
            "x": 0, "y": 0, "w": 100, "h": 100, "sangria": true, "img": img
        }),
    );
    true
}

/// Rounds a page count to the slider's four-page step.
fn q4(n: usize) -> usize {
    ((n.max(16) as f32 / 4.0).round() as usize * 4).clamp(16, 1200)
}

fn shown_pages(sim_on: bool, sim_pages: usize, real: usize) -> usize {
    if sim_on {
        if sim_pages == 0 {
            q4(real)
        } else {
            sim_pages.clamp(16, 1200)
        }
    } else {
        real
    }
}

/// The model used to draw the preview. While a page simulation is active the
/// spine is always calculated from the simulated page count, even if the saved
/// model uses a manual spine. Export keeps using the saved model.
fn preview_model(model: &Json, sim_on: bool) -> Json {
    let mut m = model.clone();
    if sim_on {
        m["lombadaAuto"] = json!(true);
    }
    m
}

/// The open-cover environment for the preview (3D book, open cover, texture,
/// header and controls).
fn preview_env(model: &Json, cfg: &Json, sim_on: bool, sim_pages: usize, real_pages: usize) -> Env {
    let m = preview_model(model, sim_on);
    compose::cover_env(&m, cfg, shown_pages(sim_on, sim_pages, real_pages))
}

fn shade(c: Color32, f: f32) -> Color32 {
    let m = |v: u8| (v as f32 * f).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

fn ink_on(bg: Color32) -> Color32 {
    let l = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if l > 148.0 {
        Color32::from_rgb(0x1b, 0x18, 0x15)
    } else {
        style::paper()
    }
}

fn fmt_mm(v: f32) -> String {
    format!("{v:.1}").replace('.', ",")
}

impl App {
    fn cover_pages(&mut self, b: &Book) -> (usize, bool) {
        let cfg = book::layout(b);
        let exact = self.sc.as_ref().and_then(|s| {
            s.settings
                .data
                .get("pageCounts")
                .and_then(|pc| pc.get(&b.path))
                .and_then(|v| v.as_u64())
                .map(|n| n as usize)
        });
        let words = self
            .letter_book(&b.path)
            .map(|(_, s)| s.words as i64)
            .unwrap_or(0);
        let pages = exact.unwrap_or_else(|| capa::estimate_pages(words, &cfg));
        (pages.max(16), exact.is_some())
    }

    pub(super) fn letter_save_cover(&mut self, st: &mut Studio) {
        let (book, model) = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            if !ws.cover.dirty {
                return;
            }
            (ws.book.clone(), ws.cover.model.clone())
        };
        let Some((b, _)) = self.letter_book(&book) else {
            return;
        };
        let root = self.vault.as_ref().map(|v| v.root.clone());
        let Some(root) = root else { return };
        let res = {
            let Some(v) = self.vault.as_ref() else { return };
            let Ok(ix) = v.index.read() else { return };
            capa::save(&root, &ix, &b, &model)
        };
        match res {
            Ok(path) => {
                self.letter_written(std::slice::from_ref(&path));
                if let Some(ws) = st.literature.workspace.as_mut() {
                    if ws.book == book {
                        ws.cover.dirty = false;
                    }
                }
            }
            Err(e) => {
                st.toast = Some(format!("Não foi possível salvar a capa: {e}"));
            }
        }
    }

    /// The embedded layer compositor. It draws in the whole tool area and
    /// syncs the model back to the cover state, so the debounced autosave
    /// keeps every change without requiring an explicit save.
    fn cover_editor_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let Some(mut ed) = st
            .literature
            .workspace
            .as_mut()
            .and_then(|w| w.cover.edit.take())
        else {
            return;
        };
        let ev = {
            let App {
                vault,
                sc,
                caches,
                dv_settings,
                music,
                ..
            } = self;
            if let (Some(vault), Some(sc)) = (vault.as_ref(), sc.as_mut()) {
                let mut cx = Cx {
                    vault,
                    sc,
                    caches,
                    palette: p,
                    dv: &*dv_settings,
                    music: &*music,
                };
                ed.ui(ui, &mut cx)
            } else {
                ui.label(RichText::new("Cofre fechado.").color(p.faint));
                None
            }
        };
        let mut save_now = false;
        let mut close = false;
        match ev {
            Some(Event::Save) => {
                save_now = true;
            }
            Some(Event::Close) => {
                close = true;
                save_now = true;
            }
            None => {}
        }
        if let Some(ws) = st.literature.workspace.as_mut() {
            if ws.cover.model != ed.model {
                ws.cover.model = ed.model.clone();
                ws.cover.dirty = true;
                ws.cover.edited = Some(Instant::now());
                ws.cover.want_at = Some(Instant::now());
            }
            if close {
                ws.cover.edit = None;
            } else {
                ws.cover.edit = Some(ed);
            }
        }
        let due = st.literature.workspace.as_ref().is_some_and(|w| {
            w.cover.dirty
                && (save_now
                    || w.cover
                        .edited
                        .is_some_and(|t| t.elapsed() >= Duration::from_millis(650)))
        });
        if due {
            self.letter_save_cover(st);
            if let Some(ws) = st.literature.workspace.as_mut() {
                if !ws.cover.dirty {
                    if let Some(ed) = ws.cover.edit.as_mut() {
                        ed.mark_saved();
                    }
                }
            }
        }
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cover.dirty)
        {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
    }

    pub(super) fn cover_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let editing = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cover.edit.is_some());
        if editing {
            self.cover_editor_ui(st, ui);
            return;
        }
        let p = self.palette;
        let book_path = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            ws.book.clone()
        };
        let Some((b, _)) = self.letter_book(&book_path) else {
            ui.label("Livro não encontrado.");
            return;
        };
        let loaded = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cover.loaded);
        if !loaded {
            let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
                return;
            };
            let model = capa::load_or_default(&root, &b);
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cover.model = model;
                ws.cover.loaded = true;
                ws.cover.dirty = false;
                ws.cover.tex = None;
                ws.cover.shown_key.clear();
            }
        }
        let (pages, exact) = self.cover_pages(&b);
        let cfg = book::layout(&b);
        let due = st.literature.workspace.as_ref().is_some_and(|w| {
            w.cover.dirty
                && w.cover
                    .edited
                    .is_some_and(|t| t.elapsed() >= Duration::from_millis(650))
        });
        if due {
            self.letter_save_cover(st);
        }
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cover.dirty)
        {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        let images: Vec<String> = self
            .vault
            .as_ref()
            .map(|v| {
                let mut list: Vec<String> = v
                    .files
                    .iter()
                    .filter(|e| !e.folder && image_path(&e.path))
                    .map(|e| e.path.clone())
                    .collect();
                list.sort();
                list
            })
            .unwrap_or_default();
        let root = self
            .vault
            .as_ref()
            .map(|v| v.root.clone())
            .unwrap_or_default();
        let index = self.vault.as_ref().map(|v| v.index.clone());
        let auto_fundo = compose::default_cover(&b.title, &b.author, &b.color, "")["fundo"]
            .as_str()
            .unwrap_or("#14262a")
            .to_string();

        let mut save_clicked = false;
        let mut export: Option<bool> = None; // Some(pdf) = export
        let mut open_editor = false;
        let mut changed = false;
        let mut toast: Option<String> = None;
        let mut export_done: Option<Result<PathBuf, String>> = None;

        {
            let Some(ws) = st.literature.workspace.as_mut() else {
                return;
            };
            let CoverState {
                dirty,
                model,
                edited,
                want_at,
                job,
                tex,
                shown_key,
                images_open,
                image_filter,
                out,
                sim_on,
                sim_pages,
                view,
                guides,
                yaw,
                pitch,
                ..
            } = &mut ws.cover;

            if out.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(120));
                let recv = out.as_ref().map(|rx| rx.try_recv());
                match recv {
                    Some(Ok(res)) => {
                        *out = None;
                        export_done = Some(res);
                    }
                    Some(Err(TryRecvError::Disconnected)) => {
                        *out = None;
                        toast = Some("Não foi possível exportar a capa.".into());
                    }
                    _ => {}
                }
            }

            let cur_pages = shown_pages(*sim_on, *sim_pages, pages);
            let spin = fmt_mm(preview_env(model, &cfg, *sim_on, *sim_pages, pages).spine);
            let avail_w = ui.available_width();
            let room = (avail_w - 320.0).max(160.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.allocate_ui_with_layout(
                    vec2(room, 48.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(room);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new("Capa").font(kit::serif(24.0)).color(p.text));
                        let mut sub = egui::text::LayoutJob::default();
                        sub.append(
                            &b.title,
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::proportional(11.5),
                                color: p.faint,
                                ..Default::default()
                            },
                        );
                        let rest = if *sim_on {
                            format!(
                                "  ·  simulação de {cur_pages} p.  ·  lombada {spin} mm  ·  o PDF usa {pages} p."
                            )
                        } else {
                            format!(
                                "  ·  capa aberta  ·  lombada {spin} mm  ·  {cur_pages} páginas{}",
                                if exact { "" } else { " (estimativa)" }
                            )
                        };
                        sub.append(
                            &rest,
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::monospace(11.5),
                                color: p.faint,
                                ..Default::default()
                            },
                        );
                        sub.wrap = egui::text::TextWrapping::truncate_at_width(room);
                        ui.add(egui::Label::new(sub));
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let busy = out.is_some();
                    if ui
                        .add_enabled_ui(!busy, |ui| {
                            kit::button(ui, Some(icons::FILE_DOWN), "PDF", p)
                        })
                        .inner
                        .on_hover_text("A capa aberta em PDF, com sangria")
                        .clicked()
                    {
                        export = Some(true);
                    }
                    if ui
                        .add_enabled_ui(!busy, |ui| {
                            kit::button(ui, Some(icons::IMAGE_DOWN), "PNG", p)
                        })
                        .inner
                        .on_hover_text("A frente da capa em PNG")
                        .clicked()
                    {
                        export = Some(false);
                    }
                    style::save_state(ui, *dirty, p);
                    if ui
                        .add_enabled_ui(*dirty, |ui| {
                            kit::quiet(ui, Some(icons::CHECK), "salvar", p)
                        })
                        .inner
                        .on_hover_text("Salvar agora (⌘S)")
                        .clicked()
                    {
                        save_clicked = true;
                    }
                });
            });
            ui.add_space(12.0);

            let total_w = ui.available_width();
            let avail_h = ui.available_height().max(160.0);
            let controls_w = 316.0f32
                .min((total_w * 0.4).max(272.0))
                .min((total_w - 240.0).max(220.0));
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                // ── controls ───────────────────────────────────────────
                ui.allocate_ui_with_layout(
                    vec2(controls_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(controls_w);
                        ui.set_height(avail_h);
                        egui::ScrollArea::vertical()
                            .id_salt("letter-cover-controls")
                            .auto_shrink([false, false])
                            .max_height(avail_h)
                            .show(ui, |ui| {
                                ui.set_width(controls_w);
                                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                ui.spacing_mut().interact_size.y = 32.0;
                                cover_controls(
                                    ui,
                                    p,
                                    model,
                                    &cfg,
                                    &b,
                                    pages,
                                    &auto_fundo,
                                    &images,
                                    dirty,
                                    images_open,
                                    image_filter,
                                    sim_on,
                                    sim_pages,
                                    &mut changed,
                                    &mut open_editor,
                                );
                                ui.add_space(16.0);
                            });
                    },
                );
                let r = ui.available_rect_before_wrap();
                ui.painter().vline(
                    r.left() + 12.0,
                    r.y_range(),
                    Stroke::new(1.0_f32, p.border),
                );
                ui.add_space(24.0);

                // ── stage: 3D book + real open cover ───────────────────
                let sw = ui.available_width().max(120.0);
                ui.allocate_ui_with_layout(
                    vec2(sw, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(sw);
                        ui.set_height(avail_h);
                        let (stage_rect, _) = ui.allocate_exact_size(vec2(sw, avail_h), Sense::hover());
                        ui.painter().rect_filled(stage_rect, 8.0, p.bg_secondary);
                        ui.painter().rect_stroke(
                            stage_rect,
                            8.0,
                            Stroke::new(1.0_f32, p.border),
                            egui::StrokeKind::Inside,
                        );
                        let inner = stage_rect.shrink(12.0);
                        if inner.width() < 24.0 || inner.height() < 24.0 {
                            return;
                        }
                        let cur_pages = shown_pages(*sim_on, *sim_pages, pages);
                        let preview = preview_model(model, *sim_on);
                        let env = compose::cover_env(&preview, &cfg, cur_pages);
                        let b2 = env.bleed;
                        let tw_env = (env.w + 2.0 * b2).max(1.0);
                        let th_env = (env.h + 2.0 * b2).max(1.0);
                        let ppp = ui.ctx().pixels_per_point();
                        let z_est = (((sw * 0.72) / tw_env)
                            .min((avail_h * 0.42) / th_env))
                            .max(0.35);
                        let ppm = ((((z_est * ppp * 1.5).clamp(1.5, 6.0)) * 4.0).round() / 4.0)
                            .max(1.5);
                        let key = format!("{}|{}|{}|{:.2}", &preview, cfg, cur_pages, ppm);

                        if !cfg!(test) {
                            if *shown_key != key && want_at.is_none() {
                                *want_at = Some(Instant::now());
                            }
                            if job.is_some() || want_at.is_some() {
                                ui.ctx().request_repaint_after(Duration::from_millis(130));
                            }
                            let want_spawn = want_at
                                .is_some_and(|t| t.elapsed() >= Duration::from_millis(120))
                                && job.is_none()
                                && *shown_key != key;
                            if want_spawn {
                                let m2 = preview.clone();
                                let cfg2 = cfg.clone();
                                let from = b.path.clone();
                                let root2 = root.clone();
                                let index2 = index.clone();
                                let (tx, rx) = mpsc::channel();
                                let key2 = key.clone();
                                if let Some(idx) = index2 {
                                    std::thread::spawn(move || {
                                        let db = crate::fonts::book_fonts();
                                        let env2 = compose::cover_env(&m2, &cfg2, cur_pages);
                                        let img = {
                                            let Ok(ix) = idx.read() else {
                                                return;
                                            };
                                            let pics = CoverPics::load(&root2, &ix, &from, &m2);
                                            let page = capa::page(&m2, &env2, &db, &pics);
                                            let (w, h, px) =
                                                raster::render(&page, &db, &pics.pics.list, ppm);
                                            egui::ColorImage::from_rgba_unmultiplied(
                                                [w as usize, h as usize],
                                                &px,
                                            )
                                        };
                                        let _ = tx.send((key2, img));
                                    });
                                    *job = Some(rx);
                                }
                                *want_at = None;
                                *shown_key = key.clone();
                            }
                            if job.is_some() {
                                ui.ctx().request_repaint_after(Duration::from_millis(80));
                                let recv = job.as_ref().map(|rx| rx.try_recv());
                                match recv {
                                    Some(Ok((k, img))) => {
                                        let t = ui.ctx().load_texture(
                                            "letter-cover-preview",
                                            img,
                                            egui::TextureOptions::LINEAR,
                                        );
                                        *tex = Some((k, t));
                                        *job = None;
                                    }
                                    Some(Err(TryRecvError::Disconnected)) => {
                                        *job = None;
                                        shown_key.clear();
                                        *want_at = Some(Instant::now());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        let matching = if cfg!(test) {
                            None
                        } else {
                            tex.as_ref()
                                .and_then(|(k, t)| (k == &key).then_some(t.id()))
                        };
                        let drawing = !cfg!(test) && (job.is_some() || want_at.is_some());
                        let stage_id = "letter-cover-stage";
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(inner)
                                .id_salt(stage_id)
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                            |ui| {
                                ui.set_width(inner.width());
                                ui.set_height(inner.height());
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                                    let sel = match *view {
                                        CoverView::Book3D => 0,
                                        CoverView::Open => 1,
                                        CoverView::Both => 2,
                                    };
                                    if let Some(i) = kit::segmented(
                                        ui,
                                        &[("", "Livro 3D"), ("", "Capa aberta"), ("", "Ambos")],
                                        sel,
                                        p,
                                    ) {
                                        *view = match i {
                                            0 => CoverView::Book3D,
                                            1 => CoverView::Open,
                                            _ => CoverView::Both,
                                        };
                                    }
                                    if kit::chip(ui, Some(icons::RULER), "Guias", *guides, p)
                                        .on_hover_text(
                                            "Guias de corte, sangria, dobras e área de segurança",
                                        )
                                        .clicked()
                                    {
                                        *guides = !*guides;
                                    }
                                    if *view != CoverView::Open
                                        && kit::icon_button(
                                            ui,
                                            icons::ROTATE_CCW,
                                            "Centralizar o livro 3D",
                                            false,
                                            p,
                                        )
                                        .clicked()
                                    {
                                        *yaw = 32.0;
                                        *pitch = -6.0;
                                    }
                                    if drawing {
                                        ui.add(
                                            egui::Spinner::new().size(14.0).color(p.faint),
                                        );
                                    }
                                });
                                ui.add_space(8.0);
                                let body_top = ui.cursor().top().max(inner.top());
                                let body = Rect::from_min_max(
                                    pos2(inner.left(), body_top),
                                    inner.max,
                                );
                                if body.height() < 16.0 || body.width() < 16.0 {
                                    return;
                                }
                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(body)
                                        .id_salt("letter-cover-body")
                                        .layout(egui::Layout::top_down(egui::Align::Min)),
                                    |ui| {
                                        ui.set_width(body.width());
                                        ui.set_height(body.height());
                                        let gap = 12.0f32;
                                        let view_now = *view;
                                        let (top_rect, bottom_rect) = match view_now {
                                            CoverView::Book3D => (Some(body), None),
                                            CoverView::Open => (None, Some(body)),
                                            CoverView::Both => {
                                                let bh = body.height();
                                                let top_h = if bh >= 320.0 {
                                                    (bh * 0.40)
                                                        .clamp(140.0, 320.0)
                                                        .min((bh - gap - 150.0).max(100.0))
                                                } else {
                                                    (bh * 0.4).max(0.0)
                                                };
                                                let tr = Rect::from_min_size(
                                                    body.min,
                                                    vec2(body.width(), top_h),
                                                );
                                                let br = Rect::from_min_max(
                                                    pos2(body.left(), tr.bottom() + gap),
                                                    body.max,
                                                );
                                                if br.height() > 16.0 {
                                                    (Some(tr), Some(br))
                                                } else {
                                                    (Some(body), None)
                                                }
                                            }
                                        };
                                        let bg = style::hex_color(
                                            model["fundo"].as_str().unwrap_or(""),
                                        )
                                        .unwrap_or(p.bg_active);
                                        let spine_txt = fmt_mm(env.spine);

                                        if let Some(tr) = top_rect {
                                            let resp = ui.interact(
                                                tr,
                                                ui.id().with("cover-3d"),
                                                Sense::drag(),
                                            );
                                            if resp.dragged() {
                                                let d = resp.drag_delta();
                                                *yaw += d.x * 0.5;
                                                *pitch = (*pitch - d.y * 0.3).clamp(-60.0, 60.0);
                                            }
                                            if resp.hovered() {
                                                ui.ctx().set_cursor_icon(if resp.dragged() {
                                                    egui::CursorIcon::Grabbing
                                                } else {
                                                    egui::CursorIcon::Grab
                                                });
                                            }
                                            let painter = ui.painter_at(tr);
                                            painter.rect_filled(tr, 6.0, p.bg);
                                            painter.rect_stroke(
                                                tr,
                                                6.0,
                                                Stroke::new(1.0_f32, p.border),
                                                egui::StrokeKind::Inside,
                                            );
                                            let area = Rect::from_min_max(
                                                tr.min + vec2(8.0, 6.0),
                                                pos2(tr.right() - 8.0, tr.bottom() - 22.0),
                                            );
                                            draw_book3d(
                                                painter.clone(),
                                                area,
                                                matching,
                                                &env,
                                                *yaw,
                                                *pitch,
                                                p,
                                                bg,
                                            );
                                            let mut cap = String::from("arraste para girar");
                                            if drawing {
                                                cap.push_str("  ·  desenhando a capa…");
                                            }
                                            painter.text(
                                                pos2(tr.center().x, tr.bottom() - 10.0),
                                                Align2::CENTER_CENTER,
                                                cap,
                                                FontId::proportional(11.0),
                                                p.faint,
                                            );
                                        }
                                        if let Some(br) = bottom_rect {
                                            let painter = ui.painter_at(br);
                                            painter.rect_filled(br, 6.0, p.bg);
                                            painter.rect_stroke(
                                                br,
                                                6.0,
                                                Stroke::new(1.0_f32, p.border),
                                                egui::StrokeKind::Inside,
                                            );
                                            let mut cap = format!(
                                                "frente  ·  lombada {spine_txt} mm  ·  contracapa"
                                            );
                                            if drawing {
                                                cap.push_str("  ·  desenhando a capa…");
                                            }
                                            draw_open_cover(
                                                painter,
                                                br.shrink(2.0),
                                                matching,
                                                &env,
                                                &preview,
                                                p,
                                                *guides,
                                                &cap,
                                            );
                                        }
                                    },
                                );
                            },
                        );
                    },
                );
            });

            if changed {
                *dirty = true;
                *edited = Some(Instant::now());
                *want_at = Some(Instant::now());
                ui.ctx().request_repaint_after(Duration::from_millis(150));
            }
        }

        if let Some(res) = export_done {
            match res {
                Ok(path) => {
                    let rel = path
                        .strip_prefix(&root)
                        .map(|_| techne_core::vault::rel_path(&root, &path))
                        .unwrap_or_else(|_| path.display().to_string());
                    self.letter_written(std::slice::from_ref(&rel));
                    toast = Some(format!("Capa salva em {rel}"));
                }
                Err(e) => {
                    toast = Some(format!("Não foi possível exportar a capa: {e}"));
                }
            }
        }
        if save_clicked {
            self.letter_save_cover(st);
        }
        if let Some(pdf) = export {
            if let Some(index) = index.clone() {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    let model = ws.cover.model.clone();
                    let (tx, rx) = mpsc::channel();
                    let root2 = root.clone();
                    let b2 = b.clone();
                    std::thread::spawn(move || {
                        let db = crate::fonts::book_fonts();
                        let r = {
                            let Ok(ix) = index.read() else {
                                let _ = tx.send(Err("Índice do cofre indisponível.".to_string()));
                                return;
                            };
                            if pdf {
                                capa::cover_pdf(&root2, &ix, &b2, &model, &db, pages)
                            } else {
                                capa::front_png(&root2, &ix, &b2, &model, &db, pages, 1800)
                            }
                        };
                        let _ = tx.send(r);
                    });
                    ws.cover.out = Some(rx);
                    ui.ctx().request_repaint_after(Duration::from_millis(120));
                    toast = Some(
                        if pdf {
                            "Gerando a capa aberta em PDF…"
                        } else {
                            "Gerando a frente em PNG…"
                        }
                        .into(),
                    );
                }
            } else {
                toast = Some("Cofre fechado: não foi possível exportar a capa.".into());
            }
        }
        if open_editor {
            if let Some(ws) = st.literature.workspace.as_mut() {
                let model = ws.cover.model.clone();
                let back = std::fs::read_to_string(root.join(&b.path))
                    .map(|t| techne_core::scriptorium::body_section(&t, "Contracapa"))
                    .unwrap_or_default();
                let back = if back.trim().is_empty() {
                    layer_text(&model, "sinopse")
                } else {
                    back
                };
                let comp = Compositor::new(
                    model,
                    true,
                    cfg.clone(),
                    pages,
                    &b.path,
                    &format!("Capa — {}", b.title),
                )
                .with_back_text(back.trim());
                ws.cover.edit = Some(comp);
            }
        }
        if let Some(t) = toast {
            st.toast = Some(t);
        }
    }
}

// ── controls ──────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn cover_controls(
    ui: &mut egui::Ui,
    p: Palette,
    model: &mut Json,
    cfg: &Json,
    b: &Book,
    pages: usize,
    auto_fundo: &str,
    images: &[String],
    dirty: &mut bool,
    images_open: &mut bool,
    image_filter: &mut String,
    sim_on: &mut bool,
    sim_pages: &mut usize,
    changed: &mut bool,
    open_editor: &mut bool,
) {
    let _ = dirty;
    ui.add_space(4.0);
    section_title(ui, p, "Páginas e lombada");
    ui.add_space(8.0);

    let mut sim = *sim_on;
    if toggle_row(ui, p, "Simular outro número de páginas", &mut sim) {
        if sim && *sim_pages == 0 {
            *sim_pages = q4(pages);
        }
        *sim_on = sim;
        ui.ctx().request_repaint_after(Duration::from_millis(40));
    }
    ui.add_space(8.0);

    let cur = shown_pages(*sim_on, *sim_pages, pages);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Páginas na prévia").size(12.0).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{cur} p."))
                    .font(FontId::monospace(12.0))
                    .color(if *sim_on { p.accent_strong } else { p.muted }),
            );
        });
    });
    ui.add_space(4.0);
    let mut v = cur.clamp(16, 1200) as f32;
    let w = (ui.available_width() - 4.0).max(80.0);
    let sr = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = w;
            ui.add(
                egui::Slider::new(&mut v, 16.0..=1200.0)
                    .step_by(4.0)
                    .show_value(false),
            )
        })
        .inner
        .on_hover_text("Arraste para simular outro número de páginas");
    if sr.changed() {
        *sim_on = true;
        *sim_pages = ((v / 4.0).round() as usize * 4).clamp(16, 1200);
        ui.ctx().request_repaint_after(Duration::from_millis(40));
    }
    ui.add_space(8.0);

    let meta = if b.goal > 0 {
        let per = capa::estimate_pages(b.goal, cfg);
        Some(per.div_ceil(2) * 2)
    } else {
        None
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        if kit::chip(ui, None, &format!("Agora · {pages} p."), !*sim_on, p)
            .on_hover_text("O número atual de páginas do livro")
            .clicked()
        {
            *sim_on = false;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        if let Some(proj) = meta {
            if kit::chip(
                ui,
                None,
                &format!("Meta · {proj} p."),
                *sim_on && *sim_pages == proj,
                p,
            )
            .on_hover_text(format!("Projeção pela meta de {} palavras", b.goal))
            .clicked()
            {
                *sim_on = true;
                *sim_pages = proj.clamp(16, 1200);
                ui.ctx().request_repaint_after(Duration::from_millis(40));
            }
        }
        for val in [200usize, 350, 500, 800] {
            if kit::chip(ui, None, &format!("{val} p."), *sim_on && *sim_pages == val, p)
                .clicked()
            {
                *sim_on = true;
                *sim_pages = val;
                ui.ctx().request_repaint_after(Duration::from_millis(40));
            }
        }
    });
    ui.add_space(8.0);

    if *sim_on {
        let cur = shown_pages(*sim_on, *sim_pages, pages);
        egui::Frame::new()
            .fill(p.accent_soft)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Simulação ativa: {cur} páginas. A lombada e a prévia seguem esse número; o PNG e o PDF exportam com as {pages} páginas reais do livro."
                        ))
                        .size(11.5)
                        .color(p.text),
                    )
                    .wrap(),
                );
            });
        ui.add_space(8.0);
    }

    sep_section(ui, p);
    section_title(ui, p, "Livro e acabamento");
    ui.add_space(8.0);

    let paper = model["papel"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_default();
    let book_paper = cfg["papel"].as_str().unwrap_or("polen80");
    let book_paper_label = PAPERS
        .iter()
        .find(|x| x.0 == book_paper)
        .map(|x| x.1)
        .unwrap_or("—");
    let paper_label = if paper.is_empty() {
        format!("Do livro ({book_paper_label})")
    } else {
        PAPERS
            .iter()
            .find(|x| x.0 == paper)
            .map(|x| x.1.to_string())
            .unwrap_or_else(|| paper.clone())
    };
    row_control(ui, p, "Papel", |ui| {
        egui::ComboBox::from_id_salt("letter-cover-paper")
            .width(166.0)
            .selected_text(RichText::new(paper_label).size(12.5))
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(paper.is_empty(), format!("Do livro ({book_paper_label})"))
                    .clicked()
                {
                    model["papel"] = json!("");
                    *changed = true;
                }
                for (k, l, _) in PAPERS.iter() {
                    if ui.selectable_label(paper == *k, *l).clicked() {
                        model["papel"] = json!(k);
                        *changed = true;
                    }
                }
            });
    });

    let mut hard = model["capaDura"].as_bool().unwrap_or(false);
    if toggle_row(ui, p, "Capa dura", &mut hard) {
        model["capaDura"] = json!(hard);
        *changed = true;
    }
    ui.add_space(8.0);

    let cur_shown = shown_pages(*sim_on, *sim_pages, pages);
    let pre_spine = preview_env(model, cfg, *sim_on, *sim_pages, pages).spine;
    let mut auto = model["lombadaAuto"].as_bool().unwrap_or(true);
    if toggle_row(ui, p, "Lombada automática", &mut auto) {
        if !auto && !model["lombada"].is_number() {
            model["lombada"] = json!((pre_spine as f64 * 10.0).round() / 10.0);
        }
        model["lombadaAuto"] = json!(auto);
        *changed = true;
    }
    ui.add_space(8.0);

    if !auto {
        let mut lv = model["lombada"]
            .as_f64()
            .unwrap_or(pre_spine as f64)
            .clamp(2.0, 120.0) as f32;
        let val = format!("{} mm", fmt_mm(lv));
        let locked = *sim_on;
        let manual_changed = ui
            .add_enabled_ui(!locked, |ui| {
                slider_field(ui, p, "Lombada manual (mm)", &val, &mut lv, 2.0, 120.0, 0.5)
            })
            .inner;
        if manual_changed && !locked {
            model["lombada"] = json!(((lv as f64) * 10.0).round() / 10.0);
            *changed = true;
        }
        if locked {
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "Na simulação a lombada é calculada para as {cur_shown} páginas; a manual ({} mm) continua salva para a exportação.",
                        fmt_mm(lv)
                    ))
                    .size(11.5)
                    .color(p.accent_strong),
                )
                .wrap(),
            );
        }
        ui.add_space(8.0);
    }

    let mut ov = model["orelha"].as_f64().unwrap_or(0.0).clamp(0.0, 120.0) as f32;
    let oval = format!("{:.0} mm", ov);
    if slider_field(ui, p, "Orelhas (mm)", &oval, &mut ov, 0.0, 120.0, 1.0) {
        model["orelha"] = json!(ov.round() as i64);
        *changed = true;
    }
    ui.add_space(8.0);

    let eff = preview_env(model, cfg, *sim_on, *sim_pages, pages).spine;
    if !auto && !*sim_on {
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Lombada manual fixa: usada na prévia sem simulação e na exportação.",
                )
                .size(11.5)
                .color(p.faint),
            )
            .wrap(),
        );
        ui.add_space(4.0);
    }
    ui.label(
        RichText::new(format!("Lombada efetiva: {} mm", fmt_mm(eff)))
            .font(FontId::monospace(11.5))
            .color(p.muted),
    );
    ui.add_space(8.0);

    sep_section(ui, p);
    section_title(ui, p, "Texto");
    ui.add_space(8.0);
    text_layer_field(ui, p, model, "titulo", "Título", false, changed);
    text_layer_field(ui, p, model, "autor", "Autor", false, changed);
    text_layer_field(ui, p, model, "sinopse", "Contracapa", true, changed);
    if has_layer(model, "lombada-titulo") {
        text_layer_field(ui, p, model, "lombada-titulo", "Título na lombada", false, changed);
    }
    if has_layer(model, "lombada-autor") {
        text_layer_field(ui, p, model, "lombada-autor", "Autor na lombada", false, changed);
    }

    sep_section(ui, p);
    section_title(ui, p, "Arte e cor");
    ui.add_space(8.0);
    color_row(ui, p, model, "fundo", "Fundo", auto_fundo, changed);
    ui.add_space(8.0);

    let img = cover_image(model);
    ui.label(RichText::new("Arte da frente").size(12.0).color(p.muted));
    ui.add_space(4.0);
    if img.is_empty() {
        ui.label(RichText::new("Sem arte na frente: fundo liso.").size(11.5).color(p.faint));
    } else {
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "Arte: {}",
                    img.rsplit('/').next().unwrap_or(img.as_str())
                ))
                .size(11.5)
                .color(p.text),
            )
            .truncate(),
        )
        .on_hover_text(&img);
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if kit::button(ui, Some(icons::IMAGE), "Escolher arte…", p).clicked() {
            *images_open = !*images_open;
        }
        if !img.is_empty()
            && kit::quiet(ui, Some(icons::X), "remover", p).clicked()
            && set_cover_image(model, String::new())
        {
            *changed = true;
        }
    });
    if *images_open {
        ui.add_space(8.0);
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                kit::search_field(ui, image_filter, "Filtrar imagens do cofre", p);
                ui.add_space(4.0);
                let needle = image_filter.trim().to_lowercase();
                let mut n = 0;
                egui::ScrollArea::vertical()
                    .id_salt("letter-cover-images")
                    .max_height(180.0)
                    .show(ui, |ui| {
                        for path in images {
                            if !needle.is_empty() && !path.to_lowercase().contains(&needle) {
                                continue;
                            }
                            n += 1;
                            if n > 160 {
                                break;
                            }
                            if kit::Row::new(path.as_str())
                                .icon(icons::IMAGE)
                                .selected(img == *path)
                                .show(ui, p)
                                .clicked()
                            {
                                if set_cover_image(model, path.clone()) {
                                    *changed = true;
                                }
                                *images_open = false;
                            }
                        }
                        if n == 0 {
                            ui.label(
                                RichText::new("Nenhuma imagem no cofre.")
                                    .size(11.5)
                                    .color(p.faint),
                            );
                        }
                    });
            });
    }
    ui.add_space(8.0);

    sep_section(ui, p);
    section_title(ui, p, "Camadas");
    ui.add_space(8.0);
    ui.add(
        egui::Label::new(
            RichText::new("Posicione, estilize e adicione elementos na capa aberta.")
                .size(11.5)
                .color(p.muted),
        )
        .wrap(),
    );
    ui.add_space(8.0);
    if kit::button(ui, Some(icons::LAYERS), "Editar camadas…", p)
        .on_hover_text("Abre o compositor de camadas da capa")
        .clicked()
    {
        *open_editor = true;
    }
    ui.add_space(16.0);
    hints_line(ui, p);
}

fn section_title(ui: &mut egui::Ui, p: Palette, title: &str) {
    ui.label(
        RichText::new(title.to_uppercase())
            .font(kit::medium(11.5))
            .color(p.muted),
    );
}

fn sep_section(ui: &mut egui::Ui, p: Palette) {
    ui.add_space(16.0);
    kit::hairline(ui, p);
    ui.add_space(12.0);
}

fn hints_line(ui: &mut egui::Ui, p: Palette) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for (k, l) in [("esc", "estante"), ("⌘S", "salvar")] {
            ui.label(
                RichText::new(format!("{k} {l}"))
                    .font(FontId::monospace(11.0))
                    .color(p.faint),
            );
        }
    });
}

fn row_control(
    ui: &mut egui::Ui,
    p: Palette,
    label: &str,
    control: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.label(RichText::new(label).size(12.5).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
    ui.add_space(8.0);
}

fn toggle_row(ui: &mut egui::Ui, p: Palette, label: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.label(RichText::new(label).size(12.5).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::toggle(ui, value, p).changed() {
                changed = true;
            }
        });
    });
    changed
}

fn slider_field(
    ui: &mut egui::Ui,
    p: Palette,
    label: &str,
    value: &str,
    v: &mut f32,
    min: f32,
    max: f32,
    step: f32,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .font(FontId::monospace(12.0))
                    .color(p.muted),
            );
        });
    });
    ui.add_space(4.0);
    let w = (ui.available_width() - 4.0).max(80.0);
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = w;
        ui.add(
            egui::Slider::new(v, min..=max)
                .step_by(step as f64)
                .show_value(false),
        )
    })
    .inner
    .changed()
}

fn text_layer_field(
    ui: &mut egui::Ui,
    p: Palette,
    model: &mut Json,
    id: &str,
    label: &str,
    multiline: bool,
    changed: &mut bool,
) {
    if !has_layer(model, id) {
        ui.label(RichText::new(label).size(12.0).color(p.muted));
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new("Camada removida — use Editar camadas…")
                    .size(11.5)
                    .color(p.faint),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        return;
    }
    ui.label(RichText::new(label).size(12.0).color(p.muted));
    ui.add_space(4.0);
    let mut v = layer_text(model, id);
    let r = if multiline {
        ui.add(
            egui::TextEdit::multiline(&mut v)
                .desired_width(f32::INFINITY)
                .desired_rows(4)
                .margin(egui::Margin::symmetric(8, 7)),
        )
    } else {
        ui.add(
            egui::TextEdit::singleline(&mut v)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(8, 7)),
        )
    };
    if r.changed() && set_layer_text(model, id, v) {
        *changed = true;
    }
    ui.add_space(8.0);
}

fn color_row(
    ui: &mut egui::Ui,
    p: Palette,
    model: &mut Json,
    key: &str,
    label: &str,
    auto: &str,
    changed: &mut bool,
) {
    let raw = model[key].as_str().unwrap_or("").to_string();
    let cur = if raw.is_empty() {
        auto.to_string()
    } else {
        raw.clone()
    };
    let c = style::hex_color(&cur)
        .or_else(|| style::hex_color(auto))
        .unwrap_or(p.bg_active);
    let mut rgb = [c.r(), c.g(), c.b()];
    let id = ui.make_persistent_id(("letter-cover-hex", key));
    let stored = ui.data(|d| d.get_temp::<String>(id));
    let mut buf = stored.unwrap_or_else(|| cur.clone());
    let differs = raw.is_empty() || !raw.eq_ignore_ascii_case(auto);
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new(label).size(12.5).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::icon_button(ui, icons::ROTATE_CCW, "Voltar à cor padrão", false, p).clicked()
                && differs
            {
                model[key] = json!(auto);
                ch = true;
                ui.data_mut(|d| d.remove::<String>(id));
            }
            let r = ui.add(
                egui::TextEdit::singleline(&mut buf)
                    .desired_width(86.0)
                    .margin(egui::Margin::symmetric(6, 6))
                    .font(FontId::monospace(12.0)),
            );
            if r.changed() {
                let t = buf.trim();
                let hex = if t.starts_with('#') {
                    t.to_string()
                } else {
                    format!("#{t}")
                };
                if style::hex_color(&hex).is_some() && model[key] != json!(hex) {
                    model[key] = json!(hex);
                    ch = true;
                }
                ui.data_mut(|d| d.insert_temp(id, buf.clone()));
            } else if !r.has_focus() {
                ui.data_mut(|d| d.remove::<String>(id));
            }
            if ui
                .color_edit_button_srgb(&mut rgb)
                .on_hover_text("Escolher cor")
                .changed()
            {
                let hex = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
                model[key] = json!(hex);
                ch = true;
                ui.data_mut(|d| d.remove::<String>(id));
            }
        });
    });
    if ch {
        *changed = true;
    }
    ui.add_space(8.0);
}

// ── stage drawing ─────────────────────────────────────────────────────────

/// The book as a box: front, back and spine from the real cover texture; the
/// pages' edges in paper colour; drag to turn. Adapted from the Scriptorium
/// 3D book, with a flat-colour fallback while the texture renders.
#[allow(clippy::too_many_arguments)]
fn draw_book3d(
    painter: egui::Painter,
    stage: Rect,
    tex: Option<egui::TextureId>,
    env: &Env,
    yaw_deg: f32,
    pitch_deg: f32,
    p: Palette,
    fallback_bg: Color32,
) {
    if stage.width() < 24.0 || stage.height() < 24.0 {
        return;
    }
    let (w, h, d) = (env.page_w.max(1.0), env.h.max(1.0), env.spine.max(1.0));
    let k = ((stage.width() * 0.55) / w.max(d)).min((stage.height() * 0.80) / h);
    let (yaw, pitch) = (yaw_deg.to_radians(), pitch_deg.to_radians());
    let focal = 4.0 * w.max(h);
    let c = stage.center();
    let proj = |x: f32, y: f32, z: f32| -> (Pos2, f32) {
        let (x1, z1) = (x * yaw.cos() + z * yaw.sin(), -x * yaw.sin() + z * yaw.cos());
        let (y2, z2) = (y * pitch.cos() - z1 * pitch.sin(), y * pitch.sin() + z1 * pitch.cos());
        let s = focal / (focal - z2);
        (pos2(c.x + x1 * s * k, c.y + y2 * s * k), z2)
    };
    let b = env.bleed;
    let (tw, th) = (env.w + 2.0 * b, env.h + 2.0 * b);
    let uv = |name: &str| {
        let zn = env.zone(name);
        (
            (zn.x + b) / tw,
            b / th,
            (zn.x + zn.w + b) / tw,
            (h + b) / th,
        )
    };
    let (hw, hh, hd) = (w / 2.0, h / 2.0, d / 2.0);
    let faces: [([(f32, f32, f32); 4], Option<(f32, f32, f32, f32)>, Color32); 6] = [
        (
            [(-hw, -hh, hd), (hw, -hh, hd), (hw, hh, hd), (-hw, hh, hd)],
            Some(uv("capa")),
            Color32::WHITE,
        ),
        (
            [(hw, -hh, -hd), (-hw, -hh, -hd), (-hw, hh, -hd), (hw, hh, -hd)],
            Some(uv("contracapa")),
            Color32::WHITE,
        ),
        (
            [(-hw, -hh, -hd), (-hw, -hh, hd), (-hw, hh, hd), (-hw, hh, -hd)],
            Some(uv("lombada")),
            Color32::WHITE,
        ),
        (
            [(hw - 1.0, -hh + 1.5, hd), (hw - 1.0, -hh + 1.5, -hd), (hw - 1.0, hh - 1.5, -hd), (hw - 1.0, hh - 1.5, hd)],
            None,
            Color32::from_rgb(0xf3, 0xec, 0xda),
        ),
        (
            [(-hw, -hh + 1.0, -hd + 0.4), (hw - 1.5, -hh + 1.0, -hd + 0.4), (hw - 1.5, -hh + 1.0, hd - 0.4), (-hw, -hh + 1.0, hd - 0.4)],
            None,
            Color32::from_rgb(0xec, 0xe4, 0xd0),
        ),
        (
            [(-hw, hh - 1.0, hd - 0.4), (hw - 1.5, hh - 1.0, hd - 0.4), (hw - 1.5, hh - 1.0, -hd + 0.4), (-hw, hh - 1.0, -hd + 0.4)],
            None,
            Color32::from_rgb(0xe2, 0xd9, 0xc2),
        ),
    ];
    let base = proj(0.0, hh, 0.0).0;
    painter.add(egui::Shape::ellipse_filled(
        base + vec2(0.0, 6.0),
        vec2((w * k * 0.62).max(8.0), 10.0),
        Color32::from_black_alpha(if p.dark { 70 } else { 28 }),
    ));
    let mut order: Vec<(f32, usize)> = Vec::new();
    for (i, f) in faces.iter().enumerate() {
        let q: Vec<(Pos2, f32)> = f.0.iter().map(|v| proj(v.0, v.1, v.2)).collect();
        let area: f32 = (0..4)
            .map(|j| {
                let (a, b2) = (q[j].0, q[(j + 1) % 4].0);
                a.x * b2.y - b2.x * a.y
            })
            .sum();
        if area <= 0.0 {
            continue;
        }
        order.push((q.iter().map(|x| x.1).sum::<f32>() / 4.0, i));
    }
    order.sort_by(|a, b2| a.0.partial_cmp(&b2.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, i) in order {
        let (corners, uvs, col) = &faces[i];
        let textured = uvs.is_some() && tex.is_some();
        let n = if textured { 8 } else { 1 };
        let mut mesh = egui::Mesh::with_texture(if textured {
            tex.unwrap_or_default()
        } else {
            egui::TextureId::default()
        });
        let fallback = if i == 0 {
            fallback_bg
        } else if i == 1 {
            shade(fallback_bg, 0.82)
        } else {
            shade(fallback_bg, 0.7)
        };
        let vert_col = if textured {
            *col
        } else if uvs.is_some() {
            fallback
        } else {
            *col
        };
        let lerp3 = |a: (f32, f32, f32), b2: (f32, f32, f32), t: f32| {
            (
                a.0 + (b2.0 - a.0) * t,
                a.1 + (b2.1 - a.1) * t,
                a.2 + (b2.2 - a.2) * t,
            )
        };
        for r in 0..=n {
            for cc in 0..=n {
                let (u, v) = (cc as f32 / n as f32, r as f32 / n as f32);
                let top = lerp3(corners[0], corners[1], u);
                let bot = lerp3(corners[3], corners[2], u);
                let pt = lerp3(top, bot, v);
                let (pos, _) = proj(pt.0, pt.1, pt.2);
                let uv_pt = match (uvs, textured) {
                    (Some((u0, v0, u1, v1)), true) => {
                        pos2(u0 + (u1 - u0) * u, v0 + (v1 - v0) * v)
                    }
                    _ => egui::epaint::WHITE_UV,
                };
                mesh.vertices.push(egui::epaint::Vertex {
                    pos,
                    uv: uv_pt,
                    color: vert_col,
                });
            }
        }
        for r in 0..n {
            for cc in 0..n {
                let i0 = (r * (n + 1) + cc) as u32;
                let i1 = i0 + 1;
                let i2 = i0 + (n + 1) as u32;
                let i3 = i2 + 1;
                mesh.indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
        if uvs.is_none() && i == 3 {
            let q: Vec<Pos2> = corners.iter().map(|v| proj(v.0, v.1, v.2).0).collect();
            for j in 1..8 {
                let t = j as f32 / 8.0;
                let a = q[0] + (q[1] - q[0]) * t;
                let b2 = q[3] + (q[2] - q[3]) * t;
                painter.line_segment([a, b2], Stroke::new(0.5_f32, Color32::from_black_alpha(14)));
            }
        }
    }
}

/// The open cover with guides (trim, bleed, folds, safe area) and a caption.
#[allow(clippy::too_many_arguments)]
fn draw_open_cover(
    painter: egui::Painter,
    rect: Rect,
    tex: Option<egui::TextureId>,
    env: &Env,
    model: &Json,
    p: Palette,
    show_guides: bool,
    caption: &str,
) {
    if rect.width() < 24.0 || rect.height() < 24.0 {
        return;
    }
    let legend = show_guides && rect.width() >= 380.0;
    let cap_h = if legend { 34.0 } else { 24.0 };
    let area = Rect::from_min_max(
        rect.min + vec2(0.0, 4.0),
        pos2(rect.right(), rect.bottom() - cap_h),
    );
    if area.width() < 16.0 || area.height() < 16.0 {
        return;
    }
    let b = env.bleed;
    let tw = (env.w + 2.0 * b).max(1.0);
    let th = (env.h + 2.0 * b).max(1.0);
    let fit = ((area.width() - 12.0) / tw)
        .min((area.height() - 8.0) / th)
        .max(0.02);
    let fr = Rect::from_center_size(area.center(), vec2(tw * fit, th * fit));
    painter.rect_filled(
        fr.translate(vec2(0.0, 3.0)),
        2.0,
        Color32::from_black_alpha(if p.dark { 90 } else { 28 }),
    );
    let to = |x: f32, y: f32| pos2(fr.left() + (x + b) * fit, fr.top() + (y + b) * fit);
    if let Some(t) = tex {
        painter.image(
            t,
            fr,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let bg = style::hex_color(model["fundo"].as_str().unwrap_or(""))
            .unwrap_or(p.bg_active);
        let trim = Rect::from_min_max(to(0.0, 0.0), to(env.w, env.h));
        painter.rect_filled(trim, 0.0, bg);
        for (name, mul) in [
            ("orelha-esq", 0.9),
            ("contracapa", 0.92),
            ("lombada", 0.78),
            ("orelha-dir", 0.9),
        ] {
            if env.zones.iter().any(|z| z.0.as_str() == name) {
                let z = env.zone(name);
                let zr = Rect::from_min_max(to(z.x, 0.0), to(z.x + z.w, env.h));
                painter.rect_filled(zr, 0.0, shade(bg, mul));
            }
        }
        let ink = ink_on(bg);
        let front = env.zone("capa");
        let fr_zone = Rect::from_min_max(
            to(front.x, front.y),
            to(front.x + front.w, front.y + front.h),
        );
        let title = layer_text(model, "titulo");
        if !title.is_empty() {
            let fs = (env.h * fit * 0.082).clamp(11.0, 40.0);
            let g = painter.layout(
                title,
                kit::serif(fs),
                ink,
                (fr_zone.width() * 0.78).max(30.0),
            );
            let tx = fr_zone.center().x - g.size().x / 2.0;
            let ty = fr_zone.top() + fr_zone.height() * 0.30 - g.size().y / 2.0;
            painter.galley(pos2(tx, ty), g, ink);
        }
        let author = layer_text(model, "autor");
        if !author.is_empty() {
            let fs = (env.h * fit * 0.042).clamp(10.5, 18.0);
            let g = painter.layout(
                author,
                FontId::proportional(fs),
                ink.gamma_multiply(0.9),
                (fr_zone.width() * 0.78).max(30.0),
            );
            let tx = fr_zone.center().x - g.size().x / 2.0;
            let ty = fr_zone.bottom() - fr_zone.height() * 0.12 - g.size().y;
            painter.galley(pos2(tx, ty), g, ink);
        }
        for name in ["orelha-esq", "contracapa", "lombada", "capa", "orelha-dir"] {
            if env.zones.iter().any(|z| z.0.as_str() == name) {
                let z = env.zone(name);
                if z.x > 0.01 {
                    painter.line_segment(
                        [to(z.x, 0.0), to(z.x, env.h)],
                        Stroke::new(1.0_f32, Color32::from_black_alpha(if p.dark { 90 } else { 34 })),
                    );
                }
            }
        }
    }
    if show_guides {
        draw_guides(&painter, fr, env, fit);
    }
    painter.rect_stroke(
        fr,
        1.0,
        Stroke::new(1.0_f32, p.border_strong),
        egui::StrokeKind::Inside,
    );
    if legend {
        painter.text(
            pos2(rect.center().x, rect.bottom() - 22.0),
            Align2::CENTER_CENTER,
            caption,
            FontId::proportional(11.0),
            p.faint,
        );
        painter.text(
            pos2(rect.center().x, rect.bottom() - 8.0),
            Align2::CENTER_CENTER,
            "azul: corte  ·  vermelho: sangria  ·  verde: dobras  ·  amarelo: segurança",
            FontId::proportional(11.0),
            p.faint,
        );
    } else {
        painter.text(
            pos2(rect.center().x, rect.bottom() - 12.0),
            Align2::CENTER_CENTER,
            caption,
            FontId::proportional(11.0),
            p.faint,
        );
    }
}

/// Trim, bleed, folds and safe areas over the open cover.
fn draw_guides(painter: &egui::Painter, flat: Rect, env: &Env, z: f32) {
    let b = env.bleed;
    let to = |x: f32, y: f32| pos2(flat.left() + (x + b) * z, flat.top() + (y + b) * z);
    let blue = Color32::from_rgb(0x00, 0xa3, 0xff);
    let green = Color32::from_rgb(0x00, 0xc8, 0x53);
    let amber = Color32::from_rgba_unmultiplied(0xff, 0xb3, 0x00, 200);
    let red = Color32::from_rgb(0xe5, 0x48, 0x4d);
    let dashed = |a: Pos2, c: Pos2, col: Color32| {
        painter.extend(egui::Shape::dashed_line(
            &[a, c],
            Stroke::new(1.0_f32, col),
            4.0,
            3.0,
        ));
    };
    if b > 0.0 {
        let r = flat;
        for (a, c) in [
            (r.left_top(), r.right_top()),
            (r.right_top(), r.right_bottom()),
            (r.right_bottom(), r.left_bottom()),
            (r.left_bottom(), r.left_top()),
        ] {
            dashed(a, c, red);
        }
    }
    painter.rect_stroke(
        Rect::from_min_max(to(0.0, 0.0), to(env.w, env.h)),
        0.0,
        Stroke::new(1.0_f32, blue),
        egui::StrokeKind::Middle,
    );
    for (name, zn) in &env.zones {
        if name == "pagina" || name == "tudo" {
            continue;
        }
        if zn.x > 0.01 {
            dashed(to(zn.x, -b), to(zn.x, env.h + b), green);
        }
        let safe = 5.0;
        if zn.w > 2.0 * safe {
            let r = Rect::from_min_max(
                to(zn.x + safe, safe),
                to(zn.x + zn.w - safe, env.h - safe),
            );
            for (a, c) in [
                (r.left_top(), r.right_top()),
                (r.right_top(), r.right_bottom()),
                (r.right_bottom(), r.left_bottom()),
                (r.left_bottom(), r.left_top()),
            ] {
                dashed(a, c, amber);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Json {
        serde_json::json!({
            "largura": 140,
            "altura": 210,
            "papel": "polen80",
            "sangria": 3,
            "margens": { "interna": 18, "externa": 14, "superior": 16, "inferior": 18 }
        })
    }

    fn manual_model() -> Json {
        let mut m = compose::default_cover("Vórtices", "Ana Souza", "", "");
        m["lombadaAuto"] = serde_json::json!(false);
        m["lombada"] = serde_json::json!(2.0);
        m
    }

    #[test]
    fn simulation_uses_auto_spine_even_when_manual() {
        let model = manual_model();
        let cfg = cfg();

        let sim = preview_env(&model, &cfg, true, 1200, 200);
        assert!(sim.spine > 60.0, "spine was {}", sim.spine);
        assert!((sim.spine - 73.2).abs() < 0.05, "spine was {}", sim.spine);
        let zone = sim.zone("lombada");
        assert!((zone.w - sim.spine).abs() < 1e-3);

        // The saved model stays manual; without simulation the manual spine is kept.
        assert_eq!(model["lombadaAuto"], serde_json::json!(false));
        assert_eq!(model["lombada"], serde_json::json!(2.0));
        let real = preview_env(&model, &cfg, false, 1200, 200);
        assert!((real.spine - 2.0).abs() < 1e-3, "spine was {}", real.spine);
    }

    #[test]
    fn simulation_with_auto_model_uses_simulated_pages() {
        let mut model = manual_model();
        model["lombadaAuto"] = serde_json::json!(true);
        let env = preview_env(&model, &cfg(), true, 1200, 200);
        assert!((env.spine - 73.2).abs() < 0.05, "spine was {}", env.spine);
    }

    #[test]
    fn shown_pages_keeps_working() {
        assert_eq!(shown_pages(false, 1200, 200), 200);
        assert_eq!(shown_pages(true, 0, 203), 204);
        assert_eq!(shown_pages(true, 500, 200), 500);
        assert_eq!(shown_pages(true, 2000, 200), 1200);
        assert_eq!(shown_pages(true, 4, 200), 16);
    }
}
