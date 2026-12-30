//! The studios of techne: a hub, five crafts, and the works that join them.
//!
//! Each studio keeps its own state. The app draws one at a time; a studio
//! opens a document by leaving the suite (the note tab takes over), and a
//! product goes to a work through the small "enviar para obra" dialog.

pub mod audio;
pub mod bridge;
pub mod chrome;
pub mod cinema;
pub use techne_dev as dev;
mod dev_ui;
pub mod dock;
pub mod download;
pub mod history;
pub mod home;
pub mod lace;
pub mod light;
pub mod literature;
pub mod model;
pub mod print;
pub mod visual;

use std::path::Path;
use techne_core::techne::{Asset, Studio as Craft, WorkKind, Works};

/// Which screen of the suite is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Home,
    Literature,
    Visual,
    Cinema,
    Audio,
    Dev,
}

impl Kind {
    pub fn craft(self) -> Option<Craft> {
        match self {
            Kind::Home => None,
            Kind::Literature => Some(Craft::Literature),
            Kind::Visual => Some(Craft::Visual),
            Kind::Cinema => Some(Craft::Cinema),
            Kind::Audio => Some(Craft::Audio),
            Kind::Dev => Some(Craft::Dev),
        }
    }

    pub fn from_craft(c: Craft) -> Kind {
        match c {
            Craft::Literature => Kind::Literature,
            Craft::Visual => Kind::Visual,
            Craft::Cinema => Kind::Cinema,
            Craft::Audio => Kind::Audio,
            Craft::Dev => Kind::Dev,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Home => "techne",
            Kind::Literature => "letter studio",
            Kind::Visual => "visual studio",
            Kind::Cinema => "cinema studio",
            Kind::Audio => "audio studio",
            Kind::Dev => "dev studio",
        }
    }

    /// The stable id of the screen, used by the hub's small state file.
    pub fn id(self) -> &'static str {
        match self {
            Kind::Home => "home",
            Kind::Literature => "letter",
            Kind::Visual => "visual",
            Kind::Cinema => "cinema",
            Kind::Audio => "audio",
            Kind::Dev => "dev",
        }
    }

    pub fn from_id(id: &str) -> Option<Kind> {
        Some(match id {
            "home" => Kind::Home,
            "letter" | "literature" | "literatura" => Kind::Literature,
            "visual" => Kind::Visual,
            "cinema" => Kind::Cinema,
            "audio" | "áudio" => Kind::Audio,
            "dev" => Kind::Dev,
            _ => return None,
        })
    }
}

/// The five studios in the order of the house's index (`1`..`5`).
pub(crate) fn studio_for_digit(key: eframe::egui::Key) -> Option<Kind> {
    use eframe::egui::Key;
    match key {
        Key::Num1 => Some(Kind::Literature),
        Key::Num2 => Some(Kind::Visual),
        Key::Num3 => Some(Kind::Cinema),
        Key::Num4 => Some(Kind::Audio),
        Key::Num5 => Some(Kind::Dev),
        _ => None,
    }
}

/// What the person touched last, kept across launches in
/// `.anima/techne/hub.json` so the hub can offer one continuation.
#[derive(Clone, Debug, Default)]
pub struct Recent {
    pub studio: Option<Kind>,
    pub work: Option<String>,
    pub studio_at: i64,
    pub work_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LastTouched {
    Studio(Kind),
    Work,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl Recent {
    pub fn touch_studio(&mut self, kind: Kind) {
        self.studio = Some(kind);
        self.studio_at = now_ms();
    }

    pub fn touch_work(&mut self, id: &str) {
        self.work = Some(id.to_string());
        self.work_at = now_ms();
    }

    /// The most recent touch; work wins a tie so a work opened at the same
    /// instant as a studio still reads as "continue the work".
    pub fn last(&self) -> Option<LastTouched> {
        match (self.studio, self.work.as_ref()) {
            (Some(_), Some(_)) if self.studio_at > self.work_at => {
                self.studio.map(LastTouched::Studio)
            }
            (_, Some(_)) => Some(LastTouched::Work),
            (Some(k), None) => Some(LastTouched::Studio(k)),
            _ => None,
        }
    }

    fn path(root: &Path) -> std::path::PathBuf {
        techne_core::vault::config_dir(root)
            .join("techne")
            .join("hub.json")
    }

    pub(crate) fn load(root: &Path) -> Recent {
        let Ok(text) = std::fs::read_to_string(Recent::path(root)) else {
            return Recent::default();
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Recent::default();
        };
        Recent {
            studio: v["studio"].as_str().and_then(Kind::from_id),
            work: v["work"].as_str().map(str::to_string),
            studio_at: v["studio_at"].as_i64().unwrap_or(0),
            work_at: v["work_at"].as_i64().unwrap_or(0),
        }
    }

    fn save(&self, root: &Path) {
        let path = Recent::path(root);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let body = serde_json::json!({
            "studio": self.studio.map(Kind::id),
            "studio_at": self.studio_at,
            "work": self.work,
            "work_at": self.work_at,
        });
        let _ = std::fs::write(
            path,
            serde_json::to_string_pretty(&body).unwrap_or_default(),
        );
    }
}

/// The new-work dialog's fields.
#[derive(Clone, Debug)]
pub struct NewWork {
    pub title: String,
    pub kind: WorkKind,
    pub brief: String,
}

impl Default for NewWork {
    fn default() -> Self {
        NewWork {
            title: String::new(),
            kind: WorkKind::Book,
            brief: String::new(),
        }
    }
}

pub struct Studio {
    pub kind: Kind,
    pub works: Works,
    /// The work open in the hub, if any.
    pub work: Option<String>,
    pub new_work: Option<NewWork>,
    pub visual: visual::Visual,
    pub model: model::Model,
    pub lace: lace::Lace,
    pub literature: literature::Literature,
    pub cinema: cinema::Cinema,
    pub audio: audio::Audio,
    pub dev: dev::Dev,
    pub bridge: bridge::Bridge,
    /// A product waiting for the work it goes to.
    pub pending_asset: Option<Asset>,
    /// The registry changed and must be written before the frame ends.
    pub works_dirty: bool,
    pub toast: Option<String>,
    /// The header's vault button was pressed: show the vault picker.
    pub switch_vault: bool,
    /// What the person touched last, for the hub's continuation line.
    pub recent: Recent,
    /// The unified undo/redo history shared by every studio.
    pub history: history::History,
    /// The dockable panel workspace of the open studio, saved per studio in
    /// the vault (`.anima/techne/workspaces/<studio>.json`).
    pub dock: dock::Dock,
}

impl Studio {
    pub fn new(root: &Path) -> Studio {
        let mut st = Studio {
            kind: Kind::Home,
            works: Works::load(root),
            work: None,
            new_work: None,
            visual: visual::Visual::default(),
            model: model::Model::default(),
            lace: lace::Lace::default(),
            literature: literature::Literature::default(),
            cinema: cinema::Cinema::default(),
            audio: audio::Audio::default(),
            dev: dev::Dev::default(),
            bridge: bridge::Bridge::default(),
            pending_asset: None,
            works_dirty: false,
            toast: None,
            switch_vault: false,
            recent: Recent::load(root),
            history: history::History::default(),
            dock: dock::Dock::load(root),
        };
        // A fresh process has no live undo stacks: a log left by a previous
        // run would only point at steps that no longer exist.
        history::clear_log(root);
        st.refresh(root);
        if let Ok(tab) = std::env::var("TECHNE_VISUAL_TAB") {
            match tab.as_str() {
                "3d" | "model" | "mesh" | "malha" => st.visual.tab = visual::Tab::Model,
                "renda" | "lace" => {
                    st.visual.tab = visual::Tab::Paint;
                    st.visual.tool = Some(visual::Tool::Lace);
                }
                "print" | "retícula" | "retinula" => {
                    st.visual.tab = visual::Tab::Paint;
                    st.visual.tool = Some(visual::Tool::Print);
                }
                "references" | "referências" | "references_tab" | "materiais" | "materials" | "imagens" | "images" => {
                    st.visual.tab = visual::Tab::References;
                }
                _ => st.visual.tab = visual::Tab::Paint,
            }
        }
        if let Ok(view) = std::env::var("TECHNE_LACE_VIEW") {
            st.lace.view = match view.as_str() {
                "plano" | "plan" | "2d" => lace::View::Plan,
                "arte" | "art" | "desenho" => lace::View::Art,
                _ => lace::View::ThreeD,
            };
        }
        if let Ok(path) = std::env::var("TECHNE_LACE_ART") {
            st.lace.pending_art = Some(std::path::PathBuf::from(path));
            st.lace.view = lace::View::Art;
        }
        if let Ok(style) = std::env::var("TECHNE_LACE_STYLE") {
            let key = style.to_lowercase().replace('é', "e").replace('ç', "c");
            let picked = match key.as_str() {
                "chantilly" => Some(techne_core::lace::Style::Chantilly),
                "guipure" => Some(techne_core::lace::Style::Guipure),
                "alencon" => Some(techne_core::lace::Style::Alencon),
                "cluny" => Some(techne_core::lace::Style::Cluny),
                "crochet" => Some(techne_core::lace::Style::Crochet),
                "eyelet" => Some(techne_core::lace::Style::Eyelet),
                "pointesprit" | "point d'esprit" => Some(techne_core::lace::Style::PointEsprit),
                _ => None,
            };
            if let Some(style) = picked {
                st.lace.spec = techne_core::lace::LaceSpec::preset(style);
                st.lace.name = techne_core::techne::slug(style.label());
                st.lace.dirty = true;
                st.lace.doc = None;
            }
        }
        if let Ok(id) = std::env::var("TECHNE_WORK") {
            if st.works.find(&id).is_some() {
                st.work = Some(id.clone());
                st.recent.touch_work(&id);
            }
        }
        st
    }

    pub fn refresh(&mut self, root: &Path) {
        self.visual.refresh(root);
        self.lace.refresh(root);
        self.cinema.refresh(root);
        self.audio.refresh(root);
        self.dev.refresh(root);
    }

    pub fn save(&mut self, root: &Path) {
        self.visual.save();
        self.cinema.save(root);
        self.audio.save(root);
        self.dev.save(root);
        self.recent.save(root);
        if self.dock.dirty {
            if let Err(e) = self.dock.save(root) {
                self.toast = Some(format!("Não foi possível salvar o workspace: {e}"));
            }
        }
        if self.works_dirty {
            if let Err(e) = self.works.save(root) {
                self.toast = Some(format!("Não foi possível salvar as obras: {e}"));
            } else {
                self.works_dirty = false;
            }
        }
    }

    pub fn open_work(&mut self, id: &str) {
        self.work = Some(id.to_string());
        self.recent.touch_work(id);
        self.kind = Kind::Home;
    }

    /// Writes the work registry if a dialog or a studio changed it.
    pub fn save_works_if_dirty(&mut self, root: Option<&Path>) {
        if !self.works_dirty {
            return;
        }
        let Some(root) = root else { return };
        if let Err(e) = self.works.save(root) {
            self.toast = Some(format!("Não foi possível salvar as obras: {e}"));
        } else {
            self.works_dirty = false;
        }
    }

    /// The product each studio would offer now, by craft.
    pub fn asset_for(&self, craft: Craft, root: &Path) -> Option<Asset> {
        match craft {
            Craft::Literature => {
                let rel = self.literature.library.selected.clone()?;
                let title = std::fs::read_to_string(root.join(&rel))
                    .ok()
                    .and_then(|text| techne_core::scriptorium::sheet::split(&text).0)
                    .and_then(|fm| {
                        fm.get("titulo")
                            .and_then(|t| t.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| techne_core::scriptorium::book::title_from_name(&rel));
                Some(Asset::new(craft, rel, title, "manuscrito"))
            }
            Craft::Visual => {
                if self.visual.tool == Some(visual::Tool::Lace) {
                    if let Some(rel) = self.lace.rel.clone() {
                        let title = rel
                            .rsplit('/')
                            .next()
                            .unwrap_or(&rel)
                            .trim_end_matches(".obj")
                            .to_string();
                        return Some(Asset::new(craft, rel, title, "renda 3D"));
                    }
                }
                if self.visual.tab == visual::Tab::Model {
                    if let Some(rel) = self.model.rel.clone() {
                        let title = rel
                            .rsplit('/')
                            .next()
                            .unwrap_or(&rel)
                            .trim_end_matches(".tmodel")
                            .to_string();
                        return Some(Asset::new(craft, rel, title, "modelo 3D"));
                    }
                }
                if let Some(rel) = self.visual.path.clone() {
                    return Some(Asset::new(
                        craft,
                        rel.clone(),
                        self.visual.title(),
                        "storyboard",
                    ));
                }
                if let Some(rel) = self.model.rel.clone() {
                    let title = rel
                        .rsplit('/')
                        .next()
                        .unwrap_or(&rel)
                        .trim_end_matches(".tmodel")
                        .to_string();
                    return Some(Asset::new(craft, rel, title, "modelo 3D"));
                }
                None
            }
            Craft::Cinema => {
                let rel = self.cinema.rel.clone()?;
                let mp4 = techne_core::compositor::Comp::export_rel(&rel);
                let path = if root.join(&mp4).is_file() { mp4 } else { rel };
                Some(Asset::new(
                    craft,
                    path,
                    self.cinema.comp.name.clone(),
                    "montagem",
                ))
            }
            Craft::Audio => {
                if let Some(sess) = &self.audio.session {
                    let title = if sess.name.is_empty() {
                        "sessão".to_string()
                    } else {
                        sess.name.clone()
                    };
                    let path = self.audio.session_path.as_ref().map(|p| {
                        p.strip_prefix(root)
                            .map(|r| r.to_string_lossy().replace('\\', "/"))
                            .unwrap_or_else(|_| p.to_string_lossy().replace('\\', "/"))
                    });
                    if let Some(path) = path {
                        return Some(Asset::new(craft, path, title, "sessão de áudio"));
                    }
                }
                let rel = self.audio.selected.clone()?;
                let title = rel
                    .rsplit('/')
                    .next()
                    .unwrap_or(&rel)
                    .rsplit_once('.')
                    .map(|x| x.0.to_string())
                    .unwrap_or_else(|| rel.clone());
                Some(Asset::new(craft, rel, title, "áudio"))
            }
            Craft::Dev => {
                if let Some(rel) = self.dev.pcb_rel.clone() {
                    let kicad = rel.trim_end_matches(".json").to_string() + ".kicad_pcb";
                    let path = if root.join(&kicad).is_file() {
                        kicad
                    } else {
                        rel
                    };
                    return Some(Asset::new(craft, path, self.dev.pcb.name.clone(), "placa"));
                }
                let folder = self.dev.folder.clone()?;
                let title = folder
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "projeto".into());
                Some(Asset::new(
                    craft,
                    folder.to_string_lossy().into_owned(),
                    title,
                    "projeto",
                ))
            }
        }
    }

    /// Adds the current product of `craft` to a work.
    pub fn send(&mut self, root: &Path, work: &str, craft: Craft) -> bool {
        let Some(asset) = self.asset_for(craft, root) else {
            return false;
        };
        let Some(w) = self.works.find_mut(work) else {
            return false;
        };
        if asset.role.is_empty() {
            let role = w.role_of(craft).to_string();
            let mut asset = asset;
            asset.role = role;
            w.add(asset);
        } else {
            w.add(asset);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        w.updated = now;
        self.works_dirty = true;
        true
    }
}

impl Default for Studio {
    fn default() -> Self {
        Studio {
            kind: Kind::Home,
            works: Works::default(),
            work: None,
            new_work: None,
            visual: visual::Visual::default(),
            model: model::Model::default(),
            lace: lace::Lace::default(),
            literature: literature::Literature::default(),
            cinema: cinema::Cinema::default(),
            audio: audio::Audio::default(),
            dev: dev::Dev::default(),
            bridge: bridge::Bridge::default(),
            pending_asset: None,
            works_dirty: false,
            toast: None,
            switch_vault: false,
            recent: Recent::default(),
            history: history::History::default(),
            dock: dock::Dock::default(),
        }
    }
}

/// What the shared studio header asked for.
#[derive(Default)]
pub struct HeaderAction {
    pub back: bool,
    pub notes: bool,
}

/// Truncates a label with an ellipsis to fit within `max_w`, keeping the
/// original when it already fits.
fn ellipsize(
    ui: &eframe::egui::Ui,
    text: &str,
    font: eframe::egui::FontId,
    max_w: f32,
) -> String {
    let measure = |s: &str| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(s.to_string(), font.clone(), eframe::egui::Color32::WHITE)
                .size()
                .x
        })
    };
    if measure(text) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut probe = out.clone();
        probe.push(ch);
        probe.push('…');
        if measure(&probe) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

/// The strip on top of every studio: the way back to techne, the name of the
/// studio, and the two doors — the notes, and the work that receives a product.
pub fn header(
    app: &crate::app::App,
    st: &mut Studio,
    ui: &mut eframe::egui::Ui,
    title: &str,
    subtitle: &str,
) -> HeaderAction {
    use eframe::egui;
    let p = app.palette;
    let mut act = HeaderAction::default();
    // The dock workspace follows the open studio; keep it loaded/saved with
    // the studio even though the shared header no longer draws a dock menu.
    if let Some(root) = app.vault.as_ref().map(|v| v.root.clone()) {
        st.dock.sync(&root, st.kind);
    }
    // One thin line, not a toolbar: hierarchy on the left, global doors on
    // the right, aligned to the studio sheet's inner margins.
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(1.0_f32, p.border),
    );
    let content = rect.shrink2(egui::vec2(0.0, 5.0));
    let compact = content.width() < 640.0;

    // Lay the right-hand actions first so the breadcrumb/subtitle can be
    // clipped and truncated against their real width instead of overlapping.
    let mut right_min_x = content.right();
    {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(content)
                .layout(egui::Layout::right_to_left(egui::Align::Center))
                .id_salt("studio-header-actions"),
        );
        let ui = &mut child;
        ui.set_clip_rect(content);
        ui.spacing_mut().item_spacing.x = 6.0;

        let has = st
            .kind
            .craft()
            .and_then(|c| st.asset_for(c, app.vault.as_ref()?.root.as_path()))
            .is_some();
        let r = if compact {
            crate::kit::icon_button(ui, crate::icons::SHARE_2, "enviar para obra", false, p)
        } else {
            crate::kit::button(ui, Some(crate::icons::SHARE_2), "enviar para obra", p)
        };
        right_min_x = right_min_x.min(r.rect.left());
        if r.clicked() {
            if !has {
                st.toast =
                    Some("Abra um produto deste estúdio antes de enviá-lo a uma obra.".into());
            } else if st.works.items.is_empty() {
                st.toast = Some("Crie uma obra no techne para juntar os estúdios.".into());
            } else if let (Some(craft), Some(root)) =
                (st.kind.craft(), app.vault.as_ref().map(|v| v.root.clone()))
            {
                st.pending_asset = st.asset_for(craft, &root);
            }
        }
        if let Some(root) = app.vault.as_ref().map(|v| v.root.clone()) {
            let r = if compact {
                crate::kit::icon_button(
                    ui,
                    crate::icons::EXTERNAL_LINK,
                    &st.bridge.status,
                    false,
                    p,
                )
            } else {
                crate::studios::chrome::ateliet(ui, p).on_hover_text(&st.bridge.status)
            };
            right_min_x = right_min_x.min(r.rect.left());
            if r.clicked() {
                if let Err(e) = st.bridge.launch(&root) {
                    st.toast = Some(e);
                }
            }
        }
        let r = if compact {
            crate::kit::icon_button(
                ui,
                crate::icons::STICKY_NOTE,
                "voltar às notas do ateliet · ⌘⇧e",
                false,
                p,
            )
        } else {
            crate::studios::chrome::notes(ui, p)
                .on_hover_text("voltar às notas do ateliet · ⌘⇧e")
        };
        right_min_x = right_min_x.min(r.rect.left());
        if r.clicked() {
            act.notes = true;
        }
        let r = crate::kit::icon_button(
            ui,
            crate::icons::CLOCK,
            "histórico unificado (⌘Z · ⇧⌘Z)",
            st.history.open,
            p,
        );
        right_min_x = right_min_x.min(r.rect.left());
        if r.clicked() {
            st.history.open = !st.history.open;
        }
        if let Some(v) = app.vault.as_ref() {
            if !compact {
                ui.add_space(2.0);
                let (sep, _) =
                    ui.allocate_exact_size(egui::vec2(1.0, 16.0), egui::Sense::hover());
                ui.painter().vline(
                    sep.center().x,
                    sep.y_range(),
                    egui::Stroke::new(1.0_f32, p.border_strong),
                );
                right_min_x = right_min_x.min(sep.left());
                ui.add_space(2.0);
            }
            let name = v
                .root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| v.root.display().to_string());
            let tip = format!("Trocar de cofre\n{}", v.root.display());
            let r = if compact {
                crate::kit::icon_button(ui, crate::icons::FOLDER_CLOSED, &tip, false, p)
            } else {
                let name = ellipsize(
                    ui,
                    &name,
                    egui::FontId::proportional(crate::kit::BTN_FONT),
                    72.0,
                );
                crate::kit::button(
                    ui,
                    Some(crate::icons::FOLDER_CLOSED),
                    &format!("cofre · {name}"),
                    p,
                )
                .on_hover_text(tip)
            };
            right_min_x = right_min_x.min(r.rect.left());
            if r.clicked() {
                st.switch_vault = true;
            }
        }
    }

    let left_w = (right_min_x - 12.0 - content.left()).max(0.0);
    if left_w > 0.0 {
        let left_rect = egui::Rect::from_min_max(
            content.min,
            egui::pos2(content.left() + left_w, content.bottom()),
        );
        let crumb_w = (left_w * 0.64).clamp(96.0, 420.0).min(left_w);
        let crumb_rect = egui::Rect::from_min_max(
            left_rect.min,
            egui::pos2(left_rect.left() + crumb_w, left_rect.bottom()),
        );
        let mut crumb_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(crumb_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center))
                .id_salt("studio-header-crumbs"),
        );
        crumb_ui.set_clip_rect(crumb_rect);
        if crate::studios::chrome::breadcrumb(&mut crumb_ui, "techne", title, p) {
            act.back = true;
        }
        let used = crumb_ui.min_rect().width().clamp(0.0, crumb_w);
        drop(crumb_ui);
        if !subtitle.is_empty() {
            let sub_x = left_rect.left() + used + 10.0;
            let sub_w = left_rect.right() - sub_x;
            if sub_w > 24.0 {
                let sub_rect = egui::Rect::from_min_max(
                    egui::pos2(sub_x, left_rect.top()),
                    egui::pos2(sub_x + sub_w, left_rect.bottom()),
                );
                let mut sub_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(sub_rect)
                        .layout(egui::Layout::left_to_right(egui::Align::Center))
                        .id_salt("studio-header-subtitle"),
                );
                sub_ui.set_clip_rect(sub_rect);
                let mut job = egui::text::LayoutJob::single_section(
                    subtitle.to_string(),
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(11.0),
                        color: p.muted,
                        ..Default::default()
                    },
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(sub_w);
                let _ = sub_ui.add(egui::Label::new(job).selectable(false));
            }
        }
    }

    // `1`..`5` open a studio from any other studio, except where a plain
    // number already means something (the model editor's 1/2/3) and while a
    // text field or a dialog owns the keyboard.
    if st.kind != Kind::Home {
        st.recent.touch_studio(st.kind);
        let model_numbers = st.kind == Kind::Visual && st.visual.tab == visual::Tab::Model;
        let blocked = model_numbers
            || st.new_work.is_some()
            || st.pending_asset.is_some()
            || st.literature.dialog.is_some()
            || ui.ctx().any_popup_open()
            || ui.ctx().egui_wants_keyboard_input();
        if !blocked {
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
                ] {
                    if i.consume_key(egui::Modifiers::NONE, key) {
                        return Some(key);
                    }
                }
                None
            });
            if let Some(k) = hit.and_then(studio_for_digit) {
                if let Some(root) = app.vault.as_ref().map(|v| v.root.clone()) {
                    st.kind = k;
                    st.work = None;
                    st.recent.touch_studio(k);
                    st.refresh(&root);
                }
            }
        }
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn o_ultimo_toque_volta_do_cofre() {
        let d = tempfile::tempdir().unwrap();
        let mut recent = Recent::default();
        recent.touch_studio(Kind::Cinema);
        recent.touch_work("a-cidade-e-as-serras");
        recent.save(d.path());
        let back = Recent::load(d.path());
        assert_eq!(back.studio, Some(Kind::Cinema));
        assert_eq!(back.work.as_deref(), Some("a-cidade-e-as-serras"));
        assert_eq!(back.last(), Some(LastTouched::Work));
        assert_eq!(Kind::from_id("letter"), Some(Kind::Literature));
        assert_eq!(Kind::from_id("nada"), None);
    }

    #[test]
    fn um_produto_de_cada_estudio_atravessa_para_a_obra() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir_all(techne_core::vault::config_dir(root)).unwrap();
        std::fs::create_dir_all(root.join("Livros")).unwrap();
        std::fs::write(
            root.join("Livros/romance.md"),
            "---\ntitulo: Romance\n---\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("Filmes")).unwrap();
        std::fs::create_dir_all(root.join("Modelos")).unwrap();
        std::fs::create_dir_all(root.join("Audio")).unwrap();
        std::fs::write(root.join("Filmes/curta.cinema"), "{}").unwrap();
        std::fs::write(root.join("Modelos/peca.glb"), b"glb").unwrap();
        std::fs::write(root.join("Audio/tema.mp3"), b"mp3").unwrap();

        let mut st = Studio::new(root);
        let id = st.works.create("Obra completa", WorkKind::Film).id.clone();
        st.literature.library.selected = Some("Livros/romance.md".into());
        st.cinema.rel = Some("Filmes/curta.cinema".into());
        st.model.rel = Some("Modelos/peca.tmodel".into());
        st.audio.selected = Some("Audio/tema.mp3".into());
        st.dev.folder = Some(root.join("Livros"));

        for craft in Craft::ALL {
            assert!(
                st.send(root, &id, craft),
                "{} deveria entregar um produto",
                craft.label()
            );
        }
        let w = st.works.find(&id).unwrap();
        assert_eq!(w.assets.len(), 5, "{:?}", w.assets);
        assert_eq!(w.count(Craft::Literature), 1);
        assert_eq!(w.count(Craft::Visual), 1);
        assert_eq!(w.count(Craft::Cinema), 1);
        assert_eq!(w.count(Craft::Audio), 1);
        assert_eq!(w.count(Craft::Dev), 1);
        assert!(w.missing().is_empty(), "{:?}", w.missing());

        // the registry round-trips through the vault
        st.works.save(root).unwrap();
        let back = Works::load(root);
        assert_eq!(back.find(&id).unwrap().assets.len(), 5);
    }

    #[test]
    fn a_renda_entrega_o_obj_quando_esta_salva() {
        let mut st = Studio::default();
        st.visual.tool = Some(visual::Tool::Lace);
        st.lace.rel = Some("Modelos/Renda/chantilly.obj".into());
        let a = st.asset_for(Craft::Visual, Path::new("/tmp")).unwrap();
        assert_eq!(a.path, "Modelos/Renda/chantilly.obj");
        assert_eq!(a.role, "renda 3D");
    }

    #[test]
    fn o_visual_entrega_o_modelo_3d_quando_ele_existe() {
        let mut st = Studio::default();
        st.visual.path = Some("Storyboards/x.storyboard".into());
        st.model.rel = Some("Modelos/x.tmodel".into());
        st.visual.tab = visual::Tab::Model;
        let a = st.asset_for(Craft::Visual, Path::new("/tmp")).unwrap();
        assert_eq!(a.path, "Modelos/x.tmodel");
        assert_eq!(a.role, "modelo 3D");
    }
}
