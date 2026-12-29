//! Diagramação: the book's look as a native type-setting screen. Ready-made
//! styles, format, margins, text, opening, running heads and folios are edited
//! on the left; on the right the first chapter page is really typeset in the
//! background with the same engine the PDF uses.

use super::style;
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{self, vec2, RichText, Sense, Stroke};
use serde_json::{json, Value as Json};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use techne_core::scriptorium::book::{self, LAYOUT_PRESETS, PAPERS, TRIM_PRESETS};
use techne_core::scriptorium::export::Options;
use techne_core::typeset::{layout, model, raster};

struct Preview {
    key: String,
    img: egui::ColorImage,
    pages: usize,
    page_no: usize,
    spine: f64,
}

pub struct LayoutState {
    pub dirty: bool,
    loaded: bool,
    book: Option<String>,
    cfg: Json,
    edited: Option<Instant>,
    want: Option<Instant>,
    job: Option<Receiver<Preview>>,
    tex: Option<(String, egui::TextureHandle, egui::Vec2)>,
    pages: Option<usize>,
    spine: f64,
    page_no: usize,
    out: Option<Receiver<Result<std::path::PathBuf, String>>>,
}

impl Default for LayoutState {
    fn default() -> LayoutState {
        LayoutState {
            dirty: false,
            loaded: false,
            book: None,
            cfg: Json::Null,
            edited: None,
            want: None,
            job: None,
            tex: None,
            pages: None,
            spine: 0.0,
            page_no: 1,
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
                st.toast = Some(format!("Não foi possível ler o livro para salvar a diagramação: {e}"));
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
                ws.layout.cfg = cfg;
                ws.layout.loaded = true;
                ws.layout.book = Some(book.clone());
                ws.layout.dirty = false;
                ws.layout.tex = None;
                ws.layout.job = None;
                ws.layout.pages = None;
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
        let saving = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.layout.dirty);
        if saving {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }

        let root = self
            .vault
            .as_ref()
            .map(|v| v.root.clone())
            .unwrap_or_default();
        let index = self.vault.as_ref().map(|v| v.index.clone());
        let author = self.letter_author();
        let (opts, typo) = match self.sc.as_ref() {
            Some(sc) => (
                Options {
                    typography: sc.settings.data["tipografia"] != false,
                    soft_break: sc.settings.str("quebraSimples", "paragrafo"),
                    author: author.clone(),
                },
                sc.settings.data["tipografia"] != false,
            ),
            None => (Options::default(), true),
        };
        let _ = typo;

        let mut save_now = false;
        let mut go_export = false;
        let mut pages_found: Option<usize> = None;
        let mut changed = false;

        {
            let Some(ws) = st.literature.workspace.as_mut() else {
                return;
            };
            let LayoutState {
                dirty,
                cfg,
                edited,
                want,
                job,
                tex,
                pages,
                spine,
                page_no,
                out,
                ..
            } = &mut ws.layout;
            let mut subtitle = b.title.clone();
            if let Some(pgs) = *pages {
                subtitle.push_str(
                    &format!(" · {pgs} páginas · lombada {:.1} mm", *spine).replace('.', ","),
                );
            }
            if job.is_some() {
                subtitle.push_str(" · diagramando…");
            }
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        RichText::new("Diagramação")
                            .font(kit::serif(24.0))
                            .color(p.text),
                    );
                    ui.add(
                        egui::Label::new(RichText::new(&subtitle).size(12.0).color(p.faint))
                            .truncate(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    style::save_state(ui, *dirty, p);
                    if kit::button(ui, Some(icons::DOWNLOAD), "Exportar livro…", p).clicked() {
                        go_export = true;
                    }
                });
            });
            ui.add_space(8.0);
            let avail_h = ui.available_height().max(240.0);
            let controls_w = 330.0f32.min(ui.available_width() * 0.4);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(controls_w, avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(controls_w);
                        egui::ScrollArea::vertical()
                            .id_salt("letter-layout-controls")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                style::section_head(ui, "estilo do livro", "", p);
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                    for (_key, label, desc, set) in LAYOUT_PRESETS.iter() {
                                        let on = matches_style(cfg, set);
                                        let (rect, r) = ui
                                            .allocate_exact_size(vec2(142.0, 52.0), Sense::click());
                                        ui.painter().rect(
                                            rect,
                                            4.0,
                                            if on {
                                                p.accent_soft
                                            } else if r.hovered() {
                                                p.bg_hover
                                            } else {
                                                p.bg
                                            },
                                            Stroke::new(
                                                1.0_f32,
                                                if on { p.accent_strong } else { p.border },
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        ui.painter().text(
                                            rect.min + vec2(9.0, 8.0),
                                            egui::Align2::LEFT_TOP,
                                            *label,
                                            kit::medium(12.0),
                                            p.text,
                                        );
                                        let g = crate::sc::enredo_ui::truncated(
                                            ui,
                                            desc,
                                            egui::FontId::proportional(10.0),
                                            p.faint,
                                            126.0,
                                        );
                                        ui.painter().galley(rect.min + vec2(9.0, 29.0), g, p.faint);
                                        if r.on_hover_text(*desc).clicked() {
                                            apply_style(cfg, set);
                                            changed = true;
                                        }
                                    }
                                });
                                ui.add_space(10.0);
                                kit::hairline(ui, p);
                                ui.add_space(8.0);
                                style::section_head(ui, "formato e margens", "", p);
                                ui.add_space(4.0);
                                let cur_fmt =
                                    cfg["formato"].as_str().unwrap_or("14x21").to_string();
                                row(ui, p, "Tamanho", |ui| {
                                    egui::ComboBox::from_id_salt("letter-layout-fmt")
                                        .width(160.0)
                                        .selected_text(
                                            TRIM_PRESETS
                                                .iter()
                                                .find(|t| t.0 == cur_fmt)
                                                .map(|t| t.1)
                                                .unwrap_or("Personalizado"),
                                        )
                                        .show_ui(ui, |ui| {
                                            for t in TRIM_PRESETS {
                                                if ui
                                                    .selectable_label(cur_fmt == t.0, t.1)
                                                    .clicked()
                                                {
                                                    cfg["formato"] = json!(t.0);
                                                    if t.0 != "custom" {
                                                        cfg["largura"] = json!(t.2);
                                                        cfg["altura"] = json!(t.3);
                                                    }
                                                    changed = true;
                                                }
                                            }
                                        });
                                });
                                if cur_fmt == "custom" {
                                    number(
                                        ui,
                                        p,
                                        "Largura (mm)",
                                        cfg,
                                        "largura",
                                        80.0,
                                        300.0,
                                        1.0,
                                        &mut changed,
                                    );
                                    number(
                                        ui,
                                        p,
                                        "Altura (mm)",
                                        cfg,
                                        "altura",
                                        100.0,
                                        400.0,
                                        1.0,
                                        &mut changed,
                                    );
                                }
                                for (k, l) in [
                                    ("superior", "Margem topo"),
                                    ("externa", "Margem fora"),
                                    ("inferior", "Margem pé"),
                                    ("interna", "Margem lombada"),
                                ] {
                                    let mut v = cfg["margens"][k].as_f64().unwrap_or(15.0) as f32;
                                    row(ui, p, l, |ui| {
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut v)
                                                    .range(3.0..=60.0)
                                                    .speed(0.25)
                                                    .suffix(" mm"),
                                            )
                                            .changed()
                                        {
                                            cfg["margens"][k] = json!(v);
                                            changed = true;
                                        }
                                    });
                                }
                                let paper = cfg["papel"].as_str().unwrap_or("polen80").to_string();
                                row(ui, p, "Papel", |ui| {
                                    egui::ComboBox::from_id_salt("letter-layout-paper")
                                        .width(160.0)
                                        .selected_text(
                                            PAPERS
                                                .iter()
                                                .find(|x| x.0 == paper)
                                                .map(|x| x.1)
                                                .unwrap_or(""),
                                        )
                                        .show_ui(ui, |ui| {
                                            for x in PAPERS {
                                                if ui.selectable_label(paper == x.0, x.1).clicked()
                                                {
                                                    cfg["papel"] = json!(x.0);
                                                    changed = true;
                                                }
                                            }
                                        });
                                });
                                ui.add_space(8.0);
                                kit::hairline(ui, p);
                                ui.add_space(8.0);
                                style::section_head(ui, "texto", "", p);
                                ui.add_space(4.0);
                                let families = crate::sc::diagramacao_ui::font_families();
                                let cur_font = cfg["fonte"].as_str().unwrap_or("").to_string();
                                row(ui, p, "Fonte", |ui| {
                                    egui::ComboBox::from_id_salt("letter-layout-font")
                                        .width(160.0)
                                        .selected_text(if cur_font.is_empty() {
                                            "Padrão".to_string()
                                        } else {
                                            cur_font.clone()
                                        })
                                        .height(300.0)
                                        .show_ui(ui, |ui| {
                                            for f in &families {
                                                if ui
                                                    .selectable_label(
                                                        cur_font.eq_ignore_ascii_case(f),
                                                        f.as_str(),
                                                    )
                                                    .clicked()
                                                {
                                                    cfg["fonte"] = json!(f);
                                                    changed = true;
                                                }
                                            }
                                        });
                                });
                                slider(
                                    ui,
                                    p,
                                    "Corpo (pt)",
                                    cfg,
                                    "corpo",
                                    8.0,
                                    14.0,
                                    0.25,
                                    &mut changed,
                                );
                                slider(
                                    ui,
                                    p,
                                    "Entrelinha",
                                    cfg,
                                    "entrelinha",
                                    1.1,
                                    2.0,
                                    0.05,
                                    &mut changed,
                                );
                                slider(
                                    ui,
                                    p,
                                    "Recuo (em)",
                                    cfg,
                                    "recuo",
                                    0.0,
                                    3.0,
                                    0.1,
                                    &mut changed,
                                );
                                toggle(ui, p, "Justificar", cfg, "justificar", &mut changed);
                                toggle(ui, p, "Hifenizar", cfg, "hifenizar", &mut changed);
                                ui.add_space(8.0);
                                kit::hairline(ui, p);
                                ui.add_space(8.0);
                                style::section_head(ui, "abertura e página", "", p);
                                ui.add_space(4.0);
                                toggle(ui, p, "Capitular", cfg, "capitular", &mut changed);
                                toggle(
                                    ui,
                                    p,
                                    "Versalete no início",
                                    cfg,
                                    "versaleteInicio",
                                    &mut changed,
                                );
                                toggle(
                                    ui,
                                    p,
                                    "Começar em página ímpar",
                                    cfg,
                                    "aberturaImpar",
                                    &mut changed,
                                );
                                toggle(ui, p, "Cabeçalho corrente", cfg, "cabecalho", &mut changed);
                                let folio = cfg["folio"].as_str().unwrap_or("externo").to_string();
                                row(ui, p, "Número de página", |ui| {
                                    let label = [
                                        ("externo", "Lado externo"),
                                        ("centro", "Centro"),
                                        ("interno", "Lado interno"),
                                        ("nenhum", "Sem número"),
                                    ]
                                    .iter()
                                    .find(|x| x.0 == folio)
                                    .map(|x| x.1)
                                    .unwrap_or("Lado externo");
                                    egui::ComboBox::from_id_salt("letter-layout-folio")
                                        .width(150.0)
                                        .selected_text(label)
                                        .show_ui(ui, |ui| {
                                            for (k, l) in [
                                                ("externo", "Lado externo"),
                                                ("centro", "Centro"),
                                                ("interno", "Lado interno"),
                                                ("nenhum", "Sem número"),
                                            ] {
                                                if ui.selectable_label(folio == k, l).clicked() {
                                                    cfg["folio"] = json!(k);
                                                    changed = true;
                                                }
                                            }
                                        });
                                });
                                let orn =
                                    cfg["ornamentoAbertura"].as_str().unwrap_or("").to_string();
                                row(ui, p, "Ornamento", |ui| {
                                    let mut v = orn.clone();
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut v)
                                                .desired_width(72.0)
                                                .margin(egui::Margin::symmetric(6, 4)),
                                        )
                                        .changed()
                                    {
                                        cfg["ornamentoAbertura"] = json!(v);
                                        changed = true;
                                    }
                                });
                                ui.add_space(8.0);
                                kit::hairline(ui, p);
                                ui.add_space(8.0);
                                style::section_head(ui, "cores", "", p);
                                ui.add_space(4.0);
                                hex_row(ui, p, "Texto", cfg, "corTexto", "#1a1410", &mut changed);
                                hex_row(ui, p, "Papel", cfg, "corPapel", "#ffffff", &mut changed);
                                ui.add_space(10.0);
                                style::hints(ui, &[("esc", "estante"), ("⌘s", "salvar")], p);
                            });
                    },
                );
                let r = ui.available_rect_before_wrap();
                ui.painter()
                    .vline(r.left() - 8.0, r.y_range(), Stroke::new(1.0_f32, p.border));
                ui.add_space(18.0);

                // ── real page preview ──────────────────────────────────────
                ui.vertical(|ui| {
                    let key = format!("{}|{}|{}", cfg, opts.typography, content_sig);
                    let matching_now = tex.as_ref().is_some_and(|(k, _, _)| k == &key);
                    if !matching_now && job.is_none() && want.is_none() {
                        *want = Some(Instant::now());
                    }
                    let want_spawn = !cfg!(test)
                        && want.is_some_and(|t| t.elapsed() >= Duration::from_millis(250))
                        && job.is_none();
                    if want_spawn {
                        let mut b2 = b.clone();
                        if let Json::Object(m) = &mut b2.fm {
                            m.insert("diagramacao".into(), book::layout_diff(cfg));
                        }
                        let (root2, index2, cfg2) = (root.clone(), index.clone(), (*cfg).clone());
                        let opts2 = Options {
                            typography: opts.typography,
                            soft_break: opts.soft_break.clone(),
                            author: opts.author.clone(),
                        };
                        if let Some(index) = index2 {
                            let (tx, rx) = mpsc::channel();
                            let key2 = key.clone();
                            std::thread::spawn(move || {
                                let db = crate::fonts::book_fonts();
                                let ix = index.read().unwrap();
                                let m = model::build(&root2, &ix, &b2, &opts2);
                                let laid =
                                    layout::typeset(&m, &db, &layout::Options { print: true });
                                let idx = laid
                                    .toc
                                    .iter()
                                    .find(|t| t.0.starts_with("ch"))
                                    .map(|t| {
                                        (t.1.saturating_sub(1))
                                            .min(laid.pages.len().saturating_sub(1))
                                    })
                                    .unwrap_or(0);
                                let Some(pg) = laid.pages.get(idx) else {
                                    return;
                                };
                                let (w, h, px) = raster::render(pg, &db, &m.pics, 1.6);
                                let img = egui::ColorImage::from_rgba_unmultiplied(
                                    [w as usize, h as usize],
                                    &px,
                                );
                                let spine = book::spine_mm(
                                    laid.pages.len(),
                                    cfg2["papel"].as_str().unwrap_or("polen80"),
                                    false,
                                );
                                let _ = tx.send(Preview {
                                    key: key2,
                                    img,
                                    pages: laid.pages.len(),
                                    page_no: pg.n,
                                    spine,
                                });
                            });
                            *job = Some(rx);
                        }
                        *want = None;
                    }
                    if job.is_some() {
                        ui.ctx().request_repaint_after(Duration::from_millis(80));
                        let recv = job.as_ref().map(|rx| rx.try_recv());
                        match recv {
                            Some(Ok(pv)) => {
                                let sz = vec2(
                                    pv.img.resolution()[0] as f32,
                                    pv.img.resolution()[1] as f32,
                                );
                                let t = ui.ctx().load_texture(
                                    "letter-layout-preview",
                                    pv.img,
                                    egui::TextureOptions::LINEAR,
                                );
                                *tex = Some((pv.key.clone(), t, sz));
                                *pages = Some(pv.pages);
                                *spine = pv.spine;
                                *page_no = pv.page_no;
                                *job = None;
                                pages_found = Some(pv.pages);
                            }
                            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                                *job = None;
                                *want = Some(Instant::now());
                            }
                            _ => {}
                        }
                    }
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(ui.available_width().max(240.0), avail_h),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(rect, 3.0, p.bg_secondary);
                    let matching = tex
                        .as_ref()
                        .and_then(|(k, t, sz)| (k == &key).then_some((t, *sz)));
                    if let Some((t, sz)) = matching {
                        let fit = ((rect.width() - 56.0) / sz.x.max(1.0))
                            .min((rect.height() - 56.0) / sz.y.max(1.0))
                            .max(0.1);
                        let pr =
                            egui::Rect::from_center_size(rect.center() - vec2(0.0, 8.0), sz * fit);
                        ui.painter().rect_filled(
                            pr.translate(vec2(0.0, 3.0)),
                            2.0,
                            egui::Color32::from_black_alpha(if p.dark { 90 } else { 26 }),
                        );
                        ui.painter().image(
                            t.id(),
                            pr,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                        ui.painter().rect_stroke(
                            pr,
                            1.0,
                            Stroke::new(1.0_f32, p.border),
                            egui::StrokeKind::Inside,
                        );
                        let lab = match *pages {
                            Some(n) => {
                                format!("página {} de {} · lombada {:.1} mm", *page_no, n, *spine)
                                    .replace('.', ",")
                            }
                            None => String::new(),
                        };
                        ui.painter().text(
                            egui::pos2(pr.center().x, pr.bottom() + 16.0),
                            egui::Align2::CENTER_CENTER,
                            lab,
                            egui::FontId::proportional(11.0),
                            p.faint,
                        );
                    } else {
                        let (msg, _) = if job.is_some() || want.is_some() {
                            ui.ctx().request_repaint_after(Duration::from_millis(120));
                            ("diagramando a primeira página…", true)
                        } else {
                            ("A prévia aparece na primeira página do livro.", false)
                        };
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            msg,
                            egui::FontId::proportional(11.5),
                            p.faint,
                        );
                    }
                });
            });
            if changed {
                *dirty = true;
                *edited = Some(Instant::now());
                *want = Some(Instant::now());
                ui.ctx().request_repaint_after(Duration::from_millis(200));
                save_now = true;
            }
            if out.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(150));
                let done = out.as_ref().and_then(|rx| rx.try_recv().ok());
                if done.is_some() {
                    *out = None;
                }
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
        if go_export && self.letter_save_layout(st) {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.tool = super::BookTool::Export;
            }
        }
        if save_now {
            // debounced save follows on the next frames; force on tool switch
        }
    }
}

fn row(ui: &mut egui::Ui, p: Palette, label: &str, control: impl FnOnce(&mut egui::Ui)) {
    let _ = p;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.5).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

fn number(
    ui: &mut egui::Ui,
    p: Palette,
    label: &str,
    cfg: &mut Json,
    key: &str,
    min: f32,
    max: f32,
    step: f32,
    changed: &mut bool,
) {
    let mut v = cfg[key].as_f64().unwrap_or(0.0) as f32;
    row(ui, p, label, |ui| {
        if ui
            .add(egui::DragValue::new(&mut v).range(min..=max).speed(step))
            .changed()
        {
            cfg[key] = json!(v);
            *changed = true;
        }
    });
}

fn slider(
    ui: &mut egui::Ui,
    p: Palette,
    label: &str,
    cfg: &mut Json,
    key: &str,
    min: f32,
    max: f32,
    step: f32,
    changed: &mut bool,
) {
    let mut v = cfg[key].as_f64().unwrap_or(min as f64) as f32;
    row(ui, p, label, |ui| {
        if ui
            .add(egui::DragValue::new(&mut v).range(min..=max).speed(step))
            .changed()
        {
            cfg[key] = json!((v / step).round() * step);
            *changed = true;
        }
    });
}

fn toggle(
    ui: &mut egui::Ui,
    p: Palette,
    label: &str,
    cfg: &mut Json,
    key: &str,
    changed: &mut bool,
) {
    let mut v = cfg[key].as_bool().unwrap_or(false);
    row(ui, p, label, |ui| {
        if kit::toggle(ui, &mut v, p).changed() {
            cfg[key] = json!(v);
            *changed = true;
        }
    });
}

fn hex_row(
    ui: &mut egui::Ui,
    p: Palette,
    label: &str,
    cfg: &mut Json,
    key: &str,
    auto: &str,
    changed: &mut bool,
) {
    let cur = cfg[key].as_str().filter(|s| !s.is_empty()).unwrap_or(auto);
    let mut text = cur.to_string();
    row(ui, p, label, |ui| {
        let r = ui.add(
            egui::TextEdit::singleline(&mut text)
                .desired_width(80.0)
                .margin(egui::Margin::symmetric(6, 4)),
        );
        if r.changed() && style::hex_color(&text).is_some() {
            cfg[key] = json!(text);
            *changed = true;
        }
        if let Some(c) = style::hex_color(&text) {
            let (sw, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            ui.painter().rect_filled(sw, 2.0, c);
        }
    });
}
