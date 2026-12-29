//! Diagramação: the book's look as a native editorial screen. Ready-made
//! styles, format and margins, text, chapter title and number, opening, first
//! words, running heads and folios, scene breaks, colours and front matter are
//! edited in tidy collapsible groups on the left; on the right the whole book
//! is really typeset in the background with the same engine the PDF uses and
//! shown in spreads with zoom, goto and a print/screen toggle.

use super::style;
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke};
use serde_json::{json, Value as Json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use techne_core::scriptorium::book::{self, LAYOUT_PRESETS, PAPERS, TRIM_PRESETS};
use techne_core::scriptorium::export::Options;
use techne_core::typeset::fonts::FontDb;
use techne_core::typeset::layout::{self, Laid};
use techne_core::typeset::{model, raster, PageKind, Picture};

const ORNAMENTS: [(&str, &str); 8] = [
    ("⁂", "⁂"),
    ("✦ ✦ ✦", "✦ ✦ ✦"),
    ("* * *", "* * *"),
    ("❦", "❦"),
    ("◆", "◆"),
    ("— ✧ —", "— ✧ —"),
    ("§", "§"),
    ("", "(espaço em branco)"),
];

struct Done {
    gen: u64,
    print: bool,
    laid: Arc<Laid>,
    pics: Arc<Vec<Picture>>,
    took: Duration,
}

struct Px {
    gen: u64,
    page: usize,
    ppm: f32,
    img: egui::ColorImage,
}

pub struct LayoutState {
    pub dirty: bool,
    loaded: bool,
    book: Option<String>,
    cfg: Json,
    edited: Option<Instant>,
    want: Option<Instant>,
    print: bool,
    /// Points per mm; `None` fits a spread to the stage.
    zoom: Option<f32>,
    gen: u64,
    job: Option<Receiver<Done>>,
    laid: Option<(Arc<Laid>, Arc<Vec<Picture>>, Duration)>,
    /// page → (typesetting generation, pixels per mm, texture)
    tex: HashMap<usize, (u64, f32, egui::TextureHandle)>,
    asked: HashSet<(usize, u32)>,
    px_tx: Sender<Px>,
    px_rx: Receiver<Px>,
    pending: usize,
    pages: Option<usize>,
    spine: f64,
    open: HashSet<&'static str>,
    goto: Option<usize>,
    content_sig: String,
    out: Option<Receiver<Result<PathBuf, String>>>,
}

impl Default for LayoutState {
    fn default() -> LayoutState {
        let (px_tx, px_rx) = mpsc::channel();
        LayoutState {
            dirty: false,
            loaded: false,
            book: None,
            cfg: Json::Null,
            edited: None,
            want: Some(Instant::now()),
            print: true,
            zoom: None,
            gen: 0,
            job: None,
            laid: None,
            tex: HashMap::new(),
            asked: HashSet::new(),
            px_tx,
            px_rx,
            pending: 0,
            pages: None,
            spine: 0.0,
            open: ["fmt", "texto"].into_iter().collect(),
            goto: None,
            content_sig: String::new(),
            out: None,
        }
    }
}

fn apply_style(cfg: &mut Json, set: &Json) {
    // Cada preset parte do layout padrão para não herdar chaves ausentes de um
    // preset anterior (ex.: HQ -> Romance clássico).
    let mut next = (*book::DEFAULT_LAYOUT).clone();
    for (k, v) in set.as_object().into_iter().flatten() {
        if k == "margens" {
            for (a, b) in v.as_object().into_iter().flatten() {
                next["margens"][a] = b.clone();
            }
        } else {
            next[k] = v.clone();
        }
    }
    *cfg = next;
}

fn matches_style(cfg: &Json, set: &Json) -> bool {
    set.as_object()
        .into_iter()
        .flatten()
        .all(|(k, v)| match (v, &cfg[k]) {
            (Json::Number(a), Json::Number(b)) => {
                (a.as_f64().unwrap_or(0.0) - b.as_f64().unwrap_or(0.0)).abs() < 1e-6
            }
            (Json::Object(a), _) => a.iter().all(|(x, y)| {
                cfg[k][x] == *y || (y.as_f64().is_some() && y.as_f64() == cfg[k][x].as_f64())
            }),
            (a, b) => a == b,
        })
}

fn fmt_dec(v: f32, decimals: usize) -> String {
    format!("{:.*}", decimals, v).replace('.', ",")
}

impl App {
    pub(super) fn letter_save_layout(&mut self, st: &mut Studio) -> bool {
        let (book_path, cfg) = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return true;
            };
            if !ws.layout.dirty {
                return true;
            }
            (ws.book.clone(), ws.layout.cfg.clone())
        };
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            st.toast = Some("Cofre fechado: não foi possível salvar a diagramação.".into());
            return false;
        };
        let orig = match std::fs::read_to_string(root.join(&book_path)) {
            Ok(t) => t,
            Err(e) => {
                st.toast = Some(format!(
                    "Não foi possível ler o livro para salvar a diagramação: {e}"
                ));
                return false;
            }
        };
        let diff = book::layout_diff(&cfg);
        let text = techne_core::scriptorium::set_frontmatter(&orig, "diagramacao", Some(&diff));
        if let Err(e) = self.letter_write(&book_path, &text) {
            st.toast = Some(e);
            return false;
        }
        if let Some(ws) = st.literature.workspace.as_mut() {
            if ws.book == book_path {
                ws.layout.dirty = false;
            }
        }
        true
    }

    pub(super) fn layout_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let book = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            ws.book.clone()
        };
        let Some((b, stats)) = self.letter_book(&book) else {
            ui.label("Livro não encontrado.");
            return;
        };
        let content_sig = format!("{}|{}", stats.words, stats.chapters);
        let need_load = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            !ws.layout.loaded || ws.layout.book.as_deref() != Some(book.as_str())
        };
        if need_load {
            let cfg = book::layout(&b);
            if let Some(ws) = st.literature.workspace.as_mut() {
                let l = &mut ws.layout;
                l.cfg = cfg;
                l.loaded = true;
                l.book = Some(book.clone());
                l.dirty = false;
                l.edited = None;
                l.tex.clear();
                l.job = None;
                l.laid = None;
                l.asked.clear();
                l.pages = None;
                l.spine = 0.0;
                l.goto = None;
                l.gen += 1;
                l.content_sig = content_sig.clone();
                l.want = Some(Instant::now());
            }
        }
        let content_changed = st.literature.workspace.as_ref().is_some_and(|w| {
            w.layout.loaded && w.layout.content_sig != content_sig
        });
        if content_changed {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.layout.content_sig = content_sig.clone();
                ws.layout.want = Some(Instant::now());
            }
        }
        let due = st.literature.workspace.as_ref().is_some_and(|w| {
            w.layout.dirty
                && w.layout
                    .edited
                    .is_some_and(|t| t.elapsed() >= Duration::from_millis(700))
        });
        if due {
            self.letter_save_layout(st);
        }
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.layout.dirty)
        {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }

        let root = self
            .vault
            .as_ref()
            .map(|v| v.root.clone())
            .unwrap_or_default();
        let index = self.vault.as_ref().map(|v| v.index.clone());
        let author = self.letter_author();
        let (typography, soft_break) = match self.sc.as_ref() {
            Some(sc) => (
                sc.settings.data["tipografia"] != false,
                sc.settings.str("quebraSimples", "paragrafo"),
            ),
            None => (true, "paragrafo".to_string()),
        };

        let mut go_export = false;
        let mut pages_found: Option<usize> = None;
        let mut changed = false;
        let mut save_clicked = false;
        let mut start_pdf = false;
        let mut pdf_done: Option<Result<PathBuf, String>> = None;
        let mut toast: Option<String> = None;

        {
            let Some(ws) = st.literature.workspace.as_mut() else {
                return;
            };
            let LayoutState {
                dirty,
                cfg,
                edited,
                want,
                print,
                zoom,
                gen,
                job,
                laid,
                tex,
                asked,
                px_tx,
                px_rx,
                pending,
                pages,
                spine,
                open,
                goto,
                out,
                ..
            } = &mut ws.layout;

            // ── background results ─────────────────────────────────────
            if out.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(150));
                let recv = out.as_ref().map(|rx| rx.try_recv());
                match recv {
                    Some(Ok(r)) => {
                        *out = None;
                        pdf_done = Some(r);
                    }
                    Some(Err(mpsc::TryRecvError::Disconnected)) => {
                        *out = None;
                        toast = Some("Não foi possível gerar o PDF.".into());
                    }
                    _ => {}
                }
            }
            while let Ok(px) = px_rx.try_recv() {
                *pending = pending.saturating_sub(1);
                if px.gen == *gen {
                    let t = ui.ctx().load_texture(
                        format!("letter-page:{}:{}:{:.2}", px.gen, px.page, px.ppm),
                        px.img,
                        egui::TextureOptions::LINEAR,
                    );
                    tex.insert(px.page, (px.gen, px.ppm, t));
                }
            }
            if job.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
                let recv = job.as_ref().map(|rx| rx.try_recv());
                match recv {
                    Some(Ok(d)) => {
                        *job = None;
                        if d.gen == *gen && want.is_none() {
                            let n = d.laid.pages.len();
                            if d.print {
                                pages_found = Some(n);
                            }
                            *pages = Some(n);
                            *spine = book::spine_mm(
                                n,
                                cfg["papel"].as_str().unwrap_or("polen80"),
                                false,
                            );
                            *laid = Some((d.laid, d.pics, d.took));
                            asked.clear();
                        } else if want.is_none() {
                            *want = Some(Instant::now());
                        }
                    }
                    Some(Err(mpsc::TryRecvError::Disconnected)) => {
                        *job = None;
                        *want = Some(Instant::now());
                    }
                    _ => {}
                }
            }
            if !cfg!(test)
                && want.is_some_and(|t| t.elapsed() >= Duration::from_millis(250))
                && job.is_none()
            {
                *want = None;
                *gen += 1;
                let g = *gen;
                let root2 = root.clone();
                let index2 = index.clone();
                let mut b2 = b.clone();
                if let Json::Object(m) = &mut b2.fm {
                    m.insert("diagramacao".into(), book::layout_diff(cfg));
                }
                let opts2 = Options {
                    typography,
                    soft_break: soft_break.clone(),
                    author: author.clone(),
                };
                let print2 = *print;
                if let Some(idx) = index2 {
                    let (tx, rx) = mpsc::channel();
                    std::thread::spawn(move || {
                        let t0 = Instant::now();
                        let db = crate::fonts::book_fonts();
                        let Ok(ix) = idx.read() else {
                            return;
                        };
                        let m = model::build(&root2, &ix, &b2, &opts2);
                        drop(ix);
                        let laid2 = layout::typeset(&m, &db, &layout::Options { print: print2 });
                        let _ = tx.send(Done {
                            gen: g,
                            print: print2,
                            laid: Arc::new(laid2),
                            pics: Arc::new(m.pics),
                            took: t0.elapsed(),
                        });
                    });
                    *job = Some(rx);
                }
            }
            let working = job.is_some() || want.is_some();
            if working || *pending > 0 {
                ui.ctx().request_repaint_after(Duration::from_millis(80));
            }

            // ── header ─────────────────────────────────────────────────
            let avail_w = ui.available_width();
            let room = (avail_w - 380.0).max(140.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.allocate_ui_with_layout(
                    vec2(room, 48.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(room);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("Diagramação")
                                .font(kit::serif(24.0))
                                .color(p.text),
                        );
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            &b.title,
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::proportional(11.5),
                                color: p.faint,
                                ..Default::default()
                            },
                        );
                        if let Some(n) = *pages {
                            let sp = fmt_dec(*spine as f32, 1);
                            job.append(
                                &format!("  ·  {n} páginas  ·  lombada {sp} mm"),
                                0.0,
                                egui::TextFormat {
                                    font_id: FontId::monospace(11.5),
                                    color: p.faint,
                                    ..Default::default()
                                },
                            );
                        }
                        if working {
                            job.append(
                                "  ·  paginando…",
                                0.0,
                                egui::TextFormat {
                                    font_id: FontId::proportional(11.5),
                                    color: p.faint,
                                    ..Default::default()
                                },
                            );
                        }
                        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                        let r = ui.add(egui::Label::new(job));
                        if let Some((_, _, took)) = &*laid {
                            r.on_hover_text(format!("Paginado em {} ms", took.as_millis()));
                        }
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if kit::button(ui, Some(icons::DOWNLOAD), "Exportar livro…", p)
                        .on_hover_text("Outros formatos: EPUB, DOCX, PDF…")
                        .clicked()
                    {
                        go_export = true;
                    }
                    if ui
                        .add_enabled_ui(out.is_none(), |ui| {
                            kit::button(ui, Some(icons::FILE_TEXT), "PDF", p)
                        })
                        .inner
                        .on_hover_text(if *print {
                            "PDF para impressão: sangria, páginas espelhadas"
                        } else {
                            "PDF de tela"
                        })
                        .clicked()
                    {
                        start_pdf = true;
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

            // ── controls + preview stage ───────────────────────────────
            let total_w = ui.available_width();
            let avail_h = ui.available_height().max(160.0);
            let controls_w = 320.0f32
                .min((total_w * 0.4).max(276.0))
                .min((total_w - 260.0).max(240.0));
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.allocate_ui_with_layout(
                    vec2(controls_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(controls_w);
                        ui.set_height(avail_h);
                        egui::ScrollArea::vertical()
                            .id_salt("letter-layout-controls")
                            .auto_shrink([false, false])
                            .max_height(avail_h)
                            .show(ui, |ui| {
                                ui.set_width(controls_w);
                                side_ui(ui, p, cfg, open, &mut changed);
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
                let sw = ui.available_width().max(200.0);
                ui.allocate_ui_with_layout(
                    vec2(sw, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(sw);
                        ui.set_height(avail_h);
                        let print_changed = preview_panel(
                            ui,
                            p,
                            print,
                            zoom,
                            laid.as_ref(),
                            tex,
                            asked,
                            px_tx,
                            *gen,
                            pending,
                            goto,
                            working,
                            "Diagramando as páginas…",
                        );
                        if print_changed {
                            *gen += 1;
                            *want = Some(Instant::now() - Duration::from_secs(1));
                            tex.clear();
                            asked.clear();
                        }
                    },
                );
            });

            if changed {
                *dirty = true;
                *edited = Some(Instant::now());
                *want = Some(Instant::now());
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            }
            if *pending > 0 || job.is_some() || want.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(80));
            }
        }

        if let Some(r) = pdf_done {
            match r {
                Ok(path) => {
                    let rel = path
                        .strip_prefix(&root)
                        .map(|_| techne_core::vault::rel_path(&root, &path))
                        .unwrap_or_else(|_| path.display().to_string());
                    self.letter_written(std::slice::from_ref(&rel));
                    if toast.is_none() {
                        toast = Some(format!("PDF pronto: {rel}"));
                    }
                }
                Err(e) => {
                    if toast.is_none() {
                        toast = Some(format!("Não foi possível gerar o PDF: {e}"));
                    }
                }
            }
        }
        if start_pdf {
            if let Some(index) = index.clone() {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    let mut b2 = b.clone();
                    if let Json::Object(m) = &mut b2.fm {
                        m.insert("diagramacao".into(), book::layout_diff(&ws.layout.cfg));
                    }
                    let print2 = ws.layout.print;
                    let opts2 = Options {
                        typography,
                        soft_break: soft_break.clone(),
                        author: author.clone(),
                    };
                    let root2 = root.clone();
                    let (tx, rx) = mpsc::channel();
                    std::thread::spawn(move || {
                        let db = crate::fonts::book_fonts();
                        let r = {
                            let Ok(ix) = index.read() else {
                                let _ = tx.send(Err("Índice do cofre indisponível.".to_string()));
                                return;
                            };
                            techne_core::typeset::book_pdf(&root2, &ix, &b2, &opts2, &db, print2)
                        };
                        let _ = tx.send(r);
                    });
                    ws.layout.out = Some(rx);
                    ui.ctx().request_repaint_after(Duration::from_millis(150));
                    toast = Some("Gerando o PDF…".into());
                }
            } else {
                toast = Some("Cofre fechado: não foi possível gerar o PDF.".into());
            }
        }
        if let Some(pages) = pages_found {
            if let Some(sc) = self.sc.as_mut() {
                let mut pc = sc.settings.data["pageCounts"].clone();
                if !pc.is_object() {
                    pc = json!({});
                }
                pc[book.as_str()] = json!(pages);
                sc.settings.set("pageCounts", pc);
            }
        }
        if let Some(t) = toast {
            st.toast = Some(t);
        }
        if go_export {
            if self.letter_save_layout(st) {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    ws.tool = super::BookTool::Export;
                }
            }
            return;
        }
        if save_clicked {
            self.letter_save_layout(st);
        }
    }
}

// ── preview stage ─────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn preview_panel(
    ui: &mut egui::Ui,
    p: Palette,
    print: &mut bool,
    zoom: &mut Option<f32>,
    laid: Option<&(Arc<Laid>, Arc<Vec<Picture>>, Duration)>,
    tex: &mut HashMap<usize, (u64, f32, egui::TextureHandle)>,
    asked: &mut HashSet<(usize, u32)>,
    px_tx: &Sender<Px>,
    gen: u64,
    pending: &mut usize,
    goto: &mut Option<usize>,
    busy: bool,
    fallback_msg: &str,
) -> bool {
    let w = ui.available_width().max(200.0);
    let h = ui.available_height().max(160.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    ui.painter().rect_filled(rect, 8.0, p.bg_secondary);
    ui.painter().rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(12.0);
    if inner.width() < 24.0 || inner.height() < 24.0 {
        return false;
    }
    let mut print_changed = false;
    let ppp = ui.ctx().pixels_per_point();
    let (tw0, th0) = laid
        .and_then(|(l, _, _)| l.pages.first().map(|pg| (pg.trim.2, pg.trim.3)))
        .unwrap_or((140.0, 210.0));
    let est_body_h = (inner.height() - 44.0).max(80.0);
    let fit_est = (((inner.width() - 72.0).max(30.0)) / (2.0 * tw0 + 12.0))
        .min(((est_body_h - 60.0).max(40.0)) / th0)
        .clamp(0.35, 8.0);

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner)
            .id_salt("letter-layout-stage")
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.set_width(inner.width());
            ui.set_height(inner.height());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if let Some(i) = kit::segmented(
                    ui,
                    &[(icons::PRINTER, "Impressão"), (icons::MONITOR, "Tela")],
                    if *print { 0 } else { 1 },
                    p,
                ) {
                    let np = i == 0;
                    if np != *print {
                        *print = np;
                        print_changed = true;
                    }
                }
                if busy {
                    ui.add(egui::Spinner::new().size(14.0).color(p.faint));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if let Some((l, _, _)) = laid {
                        let n = l.pages.len().max(1);
                        egui::ComboBox::from_id_salt("letter-layout-goto")
                            .width(122.0)
                            .selected_text(RichText::new("Ir para…").size(12.5))
                            .show_ui(ui, |ui| {
                                if l.toc.is_empty() {
                                    ui.label(
                                        RichText::new("Sem seções")
                                            .size(12.0)
                                            .color(p.faint),
                                    );
                                }
                                for t in &l.toc {
                                    let lab = if t.0 == "toc" {
                                        "Sumário".to_string()
                                    } else if let Some(rest) = t.0.strip_prefix("ch") {
                                        if rest.is_empty() {
                                            "Capítulo".to_string()
                                        } else {
                                            format!("Capítulo {rest}")
                                        }
                                    } else if let Some(rest) = t.0.strip_prefix("bm-") {
                                        rest.replace('-', " ").replace('_', " ")
                                    } else {
                                        t.0.clone()
                                    };
                                    if ui
                                        .selectable_label(false, format!("{lab} · p. {}", t.1))
                                        .clicked()
                                    {
                                        *goto = Some(t.1.clamp(1, n));
                                    }
                                }
                            });
                        ui.add_space(4.0);
                    }
                    let cur = (*zoom).unwrap_or(fit_est);
                    if kit::icon_button(ui, icons::ZOOM_IN, "Aproximar", false, p).clicked() {
                        *zoom = Some((cur * 1.2).min(8.0));
                    }
                    if kit::icon_button(ui, icons::ZOOM_OUT, "Afastar", false, p).clicked() {
                        *zoom = Some((cur / 1.2).max(0.3));
                    }
                    if kit::icon_button(
                        ui,
                        icons::MAXIMIZE,
                        "Ajustar à janela",
                        zoom.is_none(),
                        p,
                    )
                    .clicked()
                    {
                        *zoom = None;
                    }
                });
            });
            ui.add_space(8.0);
            let rem_h = (inner.bottom() - ui.cursor().top()).max(0.0);
            let Some((l, pics, _)) = laid else {
                let body_rect = Rect::from_min_size(
                    pos2(inner.left(), ui.cursor().top()),
                    vec2(inner.width(), rem_h.max(40.0)),
                );
                ui.painter().text(
                    body_rect.center(),
                    Align2::CENTER_CENTER,
                    fallback_msg,
                    FontId::proportional(12.5),
                    p.faint,
                );
                return;
            };
            let goto_page = goto.take();
            let body_w = inner.width();
            let z_fit = (((body_w - 72.0).max(30.0)) / (2.0 * tw0 + 12.0))
                .min(((rem_h - 60.0).max(40.0)) / th0)
                .clamp(0.35, 8.0);
            egui::ScrollArea::both()
                .id_salt("letter-layout-pages")
                .auto_shrink([false, false])
                .max_width(body_w)
                .max_height(rem_h)
                .show(ui, |ui| {
                    ui.set_min_width((body_w - 8.0).max(100.0));
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.add_space(16.0);
                    let n = l.pages.len();
                    if n == 0 {
                        ui.vertical_centered(|ui| {
                            ui.add_space(40.0);
                            ui.label(
                                RichText::new("O livro ainda não tem páginas para diagramar.")
                                    .size(12.5)
                                    .color(p.faint),
                            );
                        });
                        return;
                    }
                    let mut rows: Vec<Vec<usize>> = Vec::new();
                    if *print {
                        rows.push(vec![0]);
                        let mut i = 1;
                        while i < n {
                            rows.push((i..(i + 2).min(n)).collect());
                            i += 2;
                        }
                    } else {
                        let mut i = 0;
                        while i < n {
                            rows.push((i..(i + 2).min(n)).collect());
                            i += 2;
                        }
                    }
                    let (tw, th) = l
                        .pages
                        .first()
                        .map(|pg| (pg.trim.2, pg.trim.3))
                        .unwrap_or((140.0, 210.0));
                    let z = (*zoom).unwrap_or(z_fit);
                    let pw = tw * z;
                    let ph = th * z;
                    let full_w = (2.0 * pw + 12.0).max(body_w - 40.0);
                    for row in rows {
                        let (row_rect, _) =
                            ui.allocate_exact_size(vec2(full_w + 40.0, ph + 36.0), Sense::hover());
                        let cx = row_rect.center().x;
                        for &i in &row {
                            let Some(pg) = l.pages.get(i) else {
                                continue;
                            };
                            let left = if *print { pg.recto } else { i % 2 == 1 };
                            let x = if *print {
                                if left {
                                    cx
                                } else {
                                    cx - pw
                                }
                            } else if i % 2 == 0 {
                                cx - pw - 6.0
                            } else {
                                cx + 6.0
                            };
                            let pr = Rect::from_min_size(
                                pos2(x, row_rect.top() + 4.0),
                                vec2(pw, ph),
                            );
                            if goto_page == Some(pg.n) {
                                ui.scroll_to_rect(pr, Some(egui::Align::Center));
                            }
                            ui.painter().rect_filled(
                                pr.translate(vec2(0.0, 2.0)),
                                1.0,
                                Color32::from_black_alpha(if p.dark { 80 } else { 26 }),
                            );
                            let paper = Color32::from_rgb(pg.paper[0], pg.paper[1], pg.paper[2]);
                            ui.painter().rect_filled(pr, 0.0, paper);
                            if ui.is_rect_visible(pr) {
                                let ppm = ((z * ppp * 4.0).round() / 4.0).max(0.25);
                                let key = (i, (ppm * 100.0) as u32);
                                match tex.get(&i) {
                                    Some((g, m, t)) => {
                                        let full = vec2(pg.w.max(0.01), pg.h.max(0.01));
                                        let uv = Rect::from_min_size(
                                            pos2(pg.trim.0 / full.x, pg.trim.1 / full.y),
                                            vec2(
                                                (pg.trim.2 / full.x).max(0.0),
                                                (pg.trim.3 / full.y).max(0.0),
                                            ),
                                        );
                                        ui.painter().image(t.id(), pr, uv, Color32::WHITE);
                                        if (*g != gen || (*m - ppm).abs() > 0.01)
                                            && asked.insert(key)
                                        {
                                            spawn_raster(
                                                Arc::clone(l),
                                                Arc::clone(pics),
                                                i,
                                                ppm,
                                                (*px_tx).clone(),
                                                gen,
                                                &mut *pending,
                                            );
                                        }
                                    }
                                    None => {
                                        if asked.insert(key) {
                                            spawn_raster(
                                                Arc::clone(l),
                                                Arc::clone(pics),
                                                i,
                                                ppm,
                                                (*px_tx).clone(),
                                                gen,
                                                &mut *pending,
                                            );
                                        }
                                    }
                                }
                            }
                            if pg.kind == PageKind::Blank {
                                ui.painter().text(
                                    pr.center(),
                                    Align2::CENTER_CENTER,
                                    "em branco",
                                    FontId::proportional(11.0),
                                    p.faint,
                                );
                            }
                            ui.painter().text(
                                pos2(pr.center().x, pr.bottom() + 12.0),
                                Align2::CENTER_CENTER,
                                pg.n.to_string(),
                                FontId::monospace(11.0),
                                p.faint,
                            );
                        }
                        if *print && row.len() == 2 {
                            ui.painter().vline(
                                cx,
                                (row_rect.top() + 4.0)..=(row_rect.top() + 4.0 + ph),
                                Stroke::new(1.0_f32, Color32::from_black_alpha(30)),
                            );
                        }
                    }
                    ui.add_space(24.0);
                });
        },
    );
    print_changed
}

#[allow(clippy::too_many_arguments)]
fn spawn_raster(
    laid: Arc<Laid>,
    pics: Arc<Vec<Picture>>,
    i: usize,
    ppm: f32,
    tx: Sender<Px>,
    gen: u64,
    pending: &mut usize,
) {
    *pending += 1;
    rayon_spawn(move || {
        let db: Arc<FontDb> = crate::fonts::book_fonts();
        let Some(pg) = laid.pages.get(i) else {
            return;
        };
        let (w, h, px) = raster::render(pg, &db, pics.as_slice(), ppm);
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
        let _ = tx.send(Px {
            gen,
            page: i,
            ppm,
            img,
        });
    });
}

/// Background work on a small pool (pages are drawn in parallel).
fn rayon_spawn(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(f);
}

// ── settings side ─────────────────────────────────────────────────────────

fn side_ui(
    ui: &mut egui::Ui,
    p: Palette,
    cfg: &mut Json,
    open: &mut HashSet<&'static str>,
    changed: &mut bool,
) {
    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
    ui.spacing_mut().interact_size.y = 32.0;
    ui.add_space(4.0);
    section_title(ui, p, "Estilo do livro");
    ui.add_space(8.0);
    style_cards(ui, p, cfg, changed);
    ui.add_space(12.0);

    group(ui, p, open, "fmt", "Formato e margens", |ui| {
        fmt_group(ui, p, cfg, changed);
    });
    group(ui, p, open, "texto", "Texto", |ui| {
        text_group(ui, p, cfg, changed);
    });
    group(ui, p, open, "titulo", "Título do capítulo", |ui| {
        title_group(ui, p, cfg, changed);
    });
    group(ui, p, open, "rotulo", "Numeração do capítulo", |ui| {
        numbering_group(ui, p, cfg, changed);
    });
    group(ui, p, open, "abertura", "Abertura", |ui| {
        opening_group(ui, p, cfg, changed);
    });
    group(ui, p, open, "inicio", "Início do texto", |ui| {
        start_group(ui, p, cfg, changed);
    });
    group(
        ui,
        p,
        open,
        "pagina",
        "Cabeçalho e número de página",
        |ui| {
            running_group(ui, p, cfg, changed);
        },
    );
    group(ui, p, open, "cena", "Quebras de cena e partes", |ui| {
        scene_group(ui, p, cfg, changed);
    });
    group(ui, p, open, "cores", "Cores", |ui| {
        colors_group(ui, p, cfg, changed);
    });
    group(ui, p, open, "iniciais", "Páginas iniciais", |ui| {
        front_group(ui, p, cfg, changed);
    });
    hints_line(ui, p);
    ui.add_space(16.0);
}

fn section_title(ui: &mut egui::Ui, p: Palette, title: &str) {
    ui.label(
        RichText::new(title.to_uppercase())
            .font(kit::medium(11.5))
            .color(p.muted),
    );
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

fn style_cards(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    let card_w = ((ui.available_width() - 8.0) / 2.0).floor().max(120.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (_key, label, desc, set) in LAYOUT_PRESETS.iter() {
            let on = matches_style(cfg, set);
            let (rect, r) = ui.allocate_exact_size(vec2(card_w, 56.0), Sense::click());
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let fill = if on {
                p.accent_soft
            } else if r.hovered() {
                p.bg_hover
            } else {
                p.bg_secondary
            };
            ui.painter().rect(
                rect,
                6.0,
                fill,
                Stroke::new(1.0_f32, if on { p.accent_strong } else { p.border }),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.min + vec2(10.0, 8.0),
                Align2::LEFT_TOP,
                *label,
                kit::medium(12.5),
                p.text,
            );
            let g = crate::sc::enredo_ui::truncated(
                ui,
                *desc,
                FontId::proportional(11.0),
                p.faint,
                card_w - 20.0,
            );
            ui.painter()
                .galley(rect.min + vec2(10.0, 30.0), g, p.faint);
            if r.on_hover_text(*desc).clicked() {
                apply_style(cfg, set);
                *changed = true;
            }
        }
    });
}

fn group(
    ui: &mut egui::Ui,
    p: Palette,
    open: &mut HashSet<&'static str>,
    key: &'static str,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
) {
    let is_open = open.contains(key);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(rect, 6.0, p.bg_hover);
        }
        let glyph = if is_open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        ui.painter().text(
            pos2(rect.left() + 6.0, rect.center().y),
            Align2::LEFT_CENTER,
            glyph,
            kit::icon_font(12.0),
            p.muted,
        );
        ui.painter().text(
            pos2(rect.left() + 24.0, rect.center().y),
            Align2::LEFT_CENTER,
            title,
            kit::medium(12.5),
            p.text,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        if is_open {
            open.remove(key);
        } else {
            open.insert(key);
        }
    }
    if is_open {
        ui.add_space(4.0);
        body(ui);
    }
    ui.add_space(8.0);
    kit::hairline(ui, p);
    ui.add_space(8.0);
}

fn bool_val(cfg: &Json, key: &str) -> bool {
    cfg[key].as_bool().unwrap_or_else(|| {
        book::DEFAULT_LAYOUT
            .get(key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    })
}

fn num_val(cfg: &Json, key: &str, min: f32) -> f32 {
    cfg[key]
        .as_f64()
        .or_else(|| book::DEFAULT_LAYOUT.get(key).and_then(|v| v.as_f64()))
        .unwrap_or(min as f64) as f32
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

fn toggle_cfg(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, label: &str, key: &str, changed: &mut bool) {
    let mut v = bool_val(cfg, key);
    row_control(ui, p, label, |ui| {
        if kit::toggle(ui, &mut v, p).changed() {
            cfg[key] = json!(v);
            *changed = true;
        }
    });
}

fn number_cfg(
    ui: &mut egui::Ui,
    p: Palette,
    cfg: &mut Json,
    label: &str,
    key: &str,
    min: f32,
    max: f32,
    step: f32,
    suffix: &str,
    changed: &mut bool,
) {
    let mut v = num_val(cfg, key, min);
    row_control(ui, p, label, |ui| {
        let r = ui
            .scope(|ui| {
                ui.style_mut().override_font_id = Some(FontId::monospace(12.5));
                ui.spacing_mut().interact_size.y = 32.0;
                ui.add(
                    egui::DragValue::new(&mut v)
                        .range(min..=max)
                        .speed(step)
                        .suffix(suffix)
                        .min_size(vec2(104.0, 32.0)),
                )
            })
            .inner;
        if r.changed() {
            let rounded = if step < 1.0 {
                ((v as f64) * 100.0).round() / 100.0
            } else {
                (v as f64).round()
            };
            cfg[key] = json!(rounded);
            *changed = true;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn slider_cfg(
    ui: &mut egui::Ui,
    p: Palette,
    cfg: &mut Json,
    label: &str,
    key: &str,
    min: f32,
    max: f32,
    step: f32,
    decimals: usize,
    suffix: &str,
    changed: &mut bool,
) {
    let mut v = num_val(cfg, key, min);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{}{}", fmt_dec(v, decimals), suffix))
                    .font(FontId::monospace(12.0))
                    .color(p.muted),
            );
        });
    });
    ui.add_space(4.0);
    let w = (ui.available_width() - 4.0).max(80.0);
    let step_f = step as f64;
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = w;
            ui.add(
                egui::Slider::new(&mut v, min..=max)
                    .step_by(step_f)
                    .show_value(false),
            )
        })
        .inner;
    if r.changed() {
        let rounded = ((v as f64) / step_f).round() * step_f;
        let rounded = (rounded * 1000.0).round() / 1000.0;
        cfg[key] = json!(rounded);
        *changed = true;
    }
    ui.add_space(8.0);
}

#[allow(clippy::too_many_arguments)]
fn choice_cfg(
    ui: &mut egui::Ui,
    p: Palette,
    cfg: &mut Json,
    label: &str,
    key: &str,
    opts: &[(&str, &str)],
    width: f32,
    changed: &mut bool,
) {
    let num = cfg[key].is_number() || key == "tituloPeso";
    let cur = match &cfg[key] {
        Json::String(s) => s.clone(),
        Json::Number(n) => n
            .as_i64()
            .map(|i| i.to_string())
            .or_else(|| {
                n.as_f64()
                    .filter(|f| f.fract() == 0.0)
                    .map(|f| format!("{f:.0}"))
            })
            .unwrap_or_else(|| n.to_string()),
        _ => String::new(),
    };
    let shown = opts
        .iter()
        .find(|o| o.0 == cur)
        .map(|o| o.1.to_string())
        .unwrap_or_else(|| {
            if cur.is_empty() {
                opts.first().map(|o| o.1.to_string()).unwrap_or_default()
            } else {
                cur.clone()
            }
        });
    row_control(ui, p, label, |ui| {
        egui::ComboBox::from_id_salt(("letter-layout-choice", key))
            .width(width)
            .selected_text(RichText::new(shown).size(12.5))
            .show_ui(ui, |ui| {
                for (k, l) in opts {
                    if ui.selectable_label(cur == *k, *l).clicked() {
                        cfg[key] = if num {
                            json!(k.parse::<i64>().unwrap_or(0))
                        } else {
                            json!(*k)
                        };
                        *changed = true;
                    }
                }
            });
    });
}

fn text_cfg(
    ui: &mut egui::Ui,
    p: Palette,
    cfg: &mut Json,
    label: &str,
    key: &str,
    hint: &str,
    width: f32,
    changed: &mut bool,
) {
    let mut v = cfg[key].as_str().unwrap_or("").to_string();
    row_control(ui, p, label, |ui| {
        let r = ui.add(
            egui::TextEdit::singleline(&mut v)
                .desired_width(width)
                .hint_text(RichText::new(hint).size(12.0).color(p.faint))
                .margin(egui::Margin::symmetric(8, 7)),
        );
        if r.changed() {
            cfg[key] = json!(v);
            *changed = true;
        }
    });
}

fn pick_text_cfg(
    ui: &mut egui::Ui,
    p: Palette,
    cfg: &mut Json,
    label: &str,
    key: &str,
    opts: &[(&str, &str)],
    changed: &mut bool,
) {
    let mut v = cfg[key].as_str().unwrap_or("").to_string();
    row_control(ui, p, label, |ui| {
        ui.menu_button(kit::icon(icons::CHEVRON_DOWN, 13.0).color(p.muted), |ui| {
            for (k, l) in opts {
                if ui.selectable_label(v == *k, *l).clicked() {
                    v = (*k).to_string();
                    cfg[key] = json!(*k);
                    *changed = true;
                    ui.close();
                }
            }
        });
        let r = ui.add(
            egui::TextEdit::singleline(&mut v)
                .desired_width(118.0)
                .margin(egui::Margin::symmetric(8, 7)),
        );
        if r.changed() {
            cfg[key] = json!(v);
            *changed = true;
        }
    });
}

fn color_cfg(
    ui: &mut egui::Ui,
    p: Palette,
    cfg: &mut Json,
    label: &str,
    key: &str,
    auto: &str,
    changed: &mut bool,
) {
    let default_val = book::DEFAULT_LAYOUT
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_default();
    let raw = cfg[key].as_str().unwrap_or("").to_string();
    let cur = if raw.is_empty() {
        auto.to_string()
    } else {
        raw.clone()
    };
    let c = style::hex_color(&cur)
        .or_else(|| style::hex_color(auto))
        .unwrap_or(p.bg_active);
    let mut rgb = [c.r(), c.g(), c.b()];
    let id = ui.make_persistent_id(("letter-layout-hex", key));
    let stored = ui.data(|d| d.get_temp::<String>(id));
    let mut buf = stored.unwrap_or_else(|| cur.clone());
    let differs = cfg[key] != json!(default_val);
    let mut ch = false;
    row_control(ui, p, label, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if kit::icon_button(ui, icons::ROTATE_CCW, "Voltar à cor padrão", false, p).clicked()
            && differs
        {
            cfg[key] = json!(default_val);
            ch = true;
            ui.data_mut(|d| d.remove::<String>(id));
        }
        let r = ui.add(
            egui::TextEdit::singleline(&mut buf)
                .desired_width(76.0)
                .margin(egui::Margin::symmetric(6, 7))
                .font(FontId::monospace(11.5)),
        );
        if r.changed() {
            let t = buf.trim();
            let hex = if t.starts_with('#') {
                t.to_string()
            } else {
                format!("#{t}")
            };
            if style::hex_color(&hex).is_some() && cfg[key] != json!(hex) {
                cfg[key] = json!(hex);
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
            cfg[key] = json!(hex);
            ch = true;
            ui.data_mut(|d| d.remove::<String>(id));
        }
    });
    if ch {
        *changed = true;
    }
}

fn font_cfg(
    ui: &mut egui::Ui,
    p: Palette,
    cfg: &mut Json,
    label: &str,
    key: &str,
    changed: &mut bool,
) {
    let cur = cfg[key].as_str().unwrap_or("").to_string();
    let families = crate::sc::diagramacao_ui::font_families();
    let shown = if cur.is_empty() {
        "Padrão".to_string()
    } else {
        cur.clone()
    };
    row_control(ui, p, label, |ui| {
        egui::ComboBox::from_id_salt(("letter-layout-font", key))
            .width(168.0)
            .height(320.0)
            .selected_text(RichText::new(shown).size(12.5))
            .show_ui(ui, |ui| {
                for f in &families {
                    if ui
                        .selectable_label(cur.eq_ignore_ascii_case(f), f.as_str())
                        .clicked()
                    {
                        cfg[key] = json!(f);
                        *changed = true;
                    }
                }
            });
    });
    let missing = !cur.is_empty()
        && !families.iter().any(|f| f.eq_ignore_ascii_case(&cur))
        && !cur.eq_ignore_ascii_case("cormorant");
    if missing {
        let fb = if key == "fonte" {
            "EB Garamond"
        } else {
            "Cormorant Garamond"
        };
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "\"{cur}\" não está instalada: o livro usa {fb} no lugar."
                ))
                .size(11.5)
                .color(p.faint),
            )
            .wrap(),
        );
        ui.add_space(8.0);
    }
}

fn fmt_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    let cur = cfg["formato"].as_str().unwrap_or("14x21").to_string();
    row_control(ui, p, "Tamanho", |ui| {
        egui::ComboBox::from_id_salt("letter-layout-fmt")
            .width(184.0)
            .selected_text(RichText::new(
                TRIM_PRESETS
                    .iter()
                    .find(|t| t.0 == cur)
                    .map(|t| t.1)
                    .unwrap_or("Personalizado"),
            ).size(12.5))
            .show_ui(ui, |ui| {
                for t in TRIM_PRESETS {
                    if ui.selectable_label(cur == t.0, t.1).clicked() {
                        cfg["formato"] = json!(t.0);
                        if t.0 != "custom" {
                            cfg["largura"] = json!(t.2);
                            cfg["altura"] = json!(t.3);
                        }
                        *changed = true;
                    }
                }
            });
    });
    if cur == "custom" {
        number_cfg(ui, p, cfg, "Largura", "largura", 80.0, 300.0, 1.0, " mm", changed);
        number_cfg(ui, p, cfg, "Altura", "altura", 100.0, 400.0, 1.0, " mm", changed);
    }
    ui.label(RichText::new("Margens").size(11.5).color(p.muted));
    ui.add_space(4.0);
    for (k, lab) in [
        ("superior", "Topo"),
        ("externa", "Fora"),
        ("inferior", "Pé"),
        ("interna", "Lombada"),
    ] {
        let mut v = cfg["margens"][k].as_f64().unwrap_or(15.0) as f32;
        row_control(ui, p, lab, |ui| {
            let r = ui
                .scope(|ui| {
                    ui.style_mut().override_font_id = Some(FontId::monospace(12.5));
                    ui.spacing_mut().interact_size.y = 32.0;
                    ui.add(
                        egui::DragValue::new(&mut v)
                            .range(3.0..=60.0)
                            .speed(0.25)
                            .suffix(" mm")
                            .min_size(vec2(104.0, 32.0)),
                    )
                })
                .inner;
            if r.changed() {
                cfg["margens"][k] = json!(((v as f64) * 100.0).round() / 100.0);
                *changed = true;
            }
        });
    }
    number_cfg(ui, p, cfg, "Sangria", "sangria", 0.0, 10.0, 0.1, " mm", changed);
    let paper = cfg["papel"].as_str().unwrap_or("polen80").to_string();
    row_control(ui, p, "Papel", |ui| {
        egui::ComboBox::from_id_salt("letter-layout-paper")
            .width(172.0)
            .selected_text(
                RichText::new(
                    PAPERS
                        .iter()
                        .find(|x| x.0 == paper)
                        .map(|x| x.1)
                        .unwrap_or("—"),
                )
                .size(12.5),
            )
            .show_ui(ui, |ui| {
                for x in PAPERS {
                    if ui.selectable_label(paper == x.0, x.1).clicked() {
                        cfg["papel"] = json!(x.0);
                        *changed = true;
                    }
                }
            });
    });
    ui.add(
        egui::Label::new(
            RichText::new("O papel define a espessura da lombada.")
                .size(11.5)
                .color(p.faint),
        )
        .wrap(),
    );
    ui.add_space(8.0);
}

fn text_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    font_cfg(ui, p, cfg, "Fonte do texto", "fonte", changed);
    slider_cfg(ui, p, cfg, "Corpo (pt)", "corpo", 8.0, 14.0, 0.25, 2, " pt", changed);
    slider_cfg(ui, p, cfg, "Entrelinha", "entrelinha", 1.1, 2.0, 0.05, 2, "", changed);
    slider_cfg(ui, p, cfg, "Recuo de parágrafo (em)", "recuo", 0.0, 3.0, 0.1, 1, " em", changed);
    choice_cfg(
        ui,
        p,
        cfg,
        "Entre parágrafos",
        "espacoParagrafo",
        &[
            ("auto", "Automático"),
            ("nenhum", "Nenhum"),
            ("meia", "Meia linha"),
            ("linha", "Uma linha"),
        ],
        168.0,
        changed,
    );
    toggle_cfg(ui, p, cfg, "Justificar", "justificar", changed);
    toggle_cfg(ui, p, cfg, "Hifenização automática", "hifenizar", changed);
}

fn title_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    font_cfg(ui, p, cfg, "Fonte dos títulos", "fonteTitulos", changed);
    slider_cfg(ui, p, cfg, "Tamanho (em)", "tituloTamanho", 1.0, 4.5, 0.05, 2, " em", changed);
    choice_cfg(
        ui,
        p,
        cfg,
        "Peso",
        "tituloPeso",
        &[
            ("300", "Leve"),
            ("400", "Normal"),
            ("500", "Médio"),
            ("600", "Seminegrito"),
            ("700", "Negrito"),
            ("900", "Black"),
        ],
        168.0,
        changed,
    );
    choice_cfg(
        ui,
        p,
        cfg,
        "Caixa",
        "tituloCaixa",
        &[
            ("normal", "Como escrito"),
            ("alta", "MAIÚSCULAS"),
            ("versalete", "Versalete"),
            ("versalete-total", "VERSALETE TOTAL"),
        ],
        168.0,
        changed,
    );
    toggle_cfg(ui, p, cfg, "Itálico", "tituloItalico", changed);
    slider_cfg(
        ui,
        p,
        cfg,
        "Espaço entre letras (em)",
        "tituloEspacamento",
        0.0,
        0.6,
        0.01,
        2,
        " em",
        changed,
    );
    choice_cfg(
        ui,
        p,
        cfg,
        "Alinhamento",
        "tituloAlinhamento",
        &[
            ("centro", "Centralizado"),
            ("esquerda", "À esquerda"),
            ("direita", "À direita"),
        ],
        168.0,
        changed,
    );
}

fn numbering_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    choice_cfg(
        ui,
        p,
        cfg,
        "Número",
        "numeracaoCapitulo",
        &[
            ("extenso", "Por extenso (Um)"),
            ("romano", "Romano (I)"),
            ("numero", "Algarismo (1)"),
            ("so-extenso", "Só por extenso"),
            ("so-numero", "Só o algarismo"),
            ("so-romano", "Só o romano"),
            ("nenhum", "Sem número"),
        ],
        168.0,
        changed,
    );
    let mode = cfg["numeracaoCapitulo"]
        .as_str()
        .unwrap_or("extenso")
        .to_string();
    if mode != "nenhum" {
        if !mode.starts_with("so-") {
            text_cfg(ui, p, cfg, "Prefixo", "rotuloPrefixo", "Capítulo", 140.0, changed);
        }
        choice_cfg(
            ui,
            p,
            cfg,
            "Posição",
            "rotuloPosicao",
            &[("acima", "Acima do título"), ("abaixo", "Abaixo do título")],
            168.0,
            changed,
        );
        slider_cfg(ui, p, cfg, "Tamanho (em)", "rotuloTamanho", 0.6, 6.0, 0.05, 2, " em", changed);
        choice_cfg(
            ui,
            p,
            cfg,
            "Caixa",
            "rotuloCaixa",
            &[
                ("versalete", "Versalete"),
                ("versalete-total", "VERSALETE TOTAL"),
                ("alta", "MAIÚSCULAS"),
                ("normal", "Como escrito"),
            ],
            168.0,
            changed,
        );
    }
}

fn opening_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    toggle_cfg(ui, p, cfg, "Começar na página ímpar", "aberturaImpar", changed);
    slider_cfg(ui, p, cfg, "Descida da abertura (%)", "descida", 0.0, 60.0, 1.0, 0, " %", changed);
    choice_cfg(
        ui,
        p,
        cfg,
        "Fio decorativo",
        "fio",
        &[
            ("nenhum", "Nenhum"),
            ("fino", "Fio fino"),
            ("curto", "Fio curto"),
            ("duplo", "Fio duplo"),
            ("pontilhado", "Pontilhado"),
            ("largo", "De margem a margem"),
        ],
        168.0,
        changed,
    );
    if cfg["fio"].as_str().is_some_and(|f| f != "nenhum") {
        choice_cfg(
            ui,
            p,
            cfg,
            "Lugar do fio",
            "fioLugar",
            &[
                ("abaixo", "Depois do título"),
                ("entre", "Entre o número e o título"),
            ],
            168.0,
            changed,
        );
    }
    pick_text_cfg(ui, p, cfg, "Ornamento", "ornamentoAbertura", &ORNAMENTS, changed);
}

fn start_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    toggle_cfg(ui, p, cfg, "Capitular (letra grande)", "capitular", changed);
    if bool_val(cfg, "capitular") {
        slider_cfg(ui, p, cfg, "Altura (linhas)", "capitularLinhas", 2.0, 6.0, 1.0, 0, "", changed);
        choice_cfg(
            ui,
            p,
            cfg,
            "Tipo",
            "capitularEstilo",
            &[("afundada", "Afundada no texto"), ("elevada", "Elevada")],
            168.0,
            changed,
        );
    }
    toggle_cfg(ui, p, cfg, "Versalete no começo", "versaleteInicio", changed);
    if bool_val(cfg, "versaleteInicio") {
        choice_cfg(
            ui,
            p,
            cfg,
            "Alcance",
            "versaleteAlcance",
            &[
                ("linha", "Primeira linha inteira"),
                ("palavras", "Primeiras palavras"),
            ],
            168.0,
            changed,
        );
    }
}

fn running_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    toggle_cfg(ui, p, cfg, "Cabeçalho corrente", "cabecalho", changed);
    if bool_val(cfg, "cabecalho") {
        let what = [
            ("livro", "Título do livro"),
            ("autor", "Autor"),
            ("capitulo", "Título do capítulo"),
            ("nada", "Nada"),
        ];
        choice_cfg(ui, p, cfg, "Página da esquerda", "cabecalhoVerso", &what, 168.0, changed);
        choice_cfg(ui, p, cfg, "Página da direita", "cabecalhoRecto", &what, 168.0, changed);
        choice_cfg(
            ui,
            p,
            cfg,
            "Estilo",
            "cabecalhoEstilo",
            &[
                ("versalete", "Versalete"),
                ("italico", "Itálico"),
                ("alta", "MAIÚSCULAS pequenas"),
                ("normal", "Normal"),
            ],
            168.0,
            changed,
        );
        choice_cfg(
            ui,
            p,
            cfg,
            "Fonte",
            "cabecalhoFonte",
            &[("texto", "Do texto"), ("titulos", "Dos títulos")],
            168.0,
            changed,
        );
    }
    choice_cfg(
        ui,
        p,
        cfg,
        "Número de página",
        "folio",
        &[
            ("externo", "Lado externo"),
            ("centro", "Centro"),
            ("interno", "Lado interno"),
            ("nenhum", "Sem número"),
        ],
        156.0,
        changed,
    );
    if cfg["folio"].as_str() != Some("nenhum") {
        choice_cfg(
            ui,
            p,
            cfg,
            "Posição",
            "folioPosicao",
            &[("pe", "No pé da página"), ("topo", "No topo")],
            168.0,
            changed,
        );
        pick_text_cfg(
            ui,
            p,
            cfg,
            "Formato",
            "folioFormato",
            &[
                ("{n}", "12"),
                ("— {n} —", "— 12 —"),
                ("· {n} ·", "· 12 ·"),
                ("[ {n} ]", "[ 12 ]"),
                ("{n} ❧", "12 ❧"),
                ("~ {n} ~", "~ 12 ~"),
            ],
            changed,
        );
        choice_cfg(
            ui,
            p,
            cfg,
            "Algarismos",
            "folioAlgarismos",
            &[("antigo", "Antigos"), ("alinhado", "Alinhados")],
            168.0,
            changed,
        );
        toggle_cfg(
            ui,
            p,
            cfg,
            "Mostrar na abertura do capítulo",
            "folioAbertura",
            changed,
        );
    }
}

fn scene_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    pick_text_cfg(ui, p, cfg, "Quebra de cena", "ornamento", &ORNAMENTS, changed);
    text_cfg(ui, p, cfg, "Rótulo das partes", "rotuloParte", "Parte", 140.0, changed);
}

fn colors_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    color_cfg(ui, p, cfg, "Texto", "corTexto", "#1a1410", changed);
    color_cfg(ui, p, cfg, "Títulos", "corTitulos", "#1a1410", changed);
    color_cfg(ui, p, cfg, "Destaque", "corDestaque", "#8a6d3b", changed);
    color_cfg(ui, p, cfg, "Capitular", "capitularCor", "#3d2b1a", changed);
    color_cfg(ui, p, cfg, "Papel", "corPapel", "#ffffff", changed);
}

fn front_group(ui: &mut egui::Ui, p: Palette, cfg: &mut Json, changed: &mut bool) {
    for (k, l) in [
        ("falsaFolha", "Falsa folha de rosto"),
        ("rosto", "Folha de rosto"),
        ("creditos", "Créditos / copyright"),
        ("dedicatoria", "Dedicatória"),
        ("sumario", "Sumário"),
    ] {
        let mut v = cfg["paginasIniciais"][k].as_bool().unwrap_or(true);
        row_control(ui, p, l, |ui| {
            if kit::toggle(ui, &mut v, p).changed() {
                cfg["paginasIniciais"][k] = json!(v);
                *changed = true;
            }
        });
    }
    ui.add(
        egui::Label::new(
            RichText::new(
                "Dedicatória, epígrafe, ISBN e editora ficam nas propriedades da nota do livro; \"Agradecimentos\" e \"Sobre o autor\" vêm das seções com esses nomes.",
            )
            .size(11.5)
            .color(p.faint),
        )
        .wrap(),
    );
    ui.add_space(8.0);
}
