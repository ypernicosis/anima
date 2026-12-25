//! The techne hub: the five studios, the works being assembled, and the
//! dialogs that carry a product from one studio into a work.

use crate::app::App;
use crate::studios::{Kind, NewWork, Studio};
use crate::theme::Palette;
use eframe::egui::{self, RichText, Sense};
use techne_core::techne::{slug, Asset, Studio as Craft, Work, WorkKind};
use techne_core::vault::Entry;

pub fn craft_icon(c: Craft) -> &'static str {
    match c {
        Craft::Literature => crate::icons::BOOK_OPEN_TEXT,
        Craft::Visual => crate::icons::BRUSH,
        Craft::Cinema => crate::icons::FILM,
        Craft::Audio => crate::icons::MUSIC,
        Craft::Dev => crate::icons::CODE,
    }
}

pub fn kind_icon(k: Kind) -> &'static str {
    match k.craft() {
        Some(c) => craft_icon(c),
        None => crate::icons::GRID_2X2,
    }
}

fn mark(ui: &mut egui::Ui, center: egui::Pos2, r: f32, p: Palette) {
    let painter = ui.painter();
    // The solid gear: twelve machined teeth, two 13° recesses that stop before
    // the rim, and the non-photo blue hub. The same geometry as brand/mark.svg.
    let teeth = 12usize;
    let depth = 0.09_f32;
    let n = teeth * 4;
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let rr = if i % 4 == 0 || i % 4 == 3 {
            r * (1.0 - depth)
        } else {
            r
        };
        pts.push(center + egui::vec2(a.cos(), a.sin()) * rr);
    }
    painter.add(egui::Shape::convex_polygon(pts, p.text, egui::Stroke::NONE));
    let w = r * 0.157;
    for k in 0..2 {
        let a = 13.0_f32.to_radians() + k as f32 * std::f32::consts::FRAC_PI_2;
        let d = egui::vec2(a.cos(), a.sin()) * (r * 0.78);
        painter.line_segment([center - d, center + d], egui::Stroke::new(w, p.bg));
    }
    painter.circle_filled(center, r * 0.08, egui::Color32::from_rgb(0x9B, 0xD3, 0xEA));
}

/// The studio's name on the hub: the house writes everything lowercase.
fn studio_name(c: Craft) -> &'static str {
    match c {
        Craft::Literature => "letter",
        Craft::Visual => "visual",
        Craft::Cinema => "cinema",
        Craft::Audio => "audio",
        Craft::Dev => "dev",
    }
}

/// The kind of work, in the same lowercase voice.
fn work_name(k: WorkKind) -> &'static str {
    match k {
        WorkKind::Book => "livro",
        WorkKind::Comic => "quadrinho",
        WorkKind::Film => "filme",
        WorkKind::Album => "álbum",
        WorkKind::Game => "jogo",
        WorkKind::Circuit => "placa",
        WorkKind::Other => "outro",
    }
}

/// Which studio a vault file belongs to, by extension. Notes (`.md`) read as
/// letter; the works folder is an output and never counts as a source.
fn craft_of_path(path: &str) -> Option<Craft> {
    let ext = path
        .rsplit_once('.')
        .map(|(_, x)| x.to_ascii_lowercase())
        .unwrap_or_default();
    Some(match ext.as_str() {
        "md" | "txt" | "docx" | "epub" | "pdf" => Craft::Literature,
        "storyboard" | "excalidraw" | "clip" | "psd" | "kra" | "png" | "jpg" | "jpeg" | "gif"
        | "webp" | "svg" | "glb" | "gltf" | "obj" | "stl" | "3mf" | "step" => Craft::Visual,
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "cinema" | "tcinema" | "ecproj" => {
            Craft::Cinema
        }
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" | "aiff" | "aif" | "taudio" => {
            Craft::Audio
        }
        "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "hpp" | "go" | "java" | "cs" | "json"
        | "toml" | "yaml" | "yml" | "pcb" | "kicad_pcb" | "sch" => Craft::Dev,
        _ => return None,
    })
}

fn counts(app: &App) -> [usize; 5] {
    let Some(v) = &app.vault else { return [0; 5] };
    let mut c = [0usize; 5];
    for e in &v.files {
        if e.folder || e.path.starts_with("Obras/") {
            continue;
        }
        if let Some(craft) = craft_of_path(&e.path) {
            // Letter's count is the book shelf, read below from the index.
            if craft != Craft::Literature {
                let i = Craft::ALL.iter().position(|x| *x == craft).unwrap();
                c[i] += 1;
            }
        }
    }
    if let Some(sc) = app.sc.as_ref() {
        if let Ok(ix) = v.index.read() {
            c[0] = techne_core::scriptorium::book::books(&ix, &sc.author()).len();
        }
    }
    c
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LastFile {
    path: String,
    mtime: u64,
}

/// The newest source file of each studio. A source is a real file in the
/// vault, outside `Obras/` (which is a collected output).
fn last_files(files: &[Entry]) -> [Option<LastFile>; 5] {
    let mut out: [Option<LastFile>; 5] = [None, None, None, None, None];
    for e in files {
        if e.folder || e.path.starts_with("Obras/") {
            continue;
        }
        let Some(craft) = craft_of_path(&e.path) else {
            continue;
        };
        let i = Craft::ALL.iter().position(|x| *x == craft).unwrap();
        if out[i].as_ref().map_or(true, |l| e.mtime > l.mtime) {
            out[i] = Some(LastFile {
                path: e.path.clone(),
                mtime: e.mtime,
            });
        }
    }
    out
}

fn newest_studio(last: &[Option<LastFile>; 5]) -> Option<(Craft, &LastFile)> {
    last.iter()
        .enumerate()
        .filter_map(|(i, f)| f.as_ref().map(|f| (Craft::ALL[i], f)))
        .max_by_key(|(_, f)| f.mtime)
}

/// The one thing the hub offers to continue.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Continue {
    Work { id: String, title: String },
    Studio(Kind),
}

/// The last touch wins; without a touch, the newest work; without a work, the
/// newest studio file. Nothing here invents a project: every branch points at
/// something already in the vault or the registry.
fn continuation(st: &Studio, last: &[Option<LastFile>; 5]) -> Option<Continue> {
    if let Some(touched) = st.recent.last() {
        match touched {
            crate::studios::LastTouched::Work => {
                if let Some(id) = st.recent.work.as_ref() {
                    if let Some(w) = st.works.find(id) {
                        return Some(Continue::Work {
                            id: w.id.clone(),
                            title: w.title.clone(),
                        });
                    }
                }
            }
            crate::studios::LastTouched::Studio(k) => return Some(Continue::Studio(k)),
        }
        // A dangling work id still leaves the studio that was open before it.
        if let Some(k) = st.recent.studio {
            return Some(Continue::Studio(k));
        }
    }
    let latest = st.works.items.iter().max_by_key(|w| w.updated);
    if let Some(w) = latest.filter(|w| w.updated > 0) {
        return Some(Continue::Work {
            id: w.id.clone(),
            title: w.title.clone(),
        });
    }
    if let Some((craft, _)) = newest_studio(last) {
        return Some(Continue::Studio(Kind::from_craft(craft)));
    }
    latest.map(|w| Continue::Work {
        id: w.id.clone(),
        title: w.title.clone(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HubKey {
    Studio(Kind),
    Continue,
    NewWork,
}

fn hub_key(key: egui::Key) -> Option<HubKey> {
    if let Some(k) = crate::studios::studio_for_digit(key) {
        return Some(HubKey::Studio(k));
    }
    match key {
        egui::Key::Enter | egui::Key::C => Some(HubKey::Continue),
        egui::Key::N => Some(HubKey::NewWork),
        _ => None,
    }
}

/// The footer hints of the hub, most useful first: continue leads when there
/// is something to continue.
fn hub_hints(has_continue: bool) -> Vec<(&'static str, &'static str)> {
    let mut hints: Vec<(&'static str, &'static str)> =
        vec![("1–5", "estúdios"), ("n", "nova obra")];
    if has_continue {
        hints.insert(0, ("↵", "continuar"));
    }
    hints
}

/// "nova obra" is the one primary of the hub only while there is no
/// continuation band competing for the eye; with one, it steps down.
fn new_work_button(ui: &mut egui::Ui, primary: bool, p: Palette) -> bool {
    if primary {
        crate::kit::primary_icon(ui, crate::icons::PLUS, "nova obra", p).clicked()
    } else {
        crate::kit::button(ui, Some(crate::icons::PLUS), "nova obra", p).clicked()
    }
}

/// The five studios, read as an index: a keycap, the name, the craft, the
/// last source file and a primary action.
fn studio_row(
    ui: &mut egui::Ui,
    kind: Kind,
    count: usize,
    last: Option<&LastFile>,
    n: usize,
    p: Palette,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 72.0), Sense::click());
    let hover = resp.hovered();
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    if hover {
        ui.painter()
            .rect_filled(rect.shrink2(egui::vec2(0.0, 1.0)), 10.0, p.bg_hover);
    }
    let cy = rect.center().y;
    let x = rect.left() + 12.0;
    // the number is the shortcut: the index teaches the key
    let key = egui::Rect::from_center_size(egui::pos2(x + 8.0, cy), egui::vec2(18.0, 18.0));
    ui.painter().rect_stroke(
        key,
        4.0,
        egui::Stroke::new(
            1.0_f32,
            if hover {
                p.accent_strong
            } else {
                p.border_strong
            },
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        key.center(),
        egui::Align2::CENTER_CENTER,
        format!("{n}"),
        egui::FontId::monospace(10.0),
        if hover { p.accent_strong } else { p.faint },
    );
    ui.painter().text(
        egui::pos2(x + 42.0, cy),
        egui::Align2::CENTER_CENTER,
        kind_icon(kind),
        crate::kit::icon_font(17.0),
        if hover { p.accent_strong } else { p.muted },
    );

    let tx = x + 62.0;
    let craft = kind.craft();
    ui.painter().text(
        egui::pos2(tx, cy - 15.0),
        egui::Align2::LEFT_CENTER,
        craft.map(studio_name).unwrap_or("techne"),
        crate::kit::medium(14.5),
        p.text,
    );
    ui.painter().text(
        egui::pos2(tx, cy + 3.0),
        egui::Align2::LEFT_CENTER,
        craft.map(Craft::about).unwrap_or(""),
        egui::FontId::proportional(11.5),
        p.muted,
    );
    let detail = match (count, last) {
        (0, Some(f)) => format!("nada ainda · último · {}", f.path),
        (0, None) => "nada ainda · comece por aqui".to_string(),
        (n, Some(f)) => format!(
            "{n} {} · último · {}",
            if n == 1 { "produto" } else { "produtos" },
            f.path
        ),
        (n, None) => format!("{n} {}", if n == 1 { "produto" } else { "produtos" }),
    };
    let mut job = egui::text::LayoutJob::single_section(
        detail,
        egui::TextFormat {
            font_id: egui::FontId::proportional(10.5),
            color: p.faint,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 270.0).max(100.0));
    let g = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter()
        .galley(egui::pos2(tx, cy + 21.0 - g.size().y / 2.0), g, p.faint);

    let right = rect.right() - 12.0;
    let action = if count == 0 { "começar" } else { "abrir" };
    ui.painter().text(
        egui::pos2(right, cy + 10.0),
        egui::Align2::RIGHT_CENTER,
        action,
        crate::kit::medium(11.5),
        if hover { p.accent_strong } else { p.muted },
    );
    ui.painter().text(
        egui::pos2(right, cy - 9.0),
        egui::Align2::RIGHT_CENTER,
        crate::icons::ARROW_RIGHT,
        crate::kit::icon_font(12.0),
        if hover { p.accent_strong } else { p.faint },
    );
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.bottom(),
        egui::Stroke::new(1.0_f32, p.border),
    );
    if hover {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// The continuation band: the first actionable line of the hub.
fn continue_band(
    ui: &mut egui::Ui,
    glyph: &str,
    title: &str,
    detail: &str,
    p: Palette,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 58.0), Sense::click());
    let hover = resp.hovered();
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    ui.painter()
        .rect_filled(rect, 10.0, if hover { p.bg_hover } else { p.accent_soft });
    ui.painter().rect_stroke(
        rect,
        10.0,
        egui::Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    ui.painter().rect_filled(
        egui::Rect::from_min_size(rect.left_top(), egui::vec2(3.0, rect.height())),
        egui::CornerRadius {
            nw: 10,
            sw: 10,
            ne: 0,
            se: 0,
        },
        p.accent_strong,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        glyph,
        crate::kit::icon_font(17.0),
        p.accent_strong,
    );
    let tx = rect.left() + 44.0;
    let mut tj = egui::text::LayoutJob::single_section(
        title.to_string(),
        egui::TextFormat {
            font_id: crate::kit::medium(14.0),
            color: p.text,
            ..Default::default()
        },
    );
    tj.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 240.0).max(100.0));
    let tg = ui.fonts_mut(|f| f.layout_job(tj));
    ui.painter().galley(
        egui::pos2(tx, rect.center().y - 10.0 - tg.size().y / 2.0),
        tg,
        p.text,
    );
    let mut job = egui::text::LayoutJob::single_section(
        detail.to_string(),
        egui::TextFormat {
            font_id: egui::FontId::proportional(11.0),
            color: p.muted,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 230.0).max(100.0));
    let g = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(
        egui::pos2(tx, rect.center().y + 8.0 - g.size().y / 2.0),
        g,
        p.muted,
    );
    let right = rect.right() - 14.0;
    ui.painter().text(
        egui::pos2(right, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "abrir",
        crate::kit::medium(11.5),
        p.accent_strong,
    );
    let arrow = egui::Rect::from_center_size(
        egui::pos2(right - 36.0, rect.center().y),
        egui::vec2(20.0, 18.0),
    );
    ui.painter().text(
        arrow.center(),
        egui::Align2::CENTER_CENTER,
        crate::icons::ARROW_RIGHT,
        crate::kit::icon_font(13.0),
        p.accent_strong,
    );
    let key = egui::Rect::from_center_size(
        egui::pos2(right - 70.0, rect.center().y),
        egui::vec2(18.0, 15.0),
    );
    ui.painter().rect_stroke(
        key,
        3.0,
        egui::Stroke::new(1.0_f32, p.border_strong),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        key.center(),
        egui::Align2::CENTER_CENTER,
        "↵",
        egui::FontId::monospace(9.5),
        p.muted,
    );
    if hover {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// The two-line onboarding: no wizard, just what the house is and where to
/// start. It disappears as soon as the vault has a product or a work.
fn onboarding_band(ui: &mut egui::Ui, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 58.0), Sense::hover());
    ui.painter().rect_filled(rect, 10.0, p.bg_secondary);
    ui.painter().rect_stroke(
        rect,
        10.0,
        egui::Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 16.0, rect.top() + 17.0),
        egui::Align2::LEFT_CENTER,
        "primeiro uso",
        crate::kit::medium(10.0),
        p.faint,
    );
    let text = "escolha um estúdio com 1–5 e faça um produto; quando dois produtos existirem, uma obra junta tudo numa pasta.";
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id: egui::FontId::proportional(12.0),
            color: p.muted,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 32.0).max(100.0));
    let g = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(
        egui::pos2(rect.left() + 16.0, rect.top() + 34.0),
        g,
        p.muted,
    );
}

/// Produtos que o techne abre no próprio editor (notas), em vez de mandar
/// para o aplicativo padrão do sistema.
fn opens_inside(path: &str) -> bool {
    path.to_lowercase().ends_with(".md")
}

impl App {
    /// The hub and the work view.
    pub(crate) fn techne_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        if let Some(id) = st.work.clone() {
            if st.works.find(&id).is_none() {
                st.work = None;
            }
        }
        if st.work.is_some() {
            self.work_ui(st, ui)
        } else {
            self.hub_ui(st, ui)
        }
    }

    fn hub_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;
        let counts = counts(self);
        let last = self
            .vault
            .as_ref()
            .map(|v| last_files(&v.files))
            .unwrap_or([None, None, None, None, None]);
        let cont = continuation(st, &last);
        let products: usize = counts.iter().sum();
        let mut go: Option<Kind> = None;
        let mut open_work: Option<String> = None;
        let mut new_work = false;
        let mut leave_notes = false;

        // the footer is pinned: the shortcuts stay visible while the page scrolls
        let status = format!(
            "5 estúdios · {products} produtos · {} obras",
            st.works.items.len()
        );
        let hints = hub_hints(cont.is_some());
        egui::Panel::bottom("techne-hub-status")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(p.bg))
            .show(ui, |ui| {
                crate::studios::chrome::status_bar_hints(ui, &status, &hints, p);
            });

        egui::ScrollArea::vertical().id_salt("techne-hub").auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width().min(920.0);
            let side = ((ui.available_width() - w) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.add_space(18.0);

                    // the frontispiece: the plate, the word and the doors
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::hover());
                        mark(ui, r.center(), 18.0, p);
                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.add_space(1.0);
                            ui.label(RichText::new("techne").font(crate::kit::serif_italic(34.0)).color(p.text));
                            crate::kit::eyebrow(ui, "os cinco ofícios numa casa só", p);
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::kit::icon_button(ui, crate::icons::SETTINGS, "configurações", app_settings(self), p).clicked() {
                                self.settings_open = !self.settings_open;
                            }
                            ui.add_space(2.0);
                            if crate::studios::chrome::notes(ui, p).on_hover_text("voltar às notas do ateliet · ⌘⇧e").clicked() {
                                leave_notes = true;
                            }
                            ui.add_space(2.0);
                            let tip = if st.bridge.found() { format!("Abrir o ateliet neste cofre · {}", st.bridge.status) } else { st.bridge.status.clone() };
                            if crate::studios::chrome::ateliet(ui, p).on_hover_text(tip).clicked() {
                                if let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) {
                                    if let Err(e) = st.bridge.launch(&root) {
                                        st.toast = Some(e);
                                    }
                                }
                            }
                            ui.add_space(2.0);
                            if crate::kit::quiet(ui, Some(crate::icons::DOWNLOAD), "baixar", p).on_hover_text("Baixar vídeo/áudio da internet para o cofre").clicked() {
                                st.kind = Kind::Cinema;
                                st.recent.touch_studio(Kind::Cinema);
                                st.cinema.downloads.open_video();
                            }
                            ui.add_space(2.0);
                            let vault = self.vault.as_ref().map(|v| {
                                (v.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| v.root.display().to_string()), v.root.display().to_string())
                            });
                            if let Some((name, path)) = vault {
                                if crate::kit::button(ui, Some(crate::icons::FOLDER_CLOSED), &format!("cofre · {name}"), p)
                                    .on_hover_text(format!("Trocar de cofre\n{path}"))
                                    .clicked()
                                {
                                    st.switch_vault = true;
                                }
                            }
                        });
                    });
                    ui.add_space(14.0);
                    crate::kit::rule(ui, p);
                    ui.add_space(12.0);

                    // the one continuation: the last work, or the last studio
                    if let Some(c) = &cont {
                        let (glyph, title, detail) = match c {
                            Continue::Work { id, .. } => {
                                let Some(w) = st.works.find(id) else { return; };
                                let roles = w.kind.roles().len().max(1);
                                let done = roles.saturating_sub(w.missing().len());
                                let missing: Vec<&str> = w.missing().iter().map(|(s, _)| studio_name(*s)).collect();
                                let tail = if missing.is_empty() { "pronta para coletar".to_string() } else { format!("falta {}", missing.join(" · ")) };
                                (work_icon(w.kind), format!("continuar «{}»", w.title), format!("{} · {done}/{roles} · {tail}", work_name(w.kind)))
                            }
                            Continue::Studio(k) => {
                                let craft = k.craft().unwrap_or(Craft::Literature);
                                let i = Craft::ALL.iter().position(|x| *x == craft).unwrap_or(0);
                                let file = last[i].as_ref().map(|f| f.path.as_str()).unwrap_or("nenhum arquivo ainda");
                                (kind_icon(*k), format!("continuar no {}", studio_name(craft)), format!("{} · {file}", craft.about()))
                            }
                        };
                        crate::kit::eyebrow(ui, "continuar", p);
                        ui.add_space(4.0);
                        if continue_band(ui, glyph, &title, &detail, p).clicked() {
                            match c {
                                Continue::Work { id, .. } => open_work = Some(id.clone()),
                                Continue::Studio(k) => go = Some(*k),
                            }
                        }
                        ui.add_space(16.0);
                    } else if products == 0 && st.works.items.is_empty() {
                        onboarding_band(ui, p);
                        ui.add_space(16.0);
                    }

                    // the five crafts, read as an index rather than a shelf
                    crate::kit::eyebrow(ui, "os estúdios", p);
                    ui.add_space(4.0);
                    for (n, c) in Craft::ALL.iter().enumerate() {
                        let k = Kind::from_craft(*c);
                        if studio_row(ui, k, counts[n], last[n].as_ref(), n + 1, p).clicked() {
                            go = Some(k);
                        }
                    }
                    ui.add_space(20.0);

                    // the works that join the crafts: one connected group
                    let mut order: Vec<&Work> = st.works.items.iter().collect();
                    order.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| b.created.cmp(&a.created)));
                    let primary_new_work = cont.is_none();
                    if order.is_empty() {
                        ui.horizontal(|ui| {
                            crate::kit::eyebrow(ui, "obras em montagem", p);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if new_work_button(ui, primary_new_work, p) {
                                    new_work = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 76.0), Sense::hover());
                        let text = if products == 0 {
                            "nenhuma obra ainda."
                        } else {
                            "os produtos estão nos estúdios; crie uma obra para juntá-los numa pasta final."
                        };
                        let g = ui.painter().layout(text.into(), egui::FontId::proportional(12.0), p.faint, (rect.width() - 40.0).min(560.0));
                        ui.painter().galley(egui::pos2(rect.left() + 14.0, rect.center().y - g.size().y / 2.0), g, p.faint);
                    } else {
                        crate::kit::group(ui, p, |ui| {
                            ui.horizontal(|ui| {
                                crate::kit::eyebrow(ui, "obras em montagem", p);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if new_work_button(ui, primary_new_work, p) {
                                        new_work = true;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            for wk in &order {
                                if work_row(ui, wk, p).clicked() {
                                    open_work = Some(wk.id.clone());
                                }
                            }
                        });
                    }
                    ui.add_space(20.0);
                    crate::kit::rule(ui, p);
                    ui.add_space(12.0);

                    let Some((root, sum)) = self.vault.as_ref().map(|v| {
                        (v.root.clone(), techne_core::vault_layout::summarize(&v.files))
                    }) else {
                        return;
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} notas do ateliet · {} produtos techne · {} mídias", sum.notes, sum.techne, sum.shared)).size(10.5).color(p.faint)).on_hover_text(techne_core::vault_layout::rules());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::kit::quiet(ui, Some(crate::icons::FOLDER_OPEN), "abrir a pasta", p).clicked() {
                                let _ = open::that(&root);
                            }
                        });
                    });
                    ui.add_space(18.0);
                });
            });
        });
        if leave_notes {
            return false;
        }

        // `1`..`5` open a studio; `enter` continues; `n` creates a work. No
        // shortcut fires while a text field or a dialog owns the keyboard.
        let typing = ui.ctx().egui_wants_keyboard_input();
        let blocked =
            st.new_work.is_some() || st.pending_asset.is_some() || ui.ctx().any_popup_open();
        if !typing && !blocked {
            let hit = ui.input_mut(|i| {
                if !i.modifiers.is_none() {
                    return None;
                }
                for key in [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Enter,
                    egui::Key::C,
                    egui::Key::N,
                ] {
                    if i.consume_key(egui::Modifiers::NONE, key) {
                        return hub_key(key);
                    }
                }
                None
            });
            match hit {
                Some(HubKey::Studio(k)) => go = Some(k),
                Some(HubKey::Continue) => {
                    if let Some(c) = &cont {
                        match c {
                            Continue::Work { id, .. } => open_work = Some(id.clone()),
                            Continue::Studio(k) => go = Some(*k),
                        }
                    }
                }
                Some(HubKey::NewWork) => new_work = true,
                None => {}
            }
        }

        if let Some(k) = go {
            st.kind = k;
            st.work = None;
            st.recent.touch_studio(k);
            if let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) {
                st.refresh(&root);
            }
        }
        if let Some(id) = open_work {
            st.open_work(&id);
        }
        if new_work {
            st.new_work = Some(NewWork::default());
        }
        true
    }

    fn work_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return true;
        };
        let id = st.work.clone().unwrap();
        let Some(work) = st.works.find(&id).cloned() else {
            st.work = None;
            return true;
        };
        let mut back = false;
        let mut collect = false;
        let mut remove = None;
        let mut open_asset: Option<String> = None;
        let mut go: Option<Kind> = None;
        let mut send: Option<Craft> = None;
        let mut delete = false;

        // esc leaves the work without hunting for the button
        if !ui.ctx().egui_wants_keyboard_input()
            && !ui.ctx().any_popup_open()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            back = true;
        }
        egui::Panel::bottom("techne-work-status")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(p.bg))
            .show(ui, |ui| {
                crate::studios::chrome::status_bar_hints(
                    ui,
                    &format!("obra · {}", work.title),
                    &[("esc", "obras")],
                    p,
                );
            });

        egui::ScrollArea::vertical().id_salt("techne-work").auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width().min(980.0);
            let side = ((ui.available_width() - w) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.add_space(18.0);
                    if crate::studios::chrome::breadcrumb(ui, "techne", "obras", p) {
                        back = true;
                    }
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 21.0, p.accent_soft);
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, work_icon(work.kind), crate::kit::icon_font(20.0), p.accent_strong);
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            crate::kit::eyebrow(ui, work_name(work.kind), p);
                            ui.add_space(3.0);
                            ui.label(RichText::new(&work.title).font(crate::kit::serif(31.0)).color(p.text));
                            ui.add_space(2.0);
                            ui.label(RichText::new(work.kind.about()).size(11.5).color(p.faint));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let missing = work.missing();
                            let pronta = missing.is_empty() && !work.assets.is_empty();
                            let r = if pronta {
                                crate::kit::primary_icon(ui, crate::icons::ARCHIVE, "coletar obra", p)
                            } else {
                                let falta = if missing.is_empty() {
                                    "sem produtos ainda".to_string()
                                } else {
                                    format!(
                                        "falta {}",
                                        missing.iter().map(|(s, _)| studio_name(*s)).collect::<Vec<_>>().join(" · ")
                                    )
                                };
                                crate::kit::button(ui, Some(crate::icons::ARCHIVE), "coletar obra", p)
                                    .on_hover_text(falta)
                            };
                            if r.clicked() {
                                collect = true;
                            }
                        });
                    });
                    ui.add_space(22.0);
                    crate::kit::rule(ui, p);
                    ui.add_space(18.0);

                    // the brief: a line of the dossier, written directly on the page
                    crate::kit::eyebrow(ui, "a obra em uma linha", p);
                    ui.add_space(4.0);
                    let mut brief = work.brief.clone();
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut brief)
                            .hint_text("o que esta obra é")
                            .font(egui::FontId::proportional(14.0))
                            .desired_width(f32::INFINITY)
                            .frame(egui::Frame::NONE),
                    );
                    if r.changed() {
                        if let Some(wk) = st.works.find_mut(&id) {
                            wk.brief = brief;
                            st.works_dirty = true;
                        }
                    }
                    ui.add_space(2.0);
                    crate::kit::rule(ui, p);

                    // the pipeline: a line with a node for each craft
                    ui.add_space(26.0);
                    crate::kit::eyebrow(ui, "o pipeline", p);
                    ui.add_space(6.0);
                    let (fracao, rotulo) = obra_progresso(&work);
                    crate::kit::progress(ui, fracao, &rotulo, p);
                    ui.add_space(10.0);
                    let roles = work.kind.roles();
                    let n = roles.len().max(1);
                    let gap = 16.0;
                    let cw = ((w - gap * n.saturating_sub(1) as f32) / n as f32).max(108.0);
                    let (area, _) = ui.allocate_exact_size(egui::vec2(w, 150.0), Sense::hover());
                    let top = area.top();
                    let line_y = top + 12.0;
                    let node_x = |i: usize| area.left() + i as f32 * (cw + gap) + 6.0;
                    if n > 1 {
                        ui.painter().hline(node_x(0)..=node_x(n - 1), line_y, egui::Stroke::new(1.0_f32, p.border));
                    }
                    for (i, (craft, role)) in roles.iter().enumerate() {
                        let assets: Vec<&Asset> = work.assets.iter().filter(|a| a.studio == *craft).collect();
                        let x = area.left() + i as f32 * (cw + gap);
                        let node = egui::pos2(x + 6.0, line_y);
                        if assets.is_empty() {
                            ui.painter().circle_filled(node, 4.5, p.bg);
                            ui.painter().circle_stroke(node, 4.5, egui::Stroke::new(1.0_f32, p.border_strong));
                        } else {
                            ui.painter().circle_filled(node, 4.5, p.accent_strong);
                        }
                        // the number sits above the node, off the line
                        ui.painter().text(egui::pos2(x + 6.0, line_y - 10.0), egui::Align2::CENTER_BOTTOM, format!("{:02}", i + 1), egui::FontId::proportional(9.5), p.faint);
                        ui.painter().text(egui::pos2(x, top + 36.0), egui::Align2::LEFT_CENTER, craft_icon(*craft), crate::kit::icon_font(13.0), p.muted);
                        ui.painter().text(egui::pos2(x + 20.0, top + 36.0), egui::Align2::LEFT_CENTER, studio_name(*craft), crate::kit::medium(12.0), p.text);
                        ui.painter().text(egui::pos2(x, top + 54.0), egui::Align2::LEFT_CENTER, *role, egui::FontId::proportional(10.5), p.faint);
                        if assets.is_empty() {
                            ui.painter().text(egui::pos2(x, top + 76.0), egui::Align2::LEFT_CENTER, "falta", egui::FontId::proportional(11.0), p.muted);
                        } else if assets.len() > 1 {
                            ui.painter().text(egui::pos2(x, top + 76.0), egui::Align2::LEFT_CENTER, format!("+{}", assets.len() - 1), egui::FontId::proportional(10.5), p.faint);
                        }
                        let open = egui::Rect::from_min_size(egui::pos2(x, top + 110.0), egui::vec2(42.0, 20.0));
                        let rr = ui.interact(open, egui::Id::unique(("pipe-open", craft.id())), Sense::click());
                        ui.painter().text(open.left_center(), egui::Align2::LEFT_CENTER, "abrir", egui::FontId::proportional(10.5), if rr.hovered() { p.accent_strong } else { p.text });
                        if rr.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if rr.clicked() {
                            go = Some(Kind::from_craft(*craft));
                        }
                        if st.asset_for(*craft, &root).is_some() {
                            let add = open.translate(egui::vec2(46.0, 0.0));
                            let rr2 = ui.interact(add, egui::Id::unique(("pipe-add", craft.id())), Sense::click());
                            let col = if rr2.hovered() { p.accent_strong } else { p.accent_strong.gamma_multiply(0.8) };
                            ui.painter().text(add.left_center(), egui::Align2::LEFT_CENTER, "usar atual", egui::FontId::proportional(10.5), col);
                            if rr2.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if rr2.clicked() {
                                send = Some(*craft);
                            }
                        }
                        if i + 1 < n {
                            let vx = x + cw + gap / 2.0;
                            ui.painter().vline(vx, (top + 30.0)..=(area.bottom() - 12.0), egui::Stroke::new(1.0_f32, p.border));
                        }
                    }

                    // the products of the work
                    ui.add_space(30.0);
                    crate::kit::eyebrow(ui, &format!("produtos · {}", work.assets.len()), p);
                    ui.add_space(4.0);
                    if work.assets.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Abra um estúdio, faça um produto e use \"enviar para obra\" — ele aparece aqui.").size(12.0).color(p.faint));
                        ui.add_space(4.0);
                    }
                    for (i, a) in work.assets.iter().enumerate() {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 40.0), Sense::hover());
                        let cy = rect.center().y;
                        let row = ui.interact(rect, egui::Id::unique(("asset-row", i)), Sense::hover());
                        if row.hovered() {
                            ui.painter().rect_filled(rect, 8.0, p.bg_hover);
                        }
                        ui.painter().text(egui::pos2(rect.left() + 12.0, cy), egui::Align2::CENTER_CENTER, craft_icon(a.studio), crate::kit::icon_font(14.0), p.muted);
                        ui.painter().text(egui::pos2(rect.left() + 34.0, cy), egui::Align2::LEFT_CENTER, studio_name(a.studio), egui::FontId::proportional(10.5), p.faint);
                        let title_rect = egui::Rect::from_min_max(egui::pos2(rect.left() + 118.0, rect.top()), egui::pos2(rect.left() + 330.0, rect.bottom()));
                        let tr = ui.interact(title_rect, egui::Id::unique(("asset-open", i)), Sense::click());
                        let mut job = egui::text::LayoutJob::single_section(a.title.clone(), egui::TextFormat { font_id: egui::FontId::proportional(12.5), color: if tr.hovered() { p.accent_strong } else { p.text }, ..Default::default() });
                        job.wrap = egui::text::TextWrapping::truncate_at_width(206.0);
                        let g = ui.fonts_mut(|f| f.layout_job(job));
                        ui.painter().galley(egui::pos2(rect.left() + 118.0, cy - g.size().y / 2.0), g, p.text);
                        if tr.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if tr.clicked() {
                            open_asset = Some(a.path.clone());
                        }
                        let mut job = egui::text::LayoutJob::single_section(a.path.clone(), egui::TextFormat { font_id: egui::FontId::proportional(10.5), color: p.faint, ..Default::default() });
                        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - rect.left() - 470.0).max(60.0));
                        let g = ui.fonts_mut(|f| f.layout_job(job));
                        ui.painter().galley(egui::pos2(rect.left() + 344.0, cy - g.size().y / 2.0), g, p.faint);
                        if row.hovered() {
                            let del = egui::Rect::from_min_size(egui::pos2(rect.right() - 66.0, cy - 14.0), egui::vec2(56.0, 28.0));
                            let dr = ui.interact(del, egui::Id::unique(("asset-del", i)), Sense::click());
                            let col = if dr.hovered() { p.error } else { p.faint };
                            ui.painter().text(egui::pos2(del.left() + 10.0, cy), egui::Align2::CENTER_CENTER, crate::icons::TRASH_2, crate::kit::icon_font(12.0), col);
                            ui.painter().text(egui::pos2(del.right(), cy), egui::Align2::RIGHT_CENTER, "tirar", egui::FontId::proportional(10.5), col);
                            if dr.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if dr.clicked() {
                                remove = Some(i);
                            }
                        }
                        ui.painter().hline((rect.left() + 34.0)..=rect.right(), rect.bottom(), egui::Stroke::new(1.0_f32, p.border));
                    }

                    ui.add_space(28.0);
                    crate::kit::rule(ui, p);
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if let Some(dir) = st.works.find(&id) {
                            let out = root.join("Obras").join(slug(&dir.title));
                            if out.is_dir()
                                && crate::kit::quiet(ui, Some(crate::icons::FOLDER_OPEN), "abrir a pasta coletada", p).clicked()
                            {
                                let _ = open::that(out);
                            }
                        }
                        // the destructive action stays on the far side, in the
                        // error colour, and asks once more before it acts
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let arm = egui::Id::unique("techne-work-delete-armed").with(id.as_str());
                            let armed = ui.data_mut(|d| d.get_temp::<bool>(arm)).unwrap_or(false);
                            let label = if armed { "confirmar exclusão?" } else { "excluir a obra" };
                            if crate::kit::danger_quiet(ui, label, p).clicked() {
                                if armed {
                                    ui.data_mut(|d| d.remove::<bool>(arm));
                                    delete = true;
                                } else {
                                    ui.data_mut(|d| d.insert_temp(arm, true));
                                }
                            }
                        });
                    });
                    ui.add_space(24.0);
                });
            });
        });
        if back {
            st.work = None;
            return true;
        }
        if let Some(k) = go {
            st.kind = k;
            st.work = None;
            st.recent.touch_studio(k);
            st.refresh(&root);
        }
        if let Some(craft) = send {
            let ok = st.send(&root, &id, craft);
            st.toast = Some(
                if ok {
                    format!("{} enviado para \"{}\".", studio_name(craft), work.title)
                } else {
                    format!("{} não tem um produto aberto agora.", studio_name(craft))
                }
                .into(),
            );
            if ok {
                if let Err(e) = st.works.save(&root) {
                    st.toast = Some(format!("Não foi possível salvar a obra: {e}"));
                }
            }
        }
        if let Some(i) = remove {
            if let Some(wk) = st.works.find_mut(&id) {
                if i < wk.assets.len() {
                    wk.assets.remove(i);
                    st.works_dirty = true;
                }
            }
        }
        if let Some(path) = open_asset {
            if opens_inside(&path) {
                // Um produto de texto é uma nota: abre no editor do techne.
                // `open::that` entregava o .md ao app padrão do sistema — e o
                // padrão de Markdown no macOS é o ateliet, que abria por cima.
                self.open(&path, true);
            } else {
                let abs = if std::path::Path::new(&path).is_absolute() {
                    std::path::PathBuf::from(&path)
                } else {
                    root.join(&path)
                };
                let _ = open::that(abs);
            }
        }
        if collect {
            match st.works.collect(&root, &id) {
                Ok(dir) => {
                    if let Some(v) = self.vault.as_mut() {
                        v.rescan();
                    }
                    st.toast = Some(format!("Obra coletada em {}", dir.display()));
                }
                Err(e) => st.toast = Some(e),
            }
        }
        if delete {
            st.works.remove(&id);
            st.works_dirty = true;
            st.work = None;
            st.toast = Some("Obra excluída do registro (os arquivos ficam).".into());
        }
        true
    }

    /// The dialogs shared by every studio: new work, send a product, and the
    /// toast of the suite.
    pub(crate) fn studio_dialogs(&mut self, st: &mut Studio, ctx: &egui::Context) {
        let p = self.palette;
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        if let Some(mut nw) = st.new_work.take() {
            let mut open = true;
            let mut keep = true;
            let mut create = false;
            let mut cancel = false;
            egui::Window::new(RichText::new("nova obra").font(crate::kit::bold(15.0)))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.set_width(360.0);
                    ui.label(
                        RichText::new(
                            "uma obra junta os produtos de um ou mais estúdios num produto final.",
                        )
                        .size(11.5)
                        .color(p.muted),
                    );
                    ui.add_space(10.0);
                    ui.label(RichText::new("título").size(11.0).color(p.faint));
                    let title = ui.add(
                        egui::TextEdit::singleline(&mut nw.title)
                            .hint_text("a cidade e as serras")
                            .desired_width(f32::INFINITY),
                    );
                    // the field takes the keyboard when the dialog opens; enter creates
                    if nw.title.is_empty() && ui.memory(|m| m.focused().is_none()) {
                        title.request_focus();
                    }
                    ui.label(RichText::new("tipo").size(11.0).color(p.faint));
                    egui::ComboBox::from_id_salt("new-work-kind")
                        .width(340.0)
                        .selected_text(nw.kind.label().to_lowercase())
                        .show_ui(ui, |ui| {
                            for k in WorkKind::ALL {
                                if ui
                                    .selectable_label(
                                        nw.kind == k,
                                        format!("{} — {}", k.label(), k.about()),
                                    )
                                    .clicked()
                                {
                                    nw.kind = k;
                                }
                            }
                        });
                    ui.add_space(8.0);
                    ui.label(RichText::new("o pipeline").size(11.0).color(p.faint));
                    for (craft, role) in nw.kind.roles() {
                        ui.label(
                            RichText::new(format!("  {} · {role}", studio_name(*craft)))
                                .size(11.0)
                                .color(p.muted),
                        );
                    }
                    ui.add_space(12.0);
                    let popup = ui.ctx().any_popup_open();
                    let (esc, enter) = ui.input(|i| {
                        (
                            i.key_pressed(egui::Key::Escape),
                            i.key_pressed(egui::Key::Enter),
                        )
                    });
                    if esc && !popup {
                        cancel = true;
                    } else if enter && !popup && !nw.title.trim().is_empty() {
                        create = true;
                    }
                    ui.horizontal(|ui| {
                        if crate::kit::primary(ui, "criar obra", p).clicked() {
                            create = true;
                        }
                        if crate::kit::quiet(ui, None, "cancelar", p).clicked() {
                            st.new_work = None;
                            keep = false;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("esc cancelar · ↵ cria")
                                    .size(9.5)
                                    .color(p.faint),
                            );
                        });
                    });
                });
            if create {
                let id = st.works.create(&nw.title, nw.kind).id.clone();
                if let Some(w) = st.works.find_mut(&id) {
                    w.brief = nw.brief.clone();
                }
                st.works_dirty = true;
                st.open_work(&id);
                st.new_work = None;
                keep = false;
                if let Err(e) = st.works.save(&root) {
                    st.toast = Some(format!("Não foi possível salvar: {e}"));
                }
            }
            if !open || cancel {
                keep = false;
            }
            if keep && st.new_work.is_none() {
                st.new_work = Some(nw);
            }
        }
        if let Some(asset) = st.pending_asset.take() {
            let mut ordered: Vec<&Work> = st.works.items.iter().collect();
            ordered.sort_by(|a, b| {
                b.updated
                    .cmp(&a.updated)
                    .then_with(|| b.created.cmp(&a.created))
            });
            let mut chosen: Option<String> = st
                .work
                .clone()
                .filter(|id| ordered.iter().any(|w| w.id == *id))
                .or_else(|| ordered.first().map(|w| w.id.clone()));
            let mut close = false;
            let mut send = false;
            egui::Window::new(RichText::new("enviar para obra").font(crate::kit::bold(15.0)))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_width(400.0);
                    ui.label(
                        RichText::new(format!("{} · {}", studio_name(asset.studio), asset.title))
                            .font(crate::kit::medium(13.0))
                            .color(p.text),
                    );
                    ui.label(RichText::new(&asset.path).size(10.5).color(p.faint));
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("qual obra recebe este produto?")
                            .size(11.5)
                            .color(p.muted),
                    );
                    for w in &ordered {
                        if ui
                            .radio(
                                chosen.as_deref() == Some(w.id.as_str()),
                                format!("{}  ·  {}", w.title, work_name(w.kind)),
                            )
                            .clicked()
                        {
                            chosen = Some(w.id.clone());
                        }
                    }
                    if ordered.is_empty() {
                        ui.label(
                            RichText::new("Nenhuma obra ainda: crie uma no techne.")
                                .size(11.5)
                                .color(p.faint),
                        );
                    }
                    ui.add_space(12.0);
                    let popup = ui.ctx().any_popup_open();
                    let (esc, enter) = ui.input(|i| {
                        (
                            i.key_pressed(egui::Key::Escape),
                            i.key_pressed(egui::Key::Enter),
                        )
                    });
                    if esc && !popup {
                        close = true;
                    } else if enter && !popup && chosen.is_some() {
                        send = true;
                    }
                    ui.horizontal(|ui| {
                        if crate::kit::primary(ui, "enviar", p).clicked() {
                            send = true;
                        }
                        if crate::kit::quiet(ui, None, "cancelar", p).clicked() {
                            close = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("esc cancelar · ↵ enviar")
                                    .size(9.5)
                                    .color(p.faint),
                            );
                        });
                    });
                });
            if send {
                if let Some(id) = chosen {
                    let title = st
                        .works
                        .find(&id)
                        .map(|w| w.title.clone())
                        .unwrap_or_default();
                    if let Some(w) = st.works.find_mut(&id) {
                        let role = w.role_of(asset.studio).to_string();
                        let mut asset = asset.clone();
                        if asset.role.is_empty() {
                            asset.role = role;
                        }
                        w.add(asset.clone());
                        st.works_dirty = true;
                        if let Err(e) = st.works.save(&root) {
                            st.toast = Some(format!("Não foi possível salvar: {e}"));
                        } else {
                            st.toast =
                                Some(format!("\"{}\" enviado para \"{title}\".", asset.title));
                        }
                    }
                }
                close = true;
            }
            if !close {
                st.pending_asset = Some(asset);
            }
        }
        if let Some(t) = st.toast.take() {
            self.toast(t);
        }
    }
}

fn app_settings(app: &App) -> bool {
    app.settings_open
}

fn work_icon(k: WorkKind) -> &'static str {
    match k {
        WorkKind::Book => crate::icons::BOOK,
        WorkKind::Comic => crate::icons::BOOK_OPEN_TEXT,
        WorkKind::Film => crate::icons::CLAPPERBOARD,
        WorkKind::Album => crate::icons::MUSIC,
        WorkKind::Game => crate::icons::PUZZLE,
        WorkKind::Circuit => crate::icons::COMPONENT,
        WorkKind::Other => crate::icons::SHAPES,
    }
}

/// How much of the work's pipeline is filled and the line that says it:
/// "etapa 1 de 3 · faltam 2: visual · audio", or the done sentence.
fn obra_progresso(w: &Work) -> (f32, String) {
    let total = w.kind.roles().len().max(1);
    let missing: Vec<&str> = w.missing().iter().map(|(s, _)| studio_name(*s)).collect();
    let feitos = total.saturating_sub(missing.len());
    let fraction = feitos as f32 / total as f32;
    let label = if missing.is_empty() {
        format!("etapa {feitos} de {total} · pronta para coletar")
    } else {
        let falta = if missing.len() == 1 {
            "falta 1".to_string()
        } else {
            format!("faltam {}", missing.len())
        };
        format!(
            "etapa {feitos} de {total} · {falta}: {}",
            missing.join(" · ")
        )
    };
    (fraction, label)
}

fn work_row(ui: &mut egui::Ui, w: &Work, p: Palette) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 66.0), Sense::click());
    let hover = resp.hovered();
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    if hover {
        ui.painter()
            .rect_filled(rect.shrink2(egui::vec2(0.0, 1.0)), 10.0, p.bg_hover);
    }
    let cy = rect.center().y;
    let x = rect.left() + 14.0;
    ui.painter().text(
        egui::pos2(x + 8.0, cy),
        egui::Align2::CENTER_CENTER,
        work_icon(w.kind),
        crate::kit::icon_font(16.0),
        if hover { p.accent_strong } else { p.muted },
    );
    let mut tj = egui::text::LayoutJob::single_section(
        w.title.clone(),
        egui::TextFormat {
            font_id: crate::kit::medium(13.5),
            color: p.text,
            ..Default::default()
        },
    );
    tj.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 210.0).max(100.0));
    let tg = ui.fonts_mut(|f| f.layout_job(tj));
    ui.painter().galley(
        egui::pos2(x + 38.0, cy - 11.0 - tg.size().y / 2.0),
        tg,
        p.text,
    );

    let roles = w.kind.roles().len().max(1);
    let missing: Vec<&str> = w.missing().iter().map(|(s, _)| studio_name(*s)).collect();
    let done = roles.saturating_sub(missing.len());
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &format!("{} · {done}/{roles} · ", work_name(w.kind)),
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(11.0),
            color: p.faint,
            ..Default::default()
        },
    );
    if missing.is_empty() {
        job.append(
            "pronta para coletar",
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(11.0),
                color: p.muted,
                ..Default::default()
            },
        );
    } else {
        job.append(
            "falta ",
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(11.0),
                color: p.faint,
                ..Default::default()
            },
        );
        job.append(
            &missing.join(" · "),
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(11.0),
                color: p.muted,
                ..Default::default()
            },
        );
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 210.0).max(80.0));
    let g = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(
        egui::pos2(x + 38.0, cy + 8.0 - g.size().y / 2.0),
        g,
        p.faint,
    );

    let right = rect.right() - 14.0;
    ui.painter().text(
        egui::pos2(right, cy),
        egui::Align2::CENTER_CENTER,
        crate::icons::ARROW_RIGHT,
        crate::kit::icon_font(14.0),
        if hover { p.accent_strong } else { p.faint },
    );
    let track =
        egui::Rect::from_min_size(egui::pos2(right - 130.0, cy - 1.5), egui::vec2(96.0, 3.0));
    ui.painter().rect_filled(track, 1.5, p.bg_active);
    let mut fill = track;
    fill.set_width(track.width() * done as f32 / roles as f32);
    ui.painter().rect_filled(fill, 1.5, p.accent_strong);
    ui.painter().text(
        egui::pos2(track.left() - 12.0, cy),
        egui::Align2::RIGHT_CENTER,
        format!("{done}/{roles}"),
        egui::FontId::proportional(10.5),
        p.faint,
    );
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.bottom(),
        egui::Stroke::new(1.0_f32, p.border),
    );
    if hover {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, mtime: u64) -> Entry {
        Entry {
            path: path.into(),
            folder: false,
            size: 1,
            ctime: mtime,
            mtime,
        }
    }

    #[test]
    fn os_numeros_abrem_os_estudios_na_ordem_da_casa() {
        use egui::Key;
        let keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5];
        let got: Vec<Kind> = keys
            .iter()
            .filter_map(|k| crate::studios::studio_for_digit(*k))
            .collect();
        assert_eq!(
            got,
            vec![
                Kind::Literature,
                Kind::Visual,
                Kind::Cinema,
                Kind::Audio,
                Kind::Dev
            ]
        );
        assert_eq!(crate::studios::studio_for_digit(Key::Num0), None);
        assert_eq!(crate::studios::studio_for_digit(Key::Enter), None);
        assert_eq!(hub_key(Key::Enter), Some(HubKey::Continue));
        assert_eq!(hub_key(Key::C), Some(HubKey::Continue));
        assert_eq!(hub_key(Key::N), Some(HubKey::NewWork));
        assert_eq!(hub_key(Key::Escape), None);
    }

    #[test]
    fn o_ultimo_arquivo_de_cada_estudio_ignora_obras_e_pastas() {
        let files = vec![
            entry("Livros/a.md", 10),
            entry("Livros/b.md", 30),
            entry("Imagens/capa.png", 20),
            entry("Obras/velha/capa.png", 99),
            Entry {
                path: "Imagens".into(),
                folder: true,
                size: 0,
                ctime: 0,
                mtime: 0,
            },
            entry("Filmes/curta.tcinema", 40),
        ];
        let last = last_files(&files);
        let i = |c: Craft| Craft::ALL.iter().position(|x| *x == c).unwrap();
        assert_eq!(
            last[i(Craft::Literature)].as_ref().unwrap().path,
            "Livros/b.md"
        );
        assert_eq!(
            last[i(Craft::Visual)].as_ref().unwrap().path,
            "Imagens/capa.png"
        );
        assert_eq!(
            last[i(Craft::Cinema)].as_ref().unwrap().path,
            "Filmes/curta.tcinema"
        );
        assert!(last[i(Craft::Audio)].is_none());
    }

    #[test]
    fn a_continuacao_segue_o_ultimo_toque_e_cai_no_trabalho_mais_recente() {
        let mut st = Studio::default();
        let a = st.works.create("antiga", WorkKind::Book).id.clone();
        let b = st.works.create("recente", WorkKind::Film).id.clone();
        st.works.find_mut(&a).unwrap().updated = 10;
        st.works.find_mut(&b).unwrap().updated = 20;
        let none = [None, None, None, None, None];
        assert_eq!(
            continuation(&st, &none),
            Some(Continue::Work {
                id: b.clone(),
                title: "recente".into()
            })
        );

        st.recent = crate::studios::Recent {
            studio: Some(Kind::Audio),
            work: Some(b.clone()),
            studio_at: 30,
            work_at: 20,
        };
        assert_eq!(
            continuation(&st, &none),
            Some(Continue::Studio(Kind::Audio))
        );

        st.recent.work_at = 40;
        assert_eq!(
            continuation(&st, &none),
            Some(Continue::Work {
                id: b.clone(),
                title: "recente".into()
            })
        );

        let empty = Studio::default();
        let files = [entry("Filmes/x.tcinema", 50), entry("Imagens/x.png", 60)];
        let last = last_files(&files);
        assert_eq!(
            continuation(&empty, &last),
            Some(Continue::Studio(Kind::Visual))
        );
    }

    #[test]
    fn a_obra_diz_o_que_falta_sem_inventar() {
        let mut w = Work::new("x", "x", WorkKind::Book);
        w.add(Asset::new(
            Craft::Literature,
            "Livros/x.md",
            "x",
            "manuscrito",
        ));
        let missing: Vec<&str> = w.missing().iter().map(|(s, _)| studio_name(*s)).collect();
        assert_eq!(missing, vec!["visual", "audio"]);
        assert_eq!(work_name(w.kind), "livro");
    }

    #[test]
    fn hint_de_continuar_vem_primeiro() {
        let com = hub_hints(true);
        assert_eq!(com.first().copied(), Some(("↵", "continuar")));
        assert_eq!(com.len(), 3);
        let sem = hub_hints(false);
        assert_eq!(sem.first().copied(), Some(("1–5", "estúdios")));
    }

    #[test]
    fn a_barra_de_progresso_conta_as_etapas_do_pipeline() {
        let mut w = Work::new("x", "x", WorkKind::Book);
        let (frac, label) = obra_progresso(&w);
        assert_eq!(frac, 0.0);
        assert!(label.contains("etapa 0 de 3"));
        w.add(Asset::new(
            Craft::Literature,
            "Livros/x.md",
            "x",
            "manuscrito",
        ));
        let (frac, label) = obra_progresso(&w);
        assert!((frac - 1.0 / 3.0).abs() < 1e-5);
        assert!(label.contains("faltam 2"));
        w.add(Asset::new(
            Craft::Visual,
            "Imagens/capa.png",
            "capa",
            "capa e ilustrações",
        ));
        w.add(Asset::new(
            Craft::Audio,
            "Audio/trilha.mp3",
            "trilha",
            "trilha e audiobook",
        ));
        let (frac, label) = obra_progresso(&w);
        assert_eq!(frac, 1.0);
        assert!(label.contains("pronta para coletar"));
    }
}

#[cfg(test)]
mod abre_dentro {
    use super::opens_inside;

    #[test]
    fn o_manuscrito_abre_dentro_do_techne() {
        assert!(opens_inside("Livros/Vórtices/Manuscrito/01 — O céu.md"));
        assert!(opens_inside("Livros/Vórtices/Manuscrito/01 — O céu.MD"));
        assert!(!opens_inside("Livros/x.tbook"));
        assert!(!opens_inside("Filmes/x.mp4"));
        assert!(!opens_inside("Imagens/capa.png"));
    }
}
