//! Elenco (cast): the book's characters as a native master-detail sheet editor.
//! Reads `book::characters`, parses each sheet with `Sheet::parse` and writes
//! the edited sheet back to the same Markdown note, preserving its format.
//!
//! The model note (`scriptorium: modelo-ficha`) is edited in place here too,
//! using the same `book::ensure_character_model` / `book::apply_character_model`
//! helpers as the rest of the app, without leaving the letter studio.

use super::style;
use crate::app::App;
use crate::host::{self, Caches};
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use crate::vault::Vault;
use eframe::egui::{self, pos2, vec2, Color32, RichText, Sense, Stroke};
use serde_json::{json, Value as Json};
use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};
use techne_core::scriptorium::link_text;
use techne_core::scriptorium::book;
use techne_core::scriptorium::sheet::{attr_label, rel_name, section_icon, Sheet};

pub(super) struct SheetEdit {
    pub path: String,
    pub name: String,
    pub sheet: Sheet,
    pub mtime: Option<SystemTime>,
    pub edited: Option<Instant>,
}

pub struct CastState {
    pub dirty: bool,
    selected: Option<String>,
    query: String,
    sheet: Option<SheetEdit>,
    show_all_attrs: bool,
    bond_for: Option<String>,
    add: HashMap<String, String>,
    new_section: String,
    new_list: String,
    model: Option<SheetEdit>,
    model_open: bool,
    confirm_apply: bool,
    reveal_selected: bool,
}

impl Default for CastState {
    fn default() -> CastState {
        CastState {
            dirty: false,
            selected: None,
            query: String::new(),
            sheet: None,
            show_all_attrs: false,
            bond_for: None,
            add: HashMap::new(),
            new_section: String::new(),
            new_list: String::new(),
            model: None,
            model_open: false,
            confirm_apply: false,
            reveal_selected: true,
        }
    }
}

struct CharRow {
    path: String,
    name: String,
    role: String,
    color: String,
    retrato: String,
}

const MAIN_ATTRS: [(&str, &str); 8] = [
    ("nome_completo", "Nome completo"),
    ("papel", "Papel"),
    ("idade", "Idade"),
    ("genero", "Gênero"),
    ("filiacao", "Clã / filiação"),
    ("frase", "Frase marcante"),
    ("cor", "Cor (hex)"),
    ("retrato", "Retrato (imagem do cofre)"),
];

impl App {
    pub(super) fn letter_cast_select(&mut self, st: &mut Studio, path: &str) {
        if !self.letter_save_cast(st) {
            return;
        }
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        let abs = root.join(path);
        let text = match std::fs::read_to_string(&abs) {
            Ok(t) => t,
            Err(e) => {
                st.toast = Some(format!("Não foi possível abrir {path}: {e}"));
                return;
            }
        };
        let mtime = std::fs::metadata(&abs).and_then(|m| m.modified()).ok();
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".md")
            .to_string();
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.cast.selected = Some(path.to_string());
            ws.cast.reveal_selected = true;
            ws.cast.sheet = Some(SheetEdit {
                path: path.to_string(),
                name,
                sheet: Sheet::parse(&text),
                mtime,
                edited: None,
            });
            ws.cast.dirty = false;
            ws.cast.model_open = false;
            ws.cast.confirm_apply = false;
            ws.cast.bond_for = None;
            ws.cast.add.clear();
            ws.cast.new_section.clear();
            ws.cast.new_list.clear();
        }
    }

    pub(super) fn letter_save_cast(&mut self, st: &mut Studio) -> bool {
        let prepared: Vec<(bool, String, String)> = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return true;
            };
            if !ws.cast.dirty {
                return true;
            }
            let model_open = ws.cast.model_open;
            let mut out = Vec::new();
            if let Some(edit) = ws.cast.sheet.as_ref() {
                if edit.edited.is_some() || !model_open {
                    out.push((false, edit.path.clone(), edit.sheet.to_text()));
                }
            }
            if let Some(edit) = ws.cast.model.as_ref() {
                if edit.edited.is_some() || model_open {
                    out.push((true, edit.path.clone(), edit.sheet.to_text()));
                }
            }
            if out.is_empty() {
                if let Some(edit) = ws.cast.sheet.as_ref() {
                    out.push((false, edit.path.clone(), edit.sheet.to_text()));
                } else if let Some(edit) = ws.cast.model.as_ref() {
                    out.push((true, edit.path.clone(), edit.sheet.to_text()));
                }
            }
            out
        };
        if prepared.is_empty() {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cast.dirty = false;
            }
            return true;
        }
        let mut ok = true;
        for (is_model, path, text) in prepared {
            match self.letter_write(&path, &text) {
                Ok(()) => {
                    let mtime = self
                        .vault
                        .as_ref()
                        .and_then(|v| std::fs::metadata(v.root.join(&path)).ok())
                        .and_then(|m| m.modified().ok());
                    if let Some(ws) = st.literature.workspace.as_mut() {
                        let edit = if is_model {
                            ws.cast.model.as_mut()
                        } else {
                            ws.cast.sheet.as_mut()
                        };
                        if let Some(edit) = edit {
                            edit.mtime = mtime;
                            edit.edited = None;
                        }
                    }
                }
                Err(e) => {
                    ok = false;
                    if let Some(ws) = st.literature.workspace.as_mut() {
                        let edit = if is_model {
                            ws.cast.model.as_mut()
                        } else {
                            ws.cast.sheet.as_mut()
                        };
                        if let Some(edit) = edit {
                            edit.edited = Some(Instant::now());
                        }
                    }
                    st.toast = Some(e);
                }
            }
        }
        if ok {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cast.dirty = false;
            }
        }
        ok
    }

    fn letter_cast_open_model(&mut self, st: &mut Studio, book_path: &str) {
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            st.toast = Some("Cofre fechado.".into());
            return;
        };
        let author = self.letter_author();
        let res = match self.vault.as_ref() {
            Some(v) => match v.index.read() {
                Ok(ix) => match book::book_by_path(&ix, book_path, &author) {
                    Some(b) => book::ensure_character_model(&v.root, &ix, &b),
                    None => Err("Livro não encontrado.".into()),
                },
                Err(e) => Err(e.to_string()),
            },
            None => Err("Cofre fechado.".into()),
        };
        let (path, created) = match res {
            Ok(x) => x,
            Err(e) => {
                st.toast = Some(format!("Não foi possível abrir o modelo de ficha: {e}"));
                return;
            }
        };
        if created {
            self.letter_written(std::slice::from_ref(&path));
        }
        let text = match std::fs::read_to_string(root.join(&path)) {
            Ok(t) => t,
            Err(e) => {
                st.toast = Some(format!("Não foi possível ler {path}: {e}"));
                return;
            }
        };
        let mtime = std::fs::metadata(root.join(&path))
            .and_then(|m| m.modified())
            .ok();
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or(&path)
            .trim_end_matches(".md")
            .to_string();
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.cast.model = Some(SheetEdit {
                path,
                name,
                sheet: Sheet::parse(&text),
                mtime,
                edited: None,
            });
            ws.cast.model_open = true;
            ws.cast.confirm_apply = false;
            ws.cast.bond_for = None;
            ws.cast.add.clear();
            ws.cast.new_section.clear();
            ws.cast.new_list.clear();
        }
        if created {
            st.toast = Some("Modelo de ficha criado.".into());
        }
    }

    fn letter_cast_apply_model(
        &mut self,
        st: &mut Studio,
        book_path: &str,
        chars: &[String],
        selected: Option<String>,
    ) {
        if !self.letter_save_cast(st) {
            return;
        }
        let author = self.letter_author();
        let res = match self.vault.as_ref() {
            Some(v) => match v.index.read() {
                Ok(ix) => match book::book_by_path(&ix, book_path, &author) {
                    Some(b) => book::apply_character_model(&v.root, &ix, &b, chars),
                    None => Err("Livro não encontrado.".into()),
                },
                Err(e) => Err(e.to_string()),
            },
            None => Err("Cofre fechado.".into()),
        };
        match res {
            Ok(changed) => {
                let n = changed.len();
                if n > 0 {
                    self.letter_written(&changed);
                    st.toast = Some(format!(
                        "Modelo aplicado a {n} {}.",
                        if n == 1 { "ficha" } else { "fichas" }
                    ));
                } else {
                    st.toast = Some(
                        if chars.len() <= 1 {
                            "A ficha já tem tudo o que o modelo pede."
                        } else {
                            "As fichas já têm tudo o que o modelo pede."
                        }
                        .into(),
                    );
                }
                let model_is_open = st
                    .literature
                    .workspace
                    .as_ref()
                    .is_some_and(|w| w.cast.model_open);
                if !model_is_open {
                    if let Some(sel) = selected {
                        if changed.iter().any(|p| p == &sel) {
                            self.letter_cast_select(st, &sel);
                        }
                    }
                }
            }
            Err(e) => st.toast = Some(format!("Não foi possível aplicar o modelo: {e}")),
        }
    }

    pub(super) fn cast_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let book_path = match st.literature.workspace.as_ref() {
            Some(ws) => ws.book.clone(),
            None => return,
        };
        let (book_title, chars, rows) = match self.letter_book(&book_path) {
            Some((b, _)) => {
                let mut chars = Vec::new();
                let mut rows = Vec::new();
                if let Some(v) = self.vault.as_ref() {
                    if let Ok(ix) = v.index.read() {
                        chars = book::characters(&ix, &b);
                        for path in &chars {
                            let name = path
                                .rsplit('/')
                                .next()
                                .unwrap_or(path)
                                .trim_end_matches(".md")
                                .to_string();
                            let pg = ix.page(path);
                            let role = pg
                                .and_then(|p| p.yaml.get("papel"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let color = pg
                                .and_then(|p| p.yaml.get("cor"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let retrato = pg
                                .map(|p| {
                                    link_text(p.yaml.get("retrato").unwrap_or(&Json::Null))
                                })
                                .unwrap_or_default();
                            rows.push(CharRow {
                                path: path.clone(),
                                name,
                                role,
                                color,
                                retrato,
                            });
                        }
                    }
                }
                (b.title, chars, rows)
            }
            None => (book::title_from_name(&book_path), Vec::new(), Vec::new()),
        };

        // Keep a valid selection and load its sheet. While the model note is
        // open we leave the character sheet alone and reload it when back.
        let model_open = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cast.model_open && w.cast.model.is_some());
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cast.model_open && w.cast.model.is_none())
        {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cast.model_open = false;
            }
        }
        let current = st
            .literature
            .workspace
            .as_ref()
            .and_then(|w| w.cast.selected.clone().filter(|s| chars.contains(s)));
        if model_open {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cast.selected = current;
            }
        } else {
            let wanted = current.or_else(|| chars.first().cloned());
            let open_path = st
                .literature
                .workspace
                .as_ref()
                .and_then(|w| w.cast.sheet.as_ref().map(|s| s.path.clone()));
            if let Some(want) = wanted.as_deref() {
                if open_path.as_deref() != Some(want) {
                    self.letter_cast_select(st, want);
                } else if let Some(ws) = st.literature.workspace.as_mut() {
                    ws.cast.selected = Some(want.to_string());
                    ws.cast.model_open = false;
                }
            } else if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cast.selected = None;
                ws.cast.sheet = None;
                ws.cast.model_open = false;
                ws.cast.dirty = false;
            }
        }
        let current = st
            .literature
            .workspace
            .as_ref()
            .and_then(|w| w.cast.selected.clone())
            .filter(|s| chars.contains(s));

        // Debounced save: the most recent edit must be 600 ms old.
        let latest_edit = st
            .literature
            .workspace
            .as_ref()
            .and_then(|w| {
                let a = w.cast.sheet.as_ref().and_then(|e| e.edited);
                let b = w.cast.model.as_ref().and_then(|e| e.edited);
                match (a, b) {
                    (Some(x), Some(y)) => Some(if x > y { x } else { y }),
                    (Some(x), None) => Some(x),
                    (None, Some(y)) => Some(y),
                    _ => None,
                }
            });
        let due = latest_edit.is_some_and(|t| t.elapsed() >= Duration::from_millis(600))
            && st
                .literature
                .workspace
                .as_ref()
                .is_some_and(|w| w.cast.dirty);
        if due {
            let _ = self.letter_save_cast(st);
        }
        let dirty = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cast.dirty);
        if dirty {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }

        let mut confirm_apply = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cast.confirm_apply);
        let mut new_character = false;
        let mut select: Option<String> = None;
        let mut changed_char = false;
        let mut changed_model = false;
        let mut open_model = false;
        let mut back_from_model = false;
        let mut apply_now = false;

        // ── header of the tool ──────────────────────────────────────────────
        let header_w = ui.available_width();
        let compact_header = header_w < 860.0;
        let count_text = format!(
            "{} · {} {}",
            book_title,
            rows.len(),
            if rows.len() == 1 {
                "personagem"
            } else {
                "personagens"
            }
        );
        if compact_header {
            cast_title_block(ui, p, &count_text, header_w);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                if cast_model_button(ui, p, model_open) && !model_open {
                    open_model = true;
                }
                if !rows.is_empty() && cast_apply_button(ui, p) {
                    confirm_apply = true;
                }
                if cast_new_button(ui, p, rows.is_empty()) {
                    new_character = true;
                }
            });
        } else {
            ui.horizontal(|ui| {
                let title_w = (header_w - 380.0).max(160.0);
                cast_title_block(ui, p, &count_text, title_w);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if cast_new_button(ui, p, rows.is_empty()) {
                        new_character = true;
                    }
                    if !rows.is_empty() && cast_apply_button(ui, p) {
                        confirm_apply = true;
                    }
                    if cast_model_button(ui, p, model_open) && !model_open {
                        open_model = true;
                    }
                });
            });
        }
        ui.add_space(8.0);

        if confirm_apply && !rows.is_empty() {
            let n = rows.len();
            egui::Frame::new()
                .fill(p.accent_soft)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!(
                            "Aplicar o modelo às {} {}?",
                            n,
                            if n == 1 { "ficha" } else { "fichas" }
                        ))
                        .font(kit::medium(13.0))
                        .color(p.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!(
                            "{n} {} recebe{} as propriedades, listas e seções do modelo que faltam. Nada do que já está escrito é apagado ou mudado.",
                            if n == 1 { "ficha" } else { "fichas" },
                            if n == 1 { "" } else { "m" }
                        ))
                        .size(11.5)
                        .color(p.muted),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if kit::primary(ui, "Aplicar", p).clicked() {
                            apply_now = true;
                            confirm_apply = false;
                        }
                        if kit::quiet(ui, None, "cancelar", p).clicked() {
                            confirm_apply = false;
                        }
                    });
                });
            ui.add_space(8.0);
        }

        let avail_h = (ui.available_height() - 2.0).max(160.0);

        // ── content ─────────────────────────────────────────────────────────
        // The UI borrows state fields directly; all side effects on `App` are
        // deferred to the flags above and handled after the panels are drawn.
        {
            let vault = self.vault.as_ref();
            let caches = &mut self.caches;
            let Some(workspace) = st.literature.workspace.as_mut() else {
                return;
            };
            let CastState {
                query,
                sheet,
                model,
                model_open: model_open_state,
                show_all_attrs,
                bond_for,
                add,
                new_section,
                new_list,
                confirm_apply: confirm_state,
                reveal_selected,
                ..
            } = &mut workspace.cast;
            *confirm_state = confirm_apply;
            let is_model = *model_open_state && model.is_some();

            if is_model {
                if let Some(model_edit) = model.as_mut() {
                    let model_path = model_edit.path.clone();
                    let model_top = ui.cursor().top();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if kit::quiet(ui, Some(icons::ARROW_LEFT), "voltar ao elenco", p).clicked()
                        {
                            back_from_model = true;
                        }
                        ui.label(RichText::new("·").size(12.0).color(p.faint));
                        ui.label(
                            RichText::new("Modelo de ficha")
                                .font(kit::serif(22.0))
                                .color(p.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            style::save_state(ui, dirty, p);
                        });
                    });
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "As fichas novas copiam as propriedades, as listas e as seções deste modelo. · {model_path}"
                            ))
                            .size(11.0)
                            .color(p.faint),
                        )
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    kit::hairline(ui, p);
                    ui.add_space(10.0);
                    let scroll_h = (avail_h - (ui.cursor().top() - model_top)).max(80.0);
                    let avail_w = ui.available_width();
                    let col_w = (avail_w - 32.0).min(840.0).max(200.0);
                    let side = ((avail_w - col_w) * 0.5).max(0.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(side);
                        ui.allocate_ui_with_layout(
                            vec2(col_w, scroll_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(col_w);
                                ui.set_min_height(scroll_h);
                                egui::ScrollArea::vertical()
                                    .id_salt(("letter-cast-model", &model_path))
                                    .auto_shrink([false, false])
                                    .max_height(scroll_h)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        let content_w = ui.available_width();
                                        let two = content_w >= 430.0;

                                        let mut keys: Vec<String> = Vec::new();
                                        for (k, _) in MAIN_ATTRS {
                                            if model_edit.sheet.fm.contains_key(k) {
                                                keys.push(k.to_string());
                                            }
                                        }
                                        for k in model_edit.sheet.attr_keys() {
                                            if !keys.contains(&k) {
                                                keys.push(k);
                                            }
                                        }

                                        style::section_head(ui, "atributos do modelo", "", p);
                                        ui.add_space(8.0);
                                        if keys.is_empty() {
                                            ui.label(
                                                RichText::new(
                                                    "O modelo ainda não tem atributos próprios.",
                                                )
                                                .size(11.5)
                                                .color(p.faint),
                                            );
                                        }
                                        let mut i = 0;
                                        while i < keys.len() {
                                            let k = keys[i].clone();
                                            let label = attr_title(&k);
                                            if two && i + 1 < keys.len() {
                                                let k2 = keys[i + 1].clone();
                                                let label2 = attr_title(&k2);
                                                let sheet_ref = &mut model_edit.sheet;
                                                ui.columns(2, |cols| {
                                                    changed_model |= attr_field_ui(
                                                        &mut cols[0],
                                                        sheet_ref,
                                                        &k,
                                                        &label,
                                                        &model_path,
                                                        p,
                                                    );
                                                    changed_model |= attr_field_ui(
                                                        &mut cols[1],
                                                        sheet_ref,
                                                        &k2,
                                                        &label2,
                                                        &model_path,
                                                        p,
                                                    );
                                                });
                                                i += 2;
                                            } else {
                                                changed_model |= attr_field_ui(
                                                    ui,
                                                    &mut model_edit.sheet,
                                                    &k,
                                                    &label,
                                                    &model_path,
                                                    p,
                                                );
                                                i += 1;
                                            }
                                            if i < keys.len() {
                                                ui.add_space(10.0);
                                            }
                                        }

                                        ui.add_space(18.0);
                                        changed_model |= relations_section(
                                            ui,
                                            p,
                                            &mut model_edit.sheet,
                                            &model_path,
                                            bond_for,
                                            add,
                                            new_list,
                                            &rows,
                                            false,
                                        );
                                        ui.add_space(18.0);
                                        changed_model |= sections_section(
                                            ui,
                                            p,
                                            &mut model_edit.sheet,
                                            &model_path,
                                            new_section,
                                        );
                                        ui.add_space(18.0);
                                        style::hints(
                                            ui,
                                            &[(
                                                "modelo",
                                                "as fichas novas copiam estes campos, listas e seções",
                                            )],
                                            p,
                                        );
                                        ui.add_space(28.0);
                                    });
                            },
                        );
                    });
                }
            } else {
                let full_w = ui.available_width();
                let side_w = (full_w * 0.34)
                    .clamp(190.0, 270.0)
                    .min((full_w - 240.0).max(160.0));
                let gap = 20.0;
                let detail_w = (full_w - side_w - gap).max(140.0);

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    // ── list column ─────────────────────────────────────────
                    ui.allocate_ui_with_layout(
                        vec2(side_w, avail_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(side_w);
                            ui.set_min_height(avail_h);
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.horizontal(|ui| {
                                let _ = kit::eyebrow(ui, "personagens", p);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(rows.len().to_string())
                                                .size(11.0)
                                                .color(p.faint),
                                        );
                                    },
                                );
                            });
                            ui.add_space(2.0);
                            let search = kit::search_field(ui, query, "Buscar personagem", p);
                            let reset_scroll = search.changed();
                            ui.add_space(8.0);
                            let list_h = (avail_h - 62.0).max(80.0);
                            let mut list = egui::ScrollArea::vertical()
                                .id_salt("letter-cast-list-v2")
                                .auto_shrink([false, false])
                                .max_height(list_h);
                            if reset_scroll {
                                list = list.vertical_scroll_offset(0.0);
                            }
                            list.show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    if rows.is_empty() {
                                        ui.add_space(16.0);
                                        ui.label(
                                            RichText::new("Nenhum personagem ainda.")
                                                .size(12.0)
                                                .color(p.faint),
                                        );
                                        ui.add_space(6.0);
                                        if kit::quiet(ui, Some(icons::USER_PLUS), "criar o primeiro", p)
                                            .clicked()
                                        {
                                            new_character = true;
                                        }
                                        return;
                                    }
                                    let needle = query.trim().to_lowercase();
                                    let mut shown = 0usize;
                                    for row in &rows {
                                        if !needle.is_empty()
                                            && !format!("{} {}", row.name, row.role)
                                                .to_lowercase()
                                                .contains(&needle)
                                        {
                                            continue;
                                        }
                                        shown += 1;
                                        let selected =
                                            current.as_deref() == Some(row.path.as_str());
                                        let (rect, resp) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), 46.0),
                                            Sense::click(),
                                        );
                                        if selected && *reveal_selected {
                                            resp.scroll_to_me(None);
                                            *reveal_selected = false;
                                        }
                                        {
                                            let painter = ui.painter_at(rect);
                                            if selected {
                                                painter.rect_filled(rect, 6.0, p.accent_soft);
                                                painter.rect_filled(
                                                    egui::Rect::from_min_size(
                                                        pos2(rect.left() + 2.0, rect.top() + 9.0),
                                                        vec2(2.5, rect.height() - 18.0),
                                                    ),
                                                    1.0,
                                                    p.accent_strong,
                                                );
                                            } else if resp.hovered() {
                                                painter.rect_filled(rect, 6.0, p.bg_hover);
                                            }
                                        }
                                        let avatar_rect = egui::Rect::from_min_size(
                                            pos2(rect.left() + 12.0, rect.center().y - 14.0),
                                            vec2(28.0, 28.0),
                                        );
                                        paint_avatar_in(
                                            ui,
                                            avatar_rect,
                                            &row.name,
                                            style::hex_color(&row.color),
                                            &row.retrato,
                                            &row.path,
                                            p,
                                            vault,
                                            caches,
                                        );
                                        let text_x = rect.left() + 48.0;
                                        let text_w = (rect.right() - text_x - 10.0).max(24.0);
                                        let name_font = if selected {
                                            kit::medium(13.5)
                                        } else {
                                            egui::FontId::proportional(13.5)
                                        };
                                        {
                                            let painter = ui.painter_at(rect);
                                            if row.role.is_empty() {
                                                let g = crate::sc::enredo_ui::truncated(
                                                    ui,
                                                    &row.name,
                                                    name_font,
                                                    p.text,
                                                    text_w,
                                                );
                                                let y = rect.center().y - g.size().y / 2.0;
                                                painter.galley(pos2(text_x, y), g, p.text);
                                            } else {
                                                let g = crate::sc::enredo_ui::truncated(
                                                    ui,
                                                    &row.name,
                                                    name_font,
                                                    p.text,
                                                    text_w,
                                                );
                                                painter.galley(
                                                    pos2(text_x, rect.top() + 7.0),
                                                    g,
                                                    p.text,
                                                );
                                                let g = crate::sc::enredo_ui::truncated(
                                                    ui,
                                                    &row.role,
                                                    egui::FontId::proportional(11.0),
                                                    p.faint,
                                                    text_w,
                                                );
                                                painter.galley(
                                                    pos2(text_x, rect.top() + 25.0),
                                                    g,
                                                    p.faint,
                                                );
                                            }
                                        }
                                        if resp.hovered() {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if resp.clicked() && !selected {
                                            select = Some(row.path.clone());
                                        }
                                    }
                                    if shown == 0 {
                                        ui.add_space(18.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new("Ninguém com esse nome.")
                                                    .size(12.0)
                                                    .color(p.faint),
                                            );
                                            if kit::quiet(ui, None, "limpar busca", p).clicked() {
                                                query.clear();
                                            }
                                        });
                                    }
                                });
                        },
                    );

                    let r = ui.available_rect_before_wrap();
                    ui.painter().vline(
                        r.left() + gap * 0.5,
                        r.y_range(),
                        Stroke::new(1.0_f32, p.border),
                    );
                    ui.add_space(gap);

                    // ── detail column ───────────────────────────────────────
                    ui.allocate_ui_with_layout(
                        vec2(detail_w, avail_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(detail_w);
                            ui.set_min_height(avail_h);
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let detail_top = ui.cursor().top();
                            if let Some(edit) = sheet.as_mut() {
                                let source = edit.path.clone();
                                let display_name = {
                                    let n = edit.sheet.str("nome_completo");
                                    if n.trim().is_empty() {
                                        edit.name.clone()
                                    } else {
                                        n
                                    }
                                };
                                let role = edit.sheet.str("papel");
                                let color = style::hex_color(&edit.sheet.str("cor"));
                                let portrait =
                                    link_text(edit.sheet.fm.get("retrato").unwrap_or(&Json::Null));

                                // character header
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    if portrait.trim().is_empty() {
                                        style::avatar(ui, &display_name, color, 64.0, p);
                                    } else {
                                        let (rect, _) = ui.allocate_exact_size(
                                            vec2(64.0, 64.0),
                                            Sense::hover(),
                                        );
                                        paint_avatar_in(
                                            ui,
                                            rect,
                                            &display_name,
                                            color,
                                            &portrait,
                                            &source,
                                            p,
                                            vault,
                                            caches,
                                        );
                                    }
                                    let show_save = detail_w > 360.0;
                                    let reserve = if show_save { 78.0 } else { 0.0 };
                                    let head_w = (ui.available_width() - reserve).max(70.0);
                                    ui.allocate_ui_with_layout(
                                        vec2(head_w, 64.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_width(head_w);
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&display_name)
                                                        .font(kit::serif(25.0))
                                                        .color(p.text),
                                                )
                                                .truncate(),
                                            );
                                            if !role.trim().is_empty() {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(role.trim())
                                                            .size(12.5)
                                                            .color(p.muted),
                                                    )
                                                    .truncate(),
                                                );
                                            }
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&edit.path)
                                                        .size(10.5)
                                                        .color(p.faint),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );
                                    if show_save {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                style::save_state(ui, dirty, p);
                                            },
                                        );
                                    }
                                });
                                ui.add_space(8.0);
                                kit::hairline(ui, p);
                                ui.add_space(10.0);
                                let used = ui.cursor().top() - detail_top;
                                let scroll_h = (avail_h - used).max(80.0);
                                egui::ScrollArea::vertical()
                                    .id_salt(("letter-cast-sheet", &edit.path))
                                    .auto_shrink([false, false])
                                    .max_height(scroll_h)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        let content_w = ui.available_width();
                                        let two = content_w >= 430.0;

                                        style::section_head(ui, "campos principais", "", p);
                                        ui.add_space(8.0);
                                        changed_char |= form_pair(
                                            ui,
                                            two,
                                            &mut edit.sheet,
                                            &source,
                                            p,
                                            ("nome_completo", "Nome completo"),
                                            ("papel", "Papel"),
                                        );
                                        ui.add_space(10.0);
                                        changed_char |= form_pair(
                                            ui,
                                            two,
                                            &mut edit.sheet,
                                            &source,
                                            p,
                                            ("idade", "Idade"),
                                            ("genero", "Gênero"),
                                        );
                                        ui.add_space(10.0);
                                        if two {
                                            let sheet_ref = &mut edit.sheet;
                                            ui.columns(2, |cols| {
                                                changed_char |= attr_field_ui(
                                                    &mut cols[0],
                                                    sheet_ref,
                                                    "filiacao",
                                                    "Clã / filiação",
                                                    &source,
                                                    p,
                                                );
                                                changed_char |= color_field_ui(
                                                    &mut cols[1],
                                                    sheet_ref,
                                                    &source,
                                                    p,
                                                );
                                            });
                                        } else {
                                            changed_char |= attr_field_ui(
                                                ui,
                                                &mut edit.sheet,
                                                "filiacao",
                                                "Clã / filiação",
                                                &source,
                                                p,
                                            );
                                            ui.add_space(10.0);
                                            changed_char |=
                                                color_field_ui(ui, &mut edit.sheet, &source, p);
                                        }
                                        ui.add_space(10.0);
                                        changed_char |= attr_field_ui(
                                            ui,
                                            &mut edit.sheet,
                                            "frase",
                                            "Frase marcante",
                                            &source,
                                            p,
                                        );
                                        ui.add_space(10.0);
                                        changed_char |= portrait_field_ui(
                                            ui,
                                            &mut edit.sheet,
                                            &display_name,
                                            &source,
                                            &source,
                                            p,
                                            vault,
                                            caches,
                                        );

                                        let other: Vec<String> = edit
                                            .sheet
                                            .attr_keys()
                                            .into_iter()
                                            .filter(|k| {
                                                !MAIN_ATTRS
                                                    .iter()
                                                    .any(|entry| entry.0 == k.as_str())
                                            })
                                            .collect();
                                        if !other.is_empty() {
                                            ui.add_space(16.0);
                                            if other_attrs_head(
                                                ui,
                                                other.len(),
                                                *show_all_attrs,
                                                p,
                                            )
                                            .clicked()
                                            {
                                                *show_all_attrs = !*show_all_attrs;
                                            }
                                            if *show_all_attrs {
                                                ui.add_space(8.0);
                                                let mut i = 0;
                                                while i < other.len() {
                                                    let k = other[i].clone();
                                                    let label = attr_title(&k);
                                                    if two && i + 1 < other.len() {
                                                        let k2 = other[i + 1].clone();
                                                        let label2 = attr_title(&k2);
                                                        let sheet_ref = &mut edit.sheet;
                                                        ui.columns(2, |cols| {
                                                            changed_char |= attr_field_ui(
                                                                &mut cols[0],
                                                                sheet_ref,
                                                                &k,
                                                                &label,
                                                                &source,
                                                                p,
                                                            );
                                                            changed_char |= attr_field_ui(
                                                                &mut cols[1],
                                                                sheet_ref,
                                                                &k2,
                                                                &label2,
                                                                &source,
                                                                p,
                                                            );
                                                        });
                                                        i += 2;
                                                    } else {
                                                        changed_char |= attr_field_ui(
                                                            ui,
                                                            &mut edit.sheet,
                                                            &k,
                                                            &label,
                                                            &source,
                                                            p,
                                                        );
                                                        i += 1;
                                                    }
                                                    if i < other.len() {
                                                        ui.add_space(10.0);
                                                    }
                                                }
                                            }
                                        }

                                        ui.add_space(18.0);
                                        changed_char |= relations_section(
                                            ui,
                                            p,
                                            &mut edit.sheet,
                                            &source,
                                            bond_for,
                                            add,
                                            new_list,
                                            &rows,
                                            true,
                                        );
                                        ui.add_space(18.0);
                                        changed_char |= sections_section(
                                            ui,
                                            p,
                                            &mut edit.sheet,
                                            &source,
                                            new_section,
                                        );
                                        ui.add_space(18.0);
                                        style::hints(
                                            ui,
                                            &[
                                                ("clique", "numa relação para anotar"),
                                                ("esc", "volta à estante"),
                                            ],
                                            p,
                                        );
                                        ui.add_space(28.0);
                                    });
                            } else {
                                style::empty_state(
                                    ui,
                                    icons::USERS,
                                    if rows.is_empty() {
                                        "Nenhum personagem ainda"
                                    } else {
                                        "Selecione um personagem"
                                    },
                                    if rows.is_empty() {
                                        "Crie a primeira ficha; ela copia o modelo do livro."
                                    } else {
                                        "Escolha uma ficha na lista ao lado."
                                    },
                                    p,
                                    |ui| {
                                        if rows.is_empty()
                                            && kit::primary_icon(
                                                ui,
                                                icons::USER_PLUS,
                                                "Criar personagem",
                                                p,
                                            )
                                            .clicked()
                                        {
                                            new_character = true;
                                        }
                                    },
                                );
                            }
                        },
                    );
                });
            }
        }

        if changed_char {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cast.dirty = true;
                if let Some(edit) = ws.cast.sheet.as_mut() {
                    edit.edited = Some(Instant::now());
                }
            }
        }
        if changed_model {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cast.dirty = true;
                if let Some(edit) = ws.cast.model.as_mut() {
                    edit.edited = Some(Instant::now());
                }
            }
        }
        if changed_char || changed_model {
            ui.ctx().request_repaint_after(Duration::from_millis(350));
        }
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.cast.confirm_apply = confirm_apply;
        }
        if let Some(path) = select {
            self.letter_cast_select(st, &path);
        }
        if back_from_model {
            if self.letter_save_cast(st) {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    ws.cast.model_open = false;
                    ws.cast.bond_for = None;
                    ws.cast.add.clear();
                    ws.cast.new_section.clear();
                    ws.cast.new_list.clear();
                }
                if let Some(sel) = current {
                    self.letter_cast_select(st, &sel);
                }
            }
        }
        if open_model {
            if self.letter_save_cast(st) {
                self.letter_cast_open_model(st, &book_path);
            }
        }
        if apply_now {
            let selected_now = st
                .literature
                .workspace
                .as_ref()
                .and_then(|w| w.cast.sheet.as_ref().map(|s| s.path.clone()));
            self.letter_cast_apply_model(st, &book_path, &chars, selected_now);
        }
        if new_character {
            st.literature.dialog = Some(super::Dialog::NewCharacter(
                super::NewCharacterForm::new(&book_path),
            ));
        }
    }
}

// ── small pieces ────────────────────────────────────────────────────────────

fn note_link(s: &str) -> String {
    link_text(&Json::String(s.to_string()))
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

fn attr_title(key: &str) -> String {
    match key {
        "cor" => "Cor".into(),
        "retrato" => "Retrato".into(),
        _ => {
            if let Some(found) = MAIN_ATTRS.iter().find(|entry| entry.0 == key) {
                found.1.to_string()
            } else {
                capitalize(&attr_label(key))
            }
        }
    }
}

fn relation_icon(key: &str) -> &'static str {
    match key {
        "aliados" => icons::SHIELD,
        "inimigos" => icons::SWORDS,
        "familia" | "família" => icons::HOUSE,
        "amores" => icons::HEART,
        "rivais" => icons::FLAME,
        "mentores" => icons::GRADUATION_CAP,
        _ => icons::USERS,
    }
}

fn section_glyph(title: &str) -> &'static str {
    match section_icon(title) {
        "scan-face" => icons::SCAN_FACE,
        "heart" => icons::HEART,
        "route" => icons::ROUTE,
        "sticky-note" => icons::STICKY_NOTE,
        "scroll" => icons::SCROLL,
        "sparkles" => icons::SPARKLES,
        "users" => icons::USERS,
        "lock" => icons::LOCK,
        "message-square-quote" => icons::MESSAGE_SQUARE_QUOTE,
        "target" => icons::TARGET,
        _ => icons::ALIGN_LEFT,
    }
}

/// Writes a field back keeping numbers as numbers and lists as lists, so the
/// YAML frontmatter does not silently change type on every keystroke.
fn set_attr(sheet: &mut Sheet, key: &str, text: &str) {
    let value = match sheet.fm.get(key) {
        Some(Json::Array(_)) => Json::Array(
            text.split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .map(|part| Json::String(part.to_string()))
                .collect(),
        ),
        Some(Json::Number(_)) => {
            let t = text.trim();
            if let Ok(i) = t.parse::<i64>() {
                Json::from(i)
            } else if let Ok(f) = t.parse::<f64>() {
                Json::from(f)
            } else {
                Json::String(text.to_string())
            }
        }
        _ => Json::String(text.to_string()),
    };
    sheet.fm.insert(key.to_string(), value);
}

fn cast_title_block(ui: &mut egui::Ui, p: Palette, subtitle: &str, width: f32) {
    ui.allocate_ui_with_layout(
        vec2(width, 44.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new("Elenco").font(kit::serif(24.0)).color(p.text));
            ui.add(
                egui::Label::new(RichText::new(subtitle).size(12.0).color(p.faint)).truncate(),
            );
        },
    );
}

fn cast_new_button(ui: &mut egui::Ui, p: Palette, empty: bool) -> bool {
    let r = if empty {
        kit::primary_icon(ui, icons::USER_PLUS, "Novo personagem", p)
    } else {
        kit::button(ui, Some(icons::USER_PLUS), "Novo personagem", p)
    };
    r.on_hover_text("Criar uma ficha nova a partir do modelo do livro")
        .clicked()
}

fn cast_apply_button(ui: &mut egui::Ui, p: Palette) -> bool {
    kit::button(ui, Some(icons::REFRESH_CW), "Aplicar às fichas", p)
        .on_hover_text(
            "Acrescenta às fichas do livro as propriedades, listas e seções do modelo que faltam, sem apagar nada",
        )
        .clicked()
}

fn cast_model_button(ui: &mut egui::Ui, p: Palette, open: bool) -> bool {
    let r = kit::button(ui, Some(icons::LAYOUT_TEMPLATE), "Modelo de ficha", p);
    let tip = if open {
        "Você está editando o modelo de ficha"
    } else {
        "As fichas novas copiam as propriedades, as listas e as seções deste modelo"
    };
    r.on_hover_text(tip).clicked()
}

fn flat_field(ui: &mut egui::Ui, text: &mut String, hint: &str, p: Palette) -> egui::Response {
    flat_field_id(ui, text, hint, p, None)
}

fn flat_field_id(
    ui: &mut egui::Ui,
    text: &mut String,
    hint: &str,
    p: Palette,
    id: Option<egui::Id>,
) -> egui::Response {
    let field_bg = if p.dark { p.code_bg } else { p.bg_secondary };
    let out = egui::Frame::new()
        .fill(field_bg)
        .corner_radius(7.0)
        .inner_margin(egui::Margin::symmetric(9, 6))
        .show(ui, |ui| {
            let mut te = egui::TextEdit::singleline(text)
                .frame(egui::Frame::NONE)
                .hint_text(RichText::new(hint).color(p.faint))
                .desired_width(f32::INFINITY);
            if let Some(id) = id {
                te = te.id(id);
            }
            ui.add(te)
        });
    let rect = out.response.rect;
    let resp = out.inner;
    let border = if resp.has_focus() {
        p.accent_strong
    } else {
        p.border_strong
    };
    ui.painter().rect_stroke(
        rect,
        7.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    resp
}

fn multiline_field(
    ui: &mut egui::Ui,
    text: &mut String,
    rows: usize,
    p: Palette,
) -> egui::Response {
    let bg = if p.dark { p.code_bg } else { p.bg };
    let out = egui::Frame::new()
        .fill(bg)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(2, 2))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(text)
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows)
                    .margin(egui::Margin::symmetric(7, 6)),
            )
        });
    let rect = out.response.rect;
    let resp = out.inner;
    let border = if resp.has_focus() {
        p.accent_strong
    } else {
        p.border_strong
    };
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    resp
}

fn attr_field_ui(
    ui: &mut egui::Ui,
    sheet: &mut Sheet,
    key: &str,
    label: &str,
    salt: &str,
    p: Palette,
) -> bool {
    let mut changed = false;
    ui.push_id(("cast-attr-cell", salt, key), |ui| {
        ui.label(RichText::new(label).size(11.0).color(p.muted));
        let list = sheet.fm.get(key).is_some_and(Json::is_array);
        let id = ui.make_persistent_id("field");
        let focused = list && ui.memory(|m| m.has_focus(id));
        let mut text = if focused {
            ui.data(|d| d.get_temp::<String>(id))
                .unwrap_or_else(|| sheet.str(key))
        } else {
            sheet.str(key)
        };
        let r = flat_field_id(ui, &mut text, "—", p, if list { Some(id) } else { None });
        if r.changed() {
            set_attr(sheet, key, &text);
            changed = true;
        }
        if list && r.has_focus() && (r.changed() || r.gained_focus()) {
            ui.data_mut(|d| d.insert_temp(id, text.clone()));
        } else if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(id));
        }
    });
    changed
}

fn color_field_ui(ui: &mut egui::Ui, sheet: &mut Sheet, salt: &str, p: Palette) -> bool {
    let mut changed = false;
    ui.push_id(("cast-color", salt), |ui| {
        ui.label(RichText::new("Cor").size(11.0).color(p.muted));
        let mut hex = sheet.str("cor");
        let current = style::hex_color(&hex);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mut c = current.unwrap_or(p.bg_active);
            let picker = ui
                .allocate_ui_with_layout(
                    vec2(26.0, 30.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| ui.color_edit_button_srgba(&mut c),
                )
                .inner;
            if picker.on_hover_text("Escolher cor").changed() {
                let v = format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
                sheet.fm.insert("cor".into(), Json::String(v.clone()));
                hex = v;
                changed = true;
            }
            let w = ui.available_width().max(60.0);
            let r = ui
                .allocate_ui_with_layout(
                    vec2(w, 30.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| flat_field(ui, &mut hex, "#rrggbb", p),
                )
                .inner;
            if r.changed() {
                sheet.fm.insert("cor".into(), Json::String(hex.clone()));
                changed = true;
            }
        });
    });
    changed
}

fn portrait_field_ui(
    ui: &mut egui::Ui,
    sheet: &mut Sheet,
    name: &str,
    source: &str,
    salt: &str,
    p: Palette,
    vault: Option<&Vault>,
    caches: &mut Caches,
) -> bool {
    let mut changed = false;
    ui.push_id(("cast-portrait", salt), |ui| {
        ui.label(RichText::new("Retrato").size(11.0).color(p.muted));
        let mut link = link_text(sheet.fm.get("retrato").unwrap_or(&Json::Null));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let side = 38.0;
            let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
            paint_avatar_in(
                ui,
                rect,
                name,
                style::hex_color(&sheet.str("cor")),
                &link,
                source,
                p,
                vault,
                caches,
            );
            let has_link = !link.trim().is_empty();
            let reserve = if has_link { 36.0 } else { 0.0 };
            let w = (ui.available_width() - reserve).max(80.0);
            let r = ui
                .allocate_ui_with_layout(
                    vec2(w, 30.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| flat_field(ui, &mut link, "Personagens/Ana.png ou [[Artes/Ana.png]]", p),
                )
                .inner;
            if r.changed() {
                sheet.fm.insert("retrato".into(), Json::String(link.clone()));
                changed = true;
            }
            if has_link
                && kit::icon_button_sized(ui, icons::X, "Remover retrato", false, p, 28.0, 12.0)
                    .clicked()
            {
                sheet.fm.insert("retrato".into(), Json::String(String::new()));
                changed = true;
            }
        });
    });
    changed
}

fn form_pair(
    ui: &mut egui::Ui,
    two: bool,
    sheet: &mut Sheet,
    salt: &str,
    p: Palette,
    a: (&str, &str),
    b: (&str, &str),
) -> bool {
    let mut changed = false;
    if two {
        ui.columns(2, |cols| {
            changed |= attr_field_ui(&mut cols[0], sheet, a.0, a.1, salt, p);
            changed |= attr_field_ui(&mut cols[1], sheet, b.0, b.1, salt, p);
        });
    } else {
        changed |= attr_field_ui(ui, sheet, a.0, a.1, salt, p);
        ui.add_space(10.0);
        changed |= attr_field_ui(ui, sheet, b.0, b.1, salt, p);
    }
    changed
}

fn other_attrs_head(ui: &mut egui::Ui, count: usize, open: bool, p: Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let painter = ui.painter_at(rect);
    if resp.hovered() {
        painter.rect_filled(rect, 4.0, p.bg_hover);
    }
    let cy = rect.center().y;
    painter.text(
        pos2(rect.left() + 8.0, cy),
        egui::Align2::CENTER_CENTER,
        if open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        },
        kit::icon_font(12.0),
        p.muted,
    );
    let job = egui::text::LayoutJob::single_section(
        "OUTROS ATRIBUTOS".into(),
        egui::TextFormat {
            font_id: kit::medium(kit::EYEBROW),
            color: p.muted,
            extra_letter_spacing: kit::EYEBROW_TRACK,
            ..Default::default()
        },
    );
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let gw = g.size().x;
    let gh = g.size().y;
    let x = rect.left() + 26.0;
    painter.galley(pos2(x, cy - gh / 2.0), g, p.muted);
    painter.text(
        pos2(x + gw + 8.0, cy),
        egui::Align2::LEFT_CENTER,
        count.to_string(),
        egui::FontId::proportional(11.0),
        p.faint,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn paint_initials_avatar(
    ui: &egui::Ui,
    rect: egui::Rect,
    name: &str,
    color: Option<Color32>,
    p: Palette,
) {
    let side = rect.width().min(rect.height());
    let bg = color.unwrap_or(p.bg_active);
    ui.painter().circle_filled(rect.center(), side / 2.0, bg);
    let fg = if color.is_some() {
        style::paper()
    } else {
        p.muted
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        techne_core::scriptorium::sheet::initials(name),
        kit::medium((side * 0.36).max(9.0)),
        fg,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_avatar_in(
    ui: &egui::Ui,
    rect: egui::Rect,
    name: &str,
    color: Option<Color32>,
    portrait: &str,
    source: &str,
    p: Palette,
    vault: Option<&Vault>,
    caches: &mut Caches,
) {
    let target = note_link(portrait);
    let tex = if target.is_empty() {
        None
    } else {
        vault.and_then(|v| host::image(ui.ctx(), v, caches, &target, source))
    };
    if let Some((id, sz)) = tex {
        let side = rect.width().min(rect.height());
        let k = (side / sz.x.max(1.0)).max(side / sz.y.max(1.0));
        let uv = egui::Rect::from_center_size(
            pos2(0.5, 0.5),
            vec2(side / (sz.x * k), side / (sz.y * k)),
        );
        ui.painter().add(
            egui::epaint::RectShape::filled(rect, side / 2.0, Color32::WHITE)
                .with_texture(id, uv),
        );
        ui.painter().circle_stroke(
            rect.center(),
            (side / 2.0 - 0.5).max(0.0),
            Stroke::new(1.0_f32, p.border),
        );
    } else {
        paint_initials_avatar(ui, rect, name, color, p);
    }
}

#[allow(clippy::too_many_arguments)]
fn relations_section(
    ui: &mut egui::Ui,
    p: Palette,
    sheet: &mut Sheet,
    salt: &str,
    bond_for: &mut Option<String>,
    add: &mut HashMap<String, String>,
    new_list: &mut String,
    rows: &[CharRow],
    allow_bond: bool,
) -> bool {
    let mut changed = false;
    let lists = sheet.lists();
    let total_links: usize = lists.iter().map(|l| sheet.list(l).len()).sum();
    let detail = if total_links == 0 {
        String::new()
    } else {
        total_links.to_string()
    };
    style::section_head(ui, "relações", &detail, p);
    ui.add_space(8.0);
    let content_w = ui.available_width();
    if lists.is_empty() {
        ui.label(
            RichText::new("Nenhuma lista de relações ainda.")
                .size(11.5)
                .color(p.faint),
        );
    } else {
        let rel_two = content_w >= 560.0;
        let col_w = if rel_two {
            ((content_w - 14.0) / 2.0).max(140.0)
        } else {
            content_w
        };
        let mut i = 0;
        while i < lists.len() {
            let take = if rel_two && i + 1 < lists.len() {
                2
            } else {
                1
            };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                for j in i..i + take {
                    let list = lists[j].clone();
                    ui.allocate_ui_with_layout(
                        vec2(col_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            let buf = add.entry(list.clone()).or_default();
                            if relation_card(
                                ui,
                                p,
                                &list,
                                sheet,
                                bond_for,
                                buf,
                                rows,
                                allow_bond,
                            ) {
                                changed = true;
                            }
                        },
                    );
                }
            });
            ui.add_space(10.0);
            i += take;
        }
    }

    ui.add_space(2.0);
    ui.push_id(("cast-new-list", salt), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = (ui.available_width() - 36.0).max(80.0);
            let r = ui
                .allocate_ui_with_layout(
                    vec2(w, 30.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| flat_field(ui, new_list, "nova lista de relações (ex.: família)…", p),
                )
                .inner;
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui
                .allocate_ui_with_layout(
                    vec2(28.0, 30.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        kit::icon_button_sized(
                            ui,
                            icons::PLUS,
                            "Adicionar lista de relações",
                            false,
                            p,
                            28.0,
                            13.0,
                        )
                    },
                )
                .inner
                .clicked();
            if (enter || clicked) && !new_list.trim().is_empty() {
                let key = new_list.trim().to_lowercase();
                let mut lists = sheet.lists();
                if !key.is_empty() && !lists.contains(&key) && !sheet.reserved(&key) {
                    lists.push(key.clone());
                    sheet.set_lists(lists);
                    if !sheet.fm.contains_key(&key) {
                        sheet.fm.insert(key, Json::Array(vec![]));
                    }
                    changed = true;
                }
                new_list.clear();
            }
        });
    });
    changed
}

#[allow(clippy::too_many_arguments)]
fn relation_card(
    ui: &mut egui::Ui,
    p: Palette,
    list: &str,
    sheet: &mut Sheet,
    bond_for: &mut Option<String>,
    buf: &mut String,
    rows: &[CharRow],
    allow_bond: bool,
) -> bool {
    let mut changed = false;
    ui.push_id(("cast-rel", list), |ui| {
        let entries = sheet.list(list);
        let mut remove: Option<usize> = None;
        let mut toggle: Option<String> = None;
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.5;
                    ui.label(kit::icon(relation_icon(list), 12.5).color(p.faint));
                    ui.label(
                        RichText::new(capitalize(&attr_label(list)))
                            .font(kit::medium(12.5))
                            .color(p.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !entries.is_empty() {
                            ui.label(
                                RichText::new(entries.len().to_string())
                                    .size(10.5)
                                    .color(p.faint),
                            );
                        }
                    });
                });
                ui.add_space(4.0);
                if entries.is_empty() {
                    ui.label(RichText::new("ninguém ainda").size(11.5).color(p.faint));
                }
                for (i, item) in entries.iter().enumerate() {
                    let name = rel_name(item);
                    let expanded = allow_bond && bond_for.as_deref() == Some(name.as_str());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let color = rows
                            .iter()
                            .find(|r| r.name == name)
                            .and_then(|r| style::hex_color(&r.color));
                        style::avatar(ui, &name, color, 20.0, p);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if kit::icon_button_sized(
                                    ui,
                                    icons::X,
                                    "Remover relação",
                                    false,
                                    p,
                                    26.0,
                                    12.0,
                                )
                                .clicked()
                                {
                                    remove = Some(i);
                                }
                                if allow_bond
                                    && kit::icon_button_sized(
                                        ui,
                                        icons::MESSAGE_SQUARE_QUOTE,
                                        "Anotação sobre a relação",
                                        expanded,
                                        p,
                                        26.0,
                                        12.0,
                                    )
                                    .clicked()
                                {
                                    toggle = Some(name.clone());
                                }
                                let label_w = ui.available_width().max(30.0);
                                let resp = ui
                                    .allocate_ui_with_layout(
                                        vec2(label_w, 26.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            let font = if expanded {
                                                kit::medium(12.5)
                                            } else {
                                                egui::FontId::proportional(12.5)
                                            };
                                            let label = egui::Label::new(
                                                RichText::new(&name).font(font).color(p.text),
                                            )
                                            .truncate();
                                            if allow_bond {
                                                ui.add(label.sense(Sense::click()))
                                                    .on_hover_text(&name)
                                            } else {
                                                ui.add(label)
                                            }
                                        },
                                    )
                                    .inner;
                                if resp.clicked() && allow_bond {
                                    toggle = Some(name.clone());
                                }
                                if resp.hovered() && allow_bond {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                            },
                        );
                    });
                    if expanded {
                        ui.add_space(2.0);
                        let mut bond = sheet.bond(&name);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let w = ui.available_width().max(80.0);
                            let r = ui
                                .allocate_ui_with_layout(
                                    vec2(w, 30.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        flat_field(
                                            ui,
                                            &mut bond,
                                            &format!("anotação sobre {name}…"),
                                            p,
                                        )
                                    },
                                )
                                .inner;
                            if r.changed() {
                                sheet.set_bond(&name, &bond);
                                changed = true;
                            }
                        });
                        ui.add_space(2.0);
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let w = (ui.available_width() - 36.0).max(70.0);
                    let r = ui
                        .allocate_ui_with_layout(
                            vec2(w, 30.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| flat_field(ui, buf, "adicionar pessoa…", p),
                        )
                        .inner;
                    let enter =
                        r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let add_clicked = ui
                        .allocate_ui_with_layout(
                            vec2(28.0, 30.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                kit::icon_button_sized(
                                    ui,
                                    icons::PLUS,
                                    "Adicionar à lista",
                                    false,
                                    p,
                                    28.0,
                                    13.0,
                                )
                            },
                        )
                        .inner
                        .clicked();
                    if (add_clicked || enter) && !buf.trim().is_empty() {
                        let name = buf.trim().to_string();
                        let mut l = sheet.list(list);
                        l.push(json!(format!("[[{name}]]")));
                        sheet.fm.insert(list.to_string(), Json::Array(l));
                        buf.clear();
                        changed = true;
                    }
                });
            });
        if let Some(name) = toggle {
            let same = bond_for.as_deref() == Some(name.as_str());
            *bond_for = if same { None } else { Some(name) };
        }
        if let Some(i) = remove {
            let mut l = sheet.list(list);
            if i < l.len() {
                l.remove(i);
                sheet.fm.insert(list.to_string(), Json::Array(l));
                changed = true;
            }
        }
    });
    changed
}

fn sections_section(
    ui: &mut egui::Ui,
    p: Palette,
    sheet: &mut Sheet,
    salt: &str,
    new_section: &mut String,
) -> bool {
    let mut changed = false;
    let count = sheet
        .sections
        .iter()
        .filter(|(t, _)| !t.trim().is_empty())
        .count();
    let detail = if count == 0 {
        String::new()
    } else {
        count.to_string()
    };
    style::section_head(ui, "seções", &detail, p);
    ui.add_space(8.0);
    for (idx, (title, body)) in sheet.sections.iter_mut().enumerate() {
        if title.trim().is_empty() {
            continue;
        }
        let title = title.clone();
        ui.push_id(("cast-sec", salt, idx), |ui| {
            egui::Frame::new()
                .fill(p.bg_secondary)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(kit::icon(section_glyph(&title), 13.0).color(p.faint));
                        ui.label(
                            RichText::new(&title)
                                .font(kit::medium(13.0))
                                .color(p.text),
                        );
                    });
                    ui.add_space(6.0);
                    let rows = body.lines().count().clamp(3, 10);
                    let r = multiline_field(ui, body, rows, p);
                    if r.changed() {
                        changed = true;
                    }
                });
        });
        ui.add_space(10.0);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let w = (ui.available_width() - 36.0).max(80.0);
        let r = ui
            .allocate_ui_with_layout(
                vec2(w, 30.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| flat_field(ui, new_section, "nova seção…", p),
            )
            .inner;
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let clicked = ui
            .allocate_ui_with_layout(
                vec2(28.0, 30.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    kit::icon_button_sized(
                        ui,
                        icons::PLUS,
                        "Adicionar seção",
                        false,
                        p,
                        28.0,
                        13.0,
                    )
                },
            )
            .inner
            .clicked();
        if (enter || clicked) && !new_section.trim().is_empty() {
            let t = new_section.trim().to_string();
            if !sheet
                .sections
                .iter()
                .any(|(s, _)| s.eq_ignore_ascii_case(&t))
            {
                sheet.sections.push((t, String::new()));
                changed = true;
            }
            new_section.clear();
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_attr_preserva_numero_e_lista() {
        let mut s = Sheet::parse(
            "---\nscriptorium: personagem\nidade: 17\napelidos:\n  - Aninha\n  - Nana\n---\n\n## Notas\n\nx\n",
        );
        set_attr(&mut s, "idade", "18");
        assert_eq!(s.fm.get("idade"), Some(&json!(18)));
        set_attr(&mut s, "apelidos", "Aninha, Nana, An");
        assert_eq!(
            s.fm.get("apelidos"),
            Some(&json!(["Aninha", "Nana", "An"]))
        );
        set_attr(&mut s, "nome_completo", "Ana Clara");
        assert_eq!(s.str("nome_completo"), "Ana Clara");
        set_attr(&mut s, "cor", "#2f6b6b");
        assert_eq!(s.str("cor"), "#2f6b6b");
    }

    #[test]
    fn rotulos_e_icones_das_relacoes() {
        assert_eq!(attr_title("filiacao"), "Clã / filiação");
        assert_eq!(attr_title("cor"), "Cor");
        assert_eq!(attr_title("vortice"), "Vórtice");
        assert_eq!(relation_icon("aliados"), icons::SHIELD);
        assert_eq!(relation_icon("inimigos"), icons::SWORDS);
        assert_eq!(section_glyph("Aparência"), icons::SCAN_FACE);
    }
}
