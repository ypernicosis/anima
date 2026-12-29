//! Elenco (cast): the book's characters as a native list + sheet editor.
//! Reads `book::characters`, parses each sheet with `Sheet::parse` and writes
//! the edited sheet back to the same Markdown note.

use super::style;
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{self, vec2, RichText, Sense};
use serde_json::{json, Value as Json};
use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};
use techne_core::scriptorium::book;
use techne_core::scriptorium::sheet::{self, attr_label, rel_name, Sheet};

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
        }
    }
}

struct CharRow {
    path: String,
    name: String,
    role: String,
    color: String,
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
            ws.cast.sheet = Some(SheetEdit {
                path: path.to_string(),
                name,
                sheet: Sheet::parse(&text),
                mtime,
                edited: None,
            });
            ws.cast.dirty = false;
            ws.cast.bond_for = None;
            ws.cast.add.clear();
        }
    }

    pub(super) fn letter_save_cast(&mut self, st: &mut Studio) -> bool {
        let prepared = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return true;
            };
            if !ws.cast.dirty {
                return true;
            }
            ws.cast
                .sheet
                .as_ref()
                .map(|edit| (edit.path.clone(), edit.sheet.to_text()))
        };
        let Some((path, text)) = prepared else {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cast.dirty = false;
            }
            return true;
        };
        match self.letter_write(&path, &text) {
            Ok(()) => {
                let mtime = self
                    .vault
                    .as_ref()
                    .and_then(|v| std::fs::metadata(v.root.join(&path)).ok())
                    .and_then(|m| m.modified().ok());
                if let Some(ws) = st.literature.workspace.as_mut() {
                    ws.cast.dirty = false;
                    if let Some(edit) = ws.cast.sheet.as_mut() {
                        edit.mtime = mtime;
                    }
                }
                true
            }
            Err(e) => {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    if let Some(edit) = ws.cast.sheet.as_mut() {
                        edit.edited = Some(Instant::now());
                    }
                }
                st.toast = Some(e);
                false
            }
        }
    }

    pub(super) fn cast_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let Some(ws) = st.literature.workspace.as_ref() else {
            return;
        };
        let book = ws.book.clone();
        let (book_title, chars, rows) = match self.letter_book(&book) {
            Some((b, _)) => {
                let chars: Vec<String> = self
                    .vault
                    .as_ref()
                    .and_then(|v| {
                        let ix = v.index.read().ok()?;
                        Some(book::characters(&ix, &b))
                    })
                    .unwrap_or_default();
                let mut rows = Vec::new();
                if let Some(v) = self.vault.as_ref() {
                    if let Ok(ix) = v.index.read() {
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
                            rows.push(CharRow {
                                path: path.clone(),
                                name,
                                role,
                                color,
                            });
                        }
                    }
                }
                (b.title, chars, rows)
            }
            None => (book::title_from_name(&book), Vec::new(), Vec::new()),
        };

        // Keep a valid selection and load its sheet.
        let current = st
            .literature
            .workspace
            .as_ref()
            .and_then(|w| w.cast.selected.clone().filter(|s| chars.contains(s)));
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
            }
        } else if let Some(ws) = st.literature.workspace.as_mut() {
            ws.cast.selected = None;
            ws.cast.sheet = None;
            ws.cast.dirty = false;
        }
        let current = wanted;

        let due = st
            .literature
            .workspace
            .as_ref()
            .and_then(|w| w.cast.sheet.as_ref().map(|s| s.edited))
            .flatten()
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(600))
            && st
                .literature
                .workspace
                .as_ref()
                .is_some_and(|w| w.cast.dirty);
        if due {
            let _ = self.letter_save_cast(st);
        }
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cast.dirty)
        {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }

        let dirty = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.cast.dirty);
        let mut new_character = false;
        let mut select: Option<String> = None;
        let mut changed = false;

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("Elenco").font(kit::serif(24.0)).color(p.text));
                ui.label(
                    RichText::new(format!(
                        "{} · {} {}",
                        book_title,
                        rows.len(),
                        if rows.len() == 1 {
                            "personagem"
                        } else {
                            "personagens"
                        }
                    ))
                    .size(12.0)
                    .color(p.faint),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                style::save_state(ui, dirty, p);
                let r = if rows.is_empty() {
                    kit::primary_icon(ui, icons::USER_PLUS, "Novo personagem", p)
                } else {
                    kit::button(ui, Some(icons::USER_PLUS), "Novo personagem", p)
                };
                if r.clicked() {
                    new_character = true;
                }
            });
        });
        ui.add_space(8.0);

        let avail_h = ui.available_height().max(180.0);
        ui.horizontal_top(|ui| {
            // ── list ────────────────────────────────────────────────────────
            let side_w = 236.0f32.min(ui.available_width() * 0.34);
            ui.allocate_ui_with_layout(
                vec2(side_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(side_w);
                    let mut q2 = st
                        .literature
                        .workspace
                        .as_ref()
                        .map(|w| w.cast.query.clone())
                        .unwrap_or_default();
                    let r = kit::search_field(ui, &mut q2, "Buscar personagem", p);
                    if r.changed() {
                        if let Some(ws) = st.literature.workspace.as_mut() {
                            ws.cast.query = q2;
                        }
                    }
                    ui.add_space(6.0);
                    let needle = st
                        .literature
                        .workspace
                        .as_ref()
                        .map(|w| w.cast.query.trim().to_lowercase())
                        .unwrap_or_default();
                    egui::ScrollArea::vertical()
                        .id_salt("letter-cast-list")
                        .auto_shrink([false, false])
                        .max_height(avail_h - 52.0)
                        .show(ui, |ui| {
                            let mut shown = 0;
                            for row in &rows {
                                if !needle.is_empty()
                                    && !format!("{} {}", row.name, row.role)
                                        .to_lowercase()
                                        .contains(&needle)
                                {
                                    continue;
                                }
                                shown += 1;
                                let selected = current.as_deref() == Some(row.path.as_str());
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 40.0),
                                    Sense::click(),
                                );
                                if selected {
                                    ui.painter().rect_filled(rect, 4.0, p.bg_active);
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(
                                            rect.min,
                                            vec2(2.0, rect.height()),
                                        ),
                                        1.0,
                                        p.accent_strong,
                                    );
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(rect, 4.0, p.bg_hover);
                                }
                                let col = style::hex_color(&row.color);
                                let ar = egui::Rect::from_center_size(
                                    egui::pos2(rect.left() + 22.0, rect.center().y),
                                    vec2(26.0, 26.0),
                                );
                                ui.painter().circle_filled(
                                    ar.center(),
                                    ar.width() / 2.0,
                                    col.unwrap_or(p.bg_active),
                                );
                                ui.painter().text(
                                    ar.center(),
                                    egui::Align2::CENTER_CENTER,
                                    sheet::initials(&row.name),
                                    kit::medium(10.0),
                                    if col.is_some() {
                                        style::paper()
                                    } else {
                                        p.muted
                                    },
                                );
                                let ty = if row.role.is_empty() {
                                    rect.center().y
                                } else {
                                    rect.top() + 14.0
                                };
                                ui.painter().text(
                                    egui::pos2(rect.left() + 42.0, ty),
                                    egui::Align2::LEFT_CENTER,
                                    &row.name,
                                    if selected {
                                        kit::medium(13.5)
                                    } else {
                                        egui::FontId::proportional(13.5)
                                    },
                                    p.text,
                                );
                                if !row.role.is_empty() {
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 42.0, rect.top() + 28.0),
                                        egui::Align2::LEFT_CENTER,
                                        &row.role,
                                        egui::FontId::proportional(11.0),
                                        p.faint,
                                    );
                                }
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    select = Some(row.path.clone());
                                }
                            }
                            if shown == 0 {
                                ui.add_space(18.0);
                                ui.label(
                                    RichText::new(if rows.is_empty() {
                                        "Nenhum personagem ainda."
                                    } else {
                                        "Ninguém com esse nome."
                                    })
                                    .size(12.0)
                                    .color(p.faint),
                                );
                            }
                        });
                },
            );
            let r = ui.available_rect_before_wrap();
            ui.painter().vline(
                r.left() - 10.0,
                r.y_range(),
                egui::Stroke::new(1.0_f32, p.border),
            );
            ui.add_space(20.0);

            // ── detail / sheet editor ───────────────────────────────────────
            ui.vertical(|ui| {
                let has_sheet = st
                    .literature
                    .workspace
                    .as_ref()
                    .is_some_and(|w| w.cast.sheet.is_some());
                if !has_sheet {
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
                                && kit::primary_icon(ui, icons::USER_PLUS, "Criar personagem", p)
                                    .clicked()
                            {
                                new_character = true;
                            }
                        },
                    );
                    return;
                }
                if let Some(ws) = st.literature.workspace.as_mut() {
                    let CastState {
                        sheet,
                        show_all_attrs,
                        bond_for,
                        add,
                        new_section,
                        ..
                    } = &mut ws.cast;
                    if let Some(edit) = sheet.as_mut() {
                        let color = style::hex_color(&edit.sheet.str("cor"));
                        ui.horizontal(|ui| {
                            style::avatar(ui, &edit.name, color, 46.0, p);
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(
                                    RichText::new(&edit.name)
                                        .font(kit::serif(24.0))
                                        .color(p.text),
                                );
                                let role = edit.sheet.str("papel");
                                if !role.is_empty() {
                                    ui.label(RichText::new(role).size(12.0).color(p.muted));
                                }
                                ui.label(RichText::new(&edit.path).size(10.5).color(p.faint));
                            });
                        });
                        ui.add_space(10.0);
                        egui::ScrollArea::vertical()
                            .id_salt(("letter-cast-sheet", &edit.path))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                style::section_head(ui, "campos principais", "", p);
                                ui.add_space(6.0);
                                for (key, label) in MAIN_ATTRS {
                                    if attr_field(ui, &mut edit.sheet, key, label, p) {
                                        changed = true;
                                    }
                                }
                                let keys = edit.sheet.attr_keys();
                                let other: Vec<String> = keys
                                    .iter()
                                    .filter(|k| !MAIN_ATTRS.iter().any(|(m, _)| m == k))
                                    .cloned()
                                    .collect();
                                if !other.is_empty() {
                                    ui.add_space(4.0);
                                    let label = format!(
                                        "{} {} outros atributos",
                                        if *show_all_attrs {
                                            icons::CHEVRON_DOWN
                                        } else {
                                            icons::CHEVRON_RIGHT
                                        },
                                        other.len()
                                    );
                                    if kit::quiet(ui, None, &label, p).clicked() {
                                        *show_all_attrs = !*show_all_attrs;
                                    }
                                    if *show_all_attrs {
                                        ui.add_space(4.0);
                                        for key in &other {
                                            let label = attr_label(key);
                                            if attr_field(ui, &mut edit.sheet, key, &label, p) {
                                                changed = true;
                                            }
                                        }
                                    }
                                }

                                ui.add_space(14.0);
                                style::section_head(ui, "relações", "", p);
                                ui.add_space(6.0);
                                let lists = edit.sheet.lists();
                                for list in &lists {
                                    ui.label(
                                        RichText::new(list).font(kit::medium(12.5)).color(p.text),
                                    );
                                    let items = edit.sheet.list(list);
                                    if items.is_empty() {
                                        ui.label(
                                            RichText::new("ninguém ainda")
                                                .size(11.0)
                                                .color(p.faint),
                                        );
                                    }
                                    let mut remove: Option<usize> = None;
                                    for (i, item) in items.iter().enumerate() {
                                        let name = rel_name(item);
                                        let selected = bond_for.as_deref() == Some(name.as_str());
                                        ui.horizontal(|ui| {
                                            ui.label(kit::icon(icons::DOT, 10.0).color(p.faint));
                                            if kit::quiet(ui, None, &name, p).clicked() {
                                                *bond_for = if selected {
                                                    None
                                                } else {
                                                    Some(name.clone())
                                                };
                                            }
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if kit::icon_button_sized(
                                                        ui,
                                                        icons::X,
                                                        "Remover relação",
                                                        false,
                                                        p,
                                                        24.0,
                                                        11.0,
                                                    )
                                                    .clicked()
                                                    {
                                                        remove = Some(i);
                                                    }
                                                },
                                            );
                                        });
                                        if selected {
                                            let mut bond = edit.sheet.bond(&name);
                                            let r = ui.add(
                                                egui::TextEdit::singleline(&mut bond)
                                                    .hint_text(
                                                        RichText::new(format!(
                                                            "anotação sobre {name}…"
                                                        ))
                                                        .size(11.5)
                                                        .color(p.faint),
                                                    )
                                                    .desired_width(f32::INFINITY)
                                                    .margin(egui::Margin::symmetric(7, 5)),
                                            );
                                            if r.changed() {
                                                edit.sheet.set_bond(&name, &bond);
                                                changed = true;
                                            }
                                        }
                                    }
                                    if let Some(i) = remove {
                                        let mut l = edit.sheet.list(list);
                                        if i < l.len() {
                                            l.remove(i);
                                            edit.sheet.fm.insert(list.to_string(), Json::Array(l));
                                            changed = true;
                                        }
                                    }
                                    let buf = add.entry(list.to_string()).or_default();
                                    ui.horizontal(|ui| {
                                        let r = ui.add(
                                            egui::TextEdit::singleline(buf)
                                                .hint_text(
                                                    RichText::new("adicionar pessoa…")
                                                        .size(11.5)
                                                        .color(p.faint),
                                                )
                                                .desired_width(170.0)
                                                .margin(egui::Margin::symmetric(7, 5)),
                                        );
                                        let enter = r.lost_focus()
                                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                        if (kit::quiet(ui, Some(icons::PLUS), "add", p).clicked()
                                            || enter)
                                            && !buf.trim().is_empty()
                                        {
                                            let name = buf.trim().to_string();
                                            let mut l = edit.sheet.list(list);
                                            l.push(json!(format!("[[{name}]]")));
                                            edit.sheet.fm.insert(list.to_string(), Json::Array(l));
                                            buf.clear();
                                            changed = true;
                                        }
                                    });
                                    ui.add_space(8.0);
                                }

                                ui.add_space(8.0);
                                style::section_head(ui, "seções", "", p);
                                ui.add_space(6.0);
                                for (title, body) in edit.sheet.sections.iter_mut() {
                                    if title.trim().is_empty() {
                                        continue;
                                    }
                                    ui.label(
                                        RichText::new(title.as_str())
                                            .font(kit::medium(12.5))
                                            .color(p.text),
                                    );
                                    let r = ui.add(
                                        egui::TextEdit::multiline(body)
                                            .desired_width(f32::INFINITY)
                                            .desired_rows(3)
                                            .margin(egui::Margin::symmetric(8, 6)),
                                    );
                                    if r.changed() {
                                        changed = true;
                                    }
                                    ui.add_space(8.0);
                                }
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(new_section)
                                            .hint_text(
                                                RichText::new("nova seção…")
                                                    .size(11.5)
                                                    .color(p.faint),
                                            )
                                            .desired_width(200.0)
                                            .margin(egui::Margin::symmetric(7, 5)),
                                    );
                                    if kit::quiet(ui, Some(icons::PLUS), "seção", p).clicked()
                                        && !new_section.trim().is_empty()
                                    {
                                        let title = new_section.trim().to_string();
                                        edit.sheet.sections.push((title, String::new()));
                                        new_section.clear();
                                        changed = true;
                                    }
                                });
                                ui.add_space(24.0);
                                style::hints(
                                    ui,
                                    &[("clique", "relação para anotar"), ("esc", "estante")],
                                    p,
                                );
                            });
                    }
                }
            });
        });

        if changed {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.cast.dirty = true;
                if let Some(edit) = ws.cast.sheet.as_mut() {
                    edit.edited = Some(Instant::now());
                }
            }
            ui.ctx().request_repaint_after(Duration::from_millis(350));
        }
        if let Some(path) = select {
            self.letter_cast_select(st, &path);
        }
        if new_character {
            st.literature.dialog = Some(super::Dialog::NewCharacter(super::NewCharacterForm::new(
                &book,
            )));
        }
    }
}

fn attr_field(ui: &mut egui::Ui, sheet: &mut Sheet, key: &str, label: &str, p: Palette) -> bool {
    let mut value = sheet.str(key);
    let resp = ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(132.0, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add(egui::Label::new(RichText::new(label).size(11.5).color(p.muted)).truncate());
            },
        );
        let mut r = ui.add(
            egui::TextEdit::singleline(&mut value)
                .hint_text(RichText::new("—").color(p.faint))
                .desired_width((ui.available_width() - 4.0).max(60.0))
                .margin(egui::Margin::symmetric(7, 5)),
        );
        if key == "cor" {
            if let Some(c) = style::hex_color(&value) {
                let (sw, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                ui.painter().rect_filled(sw, 2.0, c);
            }
        }
        r = r.on_hover_text(label);
        r.changed()
    });
    let changed = resp.inner;
    if changed {
        sheet.fm.insert(key.to_string(), Json::String(value));
    }
    changed
}
