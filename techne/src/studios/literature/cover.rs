//! Capa: the book's open cover as a native screen. Edits title, author, back
//! cover text, background, art, paper and binding of `Capa.md`; the open cover
//! is rendered for real by the typeset engine in the background (no separate
//! "simulation" route) and can be exported as PNG or PDF.

use super::style;
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{self, vec2, RichText, Sense, Stroke};
use serde_json::{json, Value as Json};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use techne_core::scriptorium::book::{self, Book, PAPERS};
use techne_core::scriptorium::capa::{self, CoverPics};
use techne_core::typeset::compose;
use techne_core::typeset::raster;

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
    model["camadas"].as_array()?.iter().find(|l| l["id"] == id)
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

impl App {
    fn cover_pages(&mut self, b: &Book) -> (usize, bool) {
        let cfg = book::layout(b);
        let exact = self
            .sc
            .as_ref()
            .and_then(|s| s.settings.data["pageCounts"][&b.path].as_u64())
            .map(|n| n as usize);
        let words = self
            .letter_book(&b.path)
            .map(|(_, s)| s.words as i64)
            .unwrap_or(0);
        let pages = exact.unwrap_or_else(|| capa::estimate_pages(words, &cfg));
        (pages, exact.is_some())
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

    pub(super) fn cover_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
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

        let mut save_now = false;
        let mut export: Option<bool> = None; // Some(pdf) = export
        let mut changed = false;
        let mut toast: Option<String> = None;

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
                ..
            } = &mut ws.cover;
            let env = compose::cover_env(model, &cfg, pages);
            let spine = format!("{:.1}", env.spine).replace('.', ",");
            let sub = format!(
                "{} · capa aberta · lombada {spine} mm · {pages} páginas{}",
                b.title,
                if exact { "" } else { " (estimativa)" }
            );
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new("Capa").font(kit::serif(24.0)).color(p.text));
                    ui.add(
                        egui::Label::new(RichText::new(sub).size(12.0).color(p.faint)).truncate(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    style::save_state(ui, *dirty, p);
                    let busy = out.is_some();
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
                });
            });
            ui.add_space(8.0);
            let avail_h = ui.available_height().max(240.0);
            let controls_w = 330.0f32.min(ui.available_width() * 0.4);
            ui.horizontal_top(|ui| {
                // ── controls ───────────────────────────────────────────────
                ui.allocate_ui_with_layout(
                    vec2(controls_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(controls_w);
                        egui::ScrollArea::vertical()
                            .id_salt("letter-cover-controls")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                style::section_head(ui, "texto da capa", "", p);
                                ui.add_space(4.0);
                                let mut title = layer_text(model, "titulo");
                                if field(ui, "Título", &mut title, p) {
                                    changed |= set_layer_text(model, "titulo", title);
                                }
                                let mut author = layer_text(model, "autor");
                                if field(ui, "Autor", &mut author, p) {
                                    changed |= set_layer_text(model, "autor", author);
                                }
                                ui.add_space(4.0);
                                ui.label(RichText::new("Contracapa").size(11.5).color(p.muted));
                                let mut back = layer_text(model, "sinopse");
                                if ui
                                    .add(
                                        egui::TextEdit::multiline(&mut back)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(4)
                                            .margin(egui::Margin::symmetric(8, 6)),
                                    )
                                    .changed()
                                {
                                    changed |= set_layer_text(model, "sinopse", back);
                                }
                                ui.add_space(10.0);
                                kit::hairline(ui, p);
                                ui.add_space(8.0);
                                style::section_head(ui, "arte e cor", "", p);
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    let mut fundo =
                                        model["fundo"].as_str().unwrap_or("").to_string();
                                    if let Some(c) = style::hex_color(&fundo) {
                                        let (sw, _) = ui
                                            .allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                        ui.painter().rect_filled(sw, 2.0, c);
                                    }
                                    ui.label(
                                        RichText::new("Fundo (hex)").size(11.5).color(p.muted),
                                    );
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut fundo)
                                                .desired_width(100.0)
                                                .margin(egui::Margin::symmetric(6, 4)),
                                        )
                                        .changed()
                                        && style::hex_color(&fundo).is_some()
                                    {
                                        model["fundo"] = json!(fundo);
                                        changed = true;
                                    }
                                });
                                ui.add_space(4.0);
                                let img = cover_image(model);
                                ui.label(
                                    RichText::new(if img.is_empty() {
                                        "Sem arte na frente (fundo liso)".to_string()
                                    } else {
                                        format!("Arte: {img}")
                                    })
                                    .size(11.5),
                                );
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        if kit::button(ui, Some(icons::IMAGE), "Escolher arte", p)
                                            .clicked()
                                        {
                                            *images_open = !*images_open;
                                        }
                                        if !img.is_empty()
                                            && kit::quiet(ui, None, "remover", p).clicked()
                                        {
                                            changed |= set_cover_image(model, String::new());
                                        }
                                    },
                                );
                                if *images_open {
                                    ui.add_space(4.0);
                                    kit::search_field(
                                        ui,
                                        image_filter,
                                        "Filtrar imagens do cofre",
                                        p,
                                    );
                                    let needle = image_filter.trim().to_lowercase();
                                    egui::ScrollArea::vertical()
                                        .max_height(120.0)
                                        .show(ui, |ui| {
                                            let mut n = 0;
                                            for path in &images {
                                                if !needle.is_empty()
                                                    && !path.to_lowercase().contains(&needle)
                                                {
                                                    continue;
                                                }
                                                n += 1;
                                                if n > 80 {
                                                    break;
                                                }
                                                if kit::Row::new(path)
                                                    .icon(icons::IMAGE)
                                                    .selected(img == *path)
                                                    .show(ui, p)
                                                    .clicked()
                                                {
                                                    changed |= set_cover_image(model, path.clone());
                                                    *images_open = false;
                                                }
                                            }
                                            if n == 0 {
                                                ui.label(
                                                    RichText::new("Nenhuma imagem no cofre.")
                                                        .size(11.0)
                                                        .color(p.faint),
                                                );
                                            }
                                        });
                                }
                                ui.add_space(10.0);
                                kit::hairline(ui, p);
                                ui.add_space(8.0);
                                style::section_head(ui, "livro", "", p);
                                ui.add_space(4.0);
                                let paper = model["papel"]
                                    .as_str()
                                    .filter(|s| !s.is_empty())
                                    .map(String::from)
                                    .unwrap_or_else(|| {
                                        cfg["papel"].as_str().unwrap_or("polen80").to_string()
                                    });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Papel").size(11.5).color(p.text));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            egui::ComboBox::from_id_salt("letter-cover-paper")
                                                .width(170.0)
                                                .selected_text(
                                                    PAPERS
                                                        .iter()
                                                        .find(|x| x.0 == paper)
                                                        .map(|x| x.1)
                                                        .unwrap_or("—"),
                                                )
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_label(
                                                            paper.is_empty(),
                                                            "Do livro",
                                                        )
                                                        .clicked()
                                                    {
                                                        model["papel"] = json!("");
                                                        changed = true;
                                                    }
                                                    for (k, l, _) in PAPERS.iter() {
                                                        if ui
                                                            .selectable_label(paper == *k, *l)
                                                            .clicked()
                                                        {
                                                            model["papel"] = json!(k);
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                        },
                                    );
                                });
                                let mut hard = model["capaDura"].as_bool().unwrap_or(false);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Capa dura").size(11.5).color(p.text));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if kit::toggle(ui, &mut hard, p).changed() {
                                                model["capaDura"] = json!(hard);
                                                changed = true;
                                            }
                                        },
                                    );
                                });
                                let mut auto = model["lombadaAuto"].as_bool().unwrap_or(true);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Lombada automática")
                                            .size(11.5)
                                            .color(p.text),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if kit::toggle(ui, &mut auto, p).changed() {
                                                model["lombadaAuto"] = json!(auto);
                                                if !auto && model["lombada"].is_null() {
                                                    model["lombada"] = json!(env.spine);
                                                }
                                                changed = true;
                                            }
                                        },
                                    );
                                });
                                ui.add_space(10.0);
                                style::hints(ui, &[("esc", "estante"), ("⌘s", "salvar")], p);
                            });
                    },
                );
                let r = ui.available_rect_before_wrap();
                ui.painter()
                    .vline(r.left() - 8.0, r.y_range(), Stroke::new(1.0_f32, p.border));
                ui.add_space(18.0);

                // ── real preview ───────────────────────────────────────────
                ui.vertical(|ui| {
                    let key = format!("{}|{pages}|{}", model, cfg);
                    if *shown_key != key && want_at.is_none() {
                        *want_at = Some(Instant::now());
                    }
                    if job.is_some() || want_at.is_some() {
                        ui.ctx().request_repaint_after(Duration::from_millis(130));
                    }
                    let want_spawn = !cfg!(test)
                        && want_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(120))
                        && job.is_none()
                        && *shown_key != key;
                    if want_spawn {
                        let (m, cfg2, from) = ((*model).clone(), cfg.clone(), b.path.clone());
                        let (root2, index2) = (root.clone(), index.clone());
                        let (tx, rx) = mpsc::channel();
                        let key2 = key.clone();
                        if let Some(index) = index2 {
                            std::thread::spawn(move || {
                                let db = crate::fonts::book_fonts();
                                let env = compose::cover_env(&m, &cfg2, pages);
                                let img = {
                                    let ix = index.read().unwrap();
                                    let pics = CoverPics::load(&root2, &ix, &from, &m);
                                    let page = capa::page(&m, &env, &db, &pics);
                                    let (w, h, px) =
                                        raster::render(&page, &db, &pics.pics.list, 1.5);
                                    egui::ColorImage::from_rgba_unmultiplied(
                                        [w as usize, h as usize],
                                        &px,
                                    )
                                };
                                let _ = tx.send((key2, img));
                            });
                        }
                        *job = Some(rx);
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
                            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                                *job = None;
                            }
                            _ => {}
                        }
                    }
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(ui.available_width().max(240.0), avail_h),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(rect, 3.0, p.bg_secondary);
                    let b2 = env.bleed;
                    let tw = (env.w + 2.0 * b2).max(1.0);
                    let th = (env.h + 2.0 * b2).max(1.0);
                    let fit = ((rect.width() - 48.0) / tw)
                        .min((rect.height() - 64.0) / th)
                        .max(0.2);
                    let fr = egui::Rect::from_center_size(
                        rect.center() - vec2(0.0, 8.0),
                        vec2(tw * fit, th * fit),
                    );
                    ui.painter().rect_filled(
                        fr.translate(vec2(0.0, 3.0)),
                        2.0,
                        egui::Color32::from_black_alpha(if p.dark { 90 } else { 28 }),
                    );
                    let matching = tex.as_ref().and_then(|(k, t)| (k == &key).then_some(t));
                    if let Some(t) = matching {
                        ui.painter().image(
                            t.id(),
                            fr,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    } else {
                        let bg = style::hex_color(model["fundo"].as_str().unwrap_or(""))
                            .unwrap_or(p.bg_active);
                        ui.painter().rect_filled(fr, 2.0, bg);
                        // simple native placeholder while the real preview renders
                        let mut x = fr.left();
                        let total = env.w + 2.0 * b2;
                        for name in ["contracapa", "lombada", "capa"] {
                            let z = env.zone(name);
                            let zx = (z.x + b2) / total * fr.width();
                            let zw = z.w / total * fr.width();
                            let zr = egui::Rect::from_min_size(
                                egui::pos2(fr.left() + zx, fr.top()),
                                vec2(zw, fr.height()),
                            );
                            if name != "contracapa" && name != "lombada" {
                                ui.painter().rect_stroke(
                                    zr.shrink(2.0),
                                    2.0,
                                    Stroke::new(1.0_f32, style::paper().gamma_multiply(0.5)),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            x += zw;
                        }
                        let _ = x;
                        let title = layer_text(model, "titulo");
                        let g = ui.painter().layout(
                            title,
                            crate::kit::serif(20.0),
                            style::paper(),
                            (fr.width() * 0.35).max(80.0),
                        );
                        let cx = fr.left() + fr.width() * 0.77;
                        ui.painter().galley(
                            egui::pos2(cx - g.size().x / 2.0, fr.top() + fr.height() * 0.35),
                            g,
                            style::paper(),
                        );
                        if job.is_some() {
                            ui.ctx().request_repaint_after(Duration::from_millis(120));
                            ui.painter().text(
                                egui::pos2(fr.center().x, fr.bottom() - 18.0),
                                egui::Align2::CENTER_CENTER,
                                "desenhando a capa…",
                                egui::FontId::proportional(11.0),
                                style::paper(),
                            );
                        }
                    }
                    ui.painter().rect_stroke(
                        fr,
                        2.0,
                        Stroke::new(1.0_f32, p.border_strong),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        egui::pos2(fr.center().x, fr.bottom() + 16.0),
                        egui::Align2::CENTER_CENTER,
                        "prévia real da capa aberta (frente · lombada · contracapa)",
                        egui::FontId::proportional(11.0),
                        p.faint,
                    );
                });
            });

            if changed {
                *dirty = true;
                *edited = Some(Instant::now());
                *want_at = Some(Instant::now());
                ui.ctx().request_repaint_after(Duration::from_millis(150));
                save_now = true;
            }
            if out.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(120));
                let done = out.as_ref().and_then(|rx| rx.try_recv().ok());
                if let Some(r) = done {
                    *out = None;
                    match r {
                        Ok(path) => {
                            let rel = path
                                .strip_prefix(&root)
                                .map(|_| techne_core::vault::rel_path(&root, &path))
                                .unwrap_or_else(|_| path.display().to_string());
                            toast = Some(format!("Capa salva em {rel}"));
                        }
                        Err(e) => {
                            toast = Some(format!("Não foi possível exportar a capa: {e}"));
                        }
                    }
                }
            }
        }
        if let Some(pdf) = export {
            if let Some(index) = index {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    if let Some((b2, _)) = self.letter_book(&book_path) {
                        let model = ws.cover.model.clone();
                        let (tx, rx) = mpsc::channel();
                        let root2 = root.clone();
                        std::thread::spawn(move || {
                            let db = crate::fonts::book_fonts();
                            let ix = index.read().unwrap();
                            let r = if pdf {
                                capa::cover_pdf(&root2, &ix, &b2, &model, &db, pages)
                            } else {
                                capa::front_png(&root2, &ix, &b2, &model, &db, pages, 1800)
                            };
                            let _ = tx.send(r);
                        });
                        ws.cover.out = Some(rx);
                        toast = Some(
                            if pdf {
                                "Gerando a capa aberta em PDF…"
                            } else {
                                "Gerando a frente em PNG…"
                            }
                            .into(),
                        );
                    }
                }
            }
        }
        if let Some(t) = toast {
            st.toast = Some(t);
        }
        if save_now {
            // debounce still runs next frames; nothing to force here
        }
    }
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String, p: Palette) -> bool {
    ui.label(RichText::new(label).size(11.5).color(p.muted));
    let r = ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(8, 6)),
    );
    ui.add_space(4.0);
    let _ = p;
    r.changed()
}
