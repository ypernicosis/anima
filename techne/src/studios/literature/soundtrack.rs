//! Trilha: the book's soundtrack (`<book>/Trilha.md`) as a native playlist.
//! Add tracks by link or vault audio, open links/files, remove with a two-click
//! confirmation; everything persists in the plugin's JSON block.

use super::style;
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke};
use serde_json::{json, Value as Json};
use std::time::{Duration, Instant};
use techne_core::scriptorium::trilha as tr;

pub(super) struct AddTrackForm {
    pub name: String,
    pub artist: String,
    pub link: String,
    pub file: String,
    pub error: Option<String>,
}

impl Default for AddTrackForm {
    fn default() -> AddTrackForm {
        AddTrackForm {
            name: String::new(),
            artist: String::new(),
            link: String::new(),
            file: String::new(),
            error: None,
        }
    }
}

pub struct SoundtrackState {
    pub dirty: bool,
    loaded: bool,
    data: Json,
    edited: Option<Instant>,
    add: Option<AddTrackForm>,
    confirm: Option<String>,
    query: String,
}

impl Default for SoundtrackState {
    fn default() -> SoundtrackState {
        SoundtrackState {
            dirty: false,
            loaded: false,
            data: tr::blank(),
            edited: None,
            add: None,
            confirm: None,
            query: String::new(),
        }
    }
}

enum Act {
    OpenLink(String),
    OpenFile(String),
    Remove(String),
    Confirm(String),
    CancelConfirm,
}

impl App {
    pub(super) fn letter_save_soundtrack(&mut self, st: &mut Studio) {
        let (book, data) = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            if !ws.soundtrack.dirty {
                return;
            }
            (ws.book.clone(), ws.soundtrack.data.clone())
        };
        let Some((b, _)) = self.letter_book(&book) else {
            return;
        };
        let root = self.vault.as_ref().map(|v| v.root.clone());
        let Some(root) = root else { return };
        let res = {
            let Some(v) = self.vault.as_ref() else { return };
            let Ok(ix) = v.index.read() else { return };
            tr::save(&root, &ix, &b, &data)
        };
        match res {
            Ok(path) => {
                self.letter_written(std::slice::from_ref(&path));
                if let Some(ws) = st.literature.workspace.as_mut() {
                    if ws.book == book {
                        ws.soundtrack.dirty = false;
                    }
                }
            }
            Err(e) => {
                st.toast = Some(format!("Não foi possível salvar a trilha: {e}"));
            }
        }
    }

    pub(super) fn soundtrack_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let book = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            ws.book.clone()
        };
        let Some((b, _)) = self.letter_book(&book) else {
            ui.label("Livro não encontrado.");
            return;
        };
        let loaded = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.soundtrack.loaded);
        if !loaded {
            let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
                return;
            };
            let data = tr::load(&root, &b);
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.soundtrack.data = data;
                ws.soundtrack.loaded = true;
                ws.soundtrack.dirty = false;
            }
        }
        let due = st.literature.workspace.as_ref().is_some_and(|w| {
            w.soundtrack.dirty
                && w.soundtrack
                    .edited
                    .is_some_and(|t| t.elapsed() >= Duration::from_millis(600))
        });
        if due {
            self.letter_save_soundtrack(st);
        }
        let saving = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.soundtrack.dirty);
        if saving {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }

        let (faixas, playlist, query, add_open, confirm) = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            let faixas = ws.soundtrack.data["faixas"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let playlist = ws.soundtrack.data["fonte"]["playlist"]["nome"]
                .as_str()
                .map(String::from);
            (
                faixas,
                playlist,
                ws.soundtrack.query.clone(),
                ws.soundtrack.add.is_some(),
                ws.soundtrack.confirm.clone(),
            )
        };
        let total_secs: f64 = faixas
            .iter()
            .map(|t| t["dur"].as_f64().unwrap_or(0.0))
            .sum();
        let mut act: Option<Act> = None;
        let mut add_clicked = false;
        let mut query2 = query.clone();
        let content_w = ui.available_width().min(1040.0);
        {
        let Some(vault) = self.vault.as_ref() else {
            return;
        };
        let caches = &mut self.caches;

        ui.scope(|ui| {
            ui.set_width(content_w);

            // ── header ──────────────────────────────────────────────────────
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(RichText::new("Trilha").font(kit::serif(24.0)).color(p.text));
                    let mut sub = format!(
                        "{} {}",
                        faixas.len(),
                        if faixas.len() == 1 {
                            "faixa"
                        } else {
                            "faixas"
                        }
                    );
                    if total_secs > 0.0 {
                        sub.push_str(&format!(" · {}", tr::fmt_min(total_secs)));
                    }
                    if let Some(pl) = &playlist {
                        sub.push_str(&format!(" · playlist \"{pl}\""));
                    }
                    ui.label(RichText::new(sub).size(12.0).color(p.faint));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    style::save_state(ui, saving, p);
                    if !faixas.is_empty() {
                        if kit::button(ui, Some(icons::PLUS), "Adicionar faixa", p).clicked() {
                            add_clicked = true;
                        }
                        ui.allocate_ui(vec2(190.0, 32.0), |ui| {
                            kit::search_field(ui, &mut query2, "Buscar faixa", p);
                        });
                    }
                });
            });
            ui.add_space(12.0);

            // ── add form ────────────────────────────────────────────────────
            if add_open {
                let taken = st
                    .literature
                    .workspace
                    .as_mut()
                    .and_then(|ws| ws.soundtrack.add.take());
                if let Some(mut form) = taken {
                    let mut cancel = false;
                    let mut confirm_add = false;
                    style::soft_frame(p).inner_margin(16).show(ui, |ui| {
                        ui.label(
                            RichText::new("Nova faixa")
                                .font(kit::medium(13.5))
                                .color(p.text),
                        );
                        ui.add_space(8.0);
                        ui.columns(2, |cols| {
                            for (ci, label, key) in [
                                (0usize, "Título", 0usize),
                                (1, "Artista", 1),
                                (0, "Link (Spotify, YouTube, Apple Music…)", 2),
                                (1, "Arquivo de áudio no cofre (opcional)", 3),
                            ] {
                                let field = match key {
                                    0 => &mut form.name,
                                    1 => &mut form.artist,
                                    2 => &mut form.link,
                                    _ => &mut form.file,
                                };
                                cols[ci].label(
                                    RichText::new(label).size(11.5).color(p.muted),
                                );
                                cols[ci].add(
                                    egui::TextEdit::singleline(field)
                                        .desired_width(f32::INFINITY)
                                        .margin(egui::Margin::symmetric(8, 6)),
                                );
                                cols[ci].add_space(6.0);
                            }
                        });
                        if let Some(e) = &form.error {
                            ui.label(RichText::new(e).size(11.5).color(p.error));
                            ui.add_space(4.0);
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if kit::primary(ui, "Adicionar", p).clicked() {
                                confirm_add = true;
                            }
                            if kit::quiet(ui, None, "cancelar", p).clicked() {
                                cancel = true;
                            }
                        });
                    });
                    let mut added = false;
                    if !cancel && confirm_add {
                        let name = form.name.trim().to_string();
                        if name.is_empty() {
                            form.error = Some("Dê um nome à faixa.".into());
                        } else {
                            let artist = form.artist.trim().to_string();
                            let link = form.link.trim().to_string();
                            let file = form.file.trim().to_string();
                            let valid_link = link.is_empty()
                                || link.starts_with("http://")
                                || link.starts_with("https://");
                            let rel_file = if file.is_empty() {
                                None
                            } else {
                                super::letter_safe_rel(&file)
                            };
                            let file_ok = rel_file
                                .as_ref()
                                .is_some_and(|rel| vault.root.join(rel).is_file());
                            if !valid_link {
                                form.error =
                                    Some("O link precisa começar com http:// ou https://.".into());
                            } else if link.is_empty() && file.is_empty() {
                                form.error =
                                    Some("Informe um link ou um arquivo de áudio do cofre.".into());
                            } else if !file.is_empty() && !file_ok {
                                form.error = Some(
                                    "Arquivo do cofre não encontrado (use um caminho relativo dentro do cofre)."
                                        .into(),
                                );
                            }
                            if form.error.is_none() {
                                let file = rel_file.unwrap_or_default();
                                let mut key = tr::track_key(&artist, &name);
                                let base = key.clone();
                                let mut n = 2;
                                let existing = st
                                    .literature
                                    .workspace
                                    .as_ref()
                                    .map(|w| w.soundtrack.data.clone())
                                    .unwrap_or_else(tr::blank);
                                while tr::find(&existing, &key).is_some() {
                                    key = format!("{base}-{n}");
                                    n += 1;
                                }
                                let mut track = json!({
                                    "k": key,
                                    "nome": name,
                                    "artista": artist,
                                    "album": "",
                                    "ano": "",
                                    "genero": "",
                                    "dur": 0,
                                    "temas": [],
                                    "notas": ""
                                });
                                if !link.is_empty() {
                                    track["link"] = json!(link);
                                }
                                if !file.is_empty() {
                                    track["arquivo"] = json!(file);
                                }
                                if let Some(ws) = st.literature.workspace.as_mut() {
                                    if !ws.soundtrack.data["faixas"].is_array() {
                                        ws.soundtrack.data["faixas"] = json!([]);
                                    }
                                    ws.soundtrack.data["faixas"]
                                        .as_array_mut()
                                        .unwrap()
                                        .push(track);
                                    ws.soundtrack.dirty = true;
                                    ws.soundtrack.edited = Some(Instant::now());
                                    added = true;
                                }
                            }
                        }
                    }
                    if !cancel && !added {
                        if let Some(ws) = st.literature.workspace.as_mut() {
                            ws.soundtrack.add = Some(form);
                        }
                    }
                }
                ui.add_space(12.0);
            }

            if faixas.is_empty() {
                let mut create = false;
                let empty_h = ui.available_height().max(100.0);
                egui::ScrollArea::vertical()
                    .id_salt("letter-trilha-empty")
                    .auto_shrink([false, false])
                    .max_height(empty_h)
                    .show(ui, |ui| {
                        style::empty_state(
                            ui,
                            icons::MUSIC,
                            "Nenhuma faixa na trilha",
                            "Adicione um link (Spotify, YouTube, Apple Music…) ou um arquivo de áudio do cofre para ouvir enquanto escreve.",
                            p,
                            |ui| {
                                if kit::primary_icon(ui, icons::PLUS, "Adicionar primeira faixa", p)
                                    .clicked()
                                {
                                    create = true;
                                }
                            },
                        );
                        ui.add_space(16.0);
                    });
                if create {
                    add_clicked = true;
                }
            } else {
                let needle = query2.trim().to_lowercase();
                let shown: Vec<&Json> = faixas
                    .iter()
                    .filter(|t| {
                        needle.is_empty()
                            || format!(
                                "{} {} {}",
                                tr::str_of(t, "nome"),
                                tr::str_of(t, "artista"),
                                tr::str_of(t, "album")
                            )
                            .to_lowercase()
                            .contains(&needle)
                    })
                    .collect();
                let list_w = ui.available_width();
                let list_h = ui.available_height().max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("letter-trilha")
                    .auto_shrink([false, false])
                    .max_height(list_h)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        kit::hairline(ui, p);
                        ui.add_space(4.0);
                        if shown.is_empty() {
                            ui.add_space(20.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Nenhuma faixa com esse filtro.")
                                        .size(12.5)
                                        .color(p.muted),
                                );
                                if kit::quiet(ui, None, "limpar busca", p).clicked() {
                                    query2.clear();
                                }
                            });
                        }
                        for (i, t) in shown.iter().enumerate() {
                            let key = tr::str_of(t, "k").to_string();
                            let capa = tr::str_of(t, "capa").to_string();
                            let tex = if capa.is_empty() {
                                None
                            } else {
                                crate::host::image(ui.ctx(), vault, caches, &capa, "")
                            };
                            let num = faixas
                                .iter()
                                .position(|x| tr::str_of(x, "k") == key)
                                .map(|p| p + 1)
                                .unwrap_or(i + 1);
                            let is_confirm = confirm.as_deref() == Some(key.as_str());
                            if let Some(a) =
                                track_row(ui, num, *t, is_confirm, tex, list_w, p)
                            {
                                act = Some(a);
                            }
                        }
                        ui.add_space(24.0);
                        style::hints(
                            ui,
                            &[("ícones", "abrir link/arquivo · remover"), ("esc", "estante")],
                            p,
                        );
                        ui.add_space(32.0);
                    });
            }
        });
        }

        if query2 != query {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.soundtrack.query = query2;
            }
        }
        if add_clicked {
            if let Some(ws) = st.literature.workspace.as_mut() {
                if ws.soundtrack.add.is_none() {
                    ws.soundtrack.add = Some(AddTrackForm::default());
                }
            }
        }
        let mut save_now = false;
        match act {
            Some(Act::OpenLink(url)) => {
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    st.toast = Some("O link da faixa não é http(s).".into());
                } else if let Err(e) = open::that(&url) {
                    st.toast = Some(format!("Não foi possível abrir o link: {e}"));
                }
            }
            Some(Act::OpenFile(rel)) => {
                let abs = super::letter_safe_rel(&rel)
                    .and_then(|rel| self.vault.as_ref().map(|v| (rel.clone(), v.root.join(rel))));
                match abs {
                    Some((_, path)) if path.is_file() => {
                        if let Err(e) = open::that(&path) {
                            st.toast = Some(format!("Não foi possível abrir o arquivo: {e}"));
                        }
                    }
                    Some(_) => {
                        st.toast = Some(format!("Arquivo não encontrado no cofre: {rel}"));
                    }
                    None => {
                        st.toast = Some(format!("Caminho de arquivo inválido: {rel}"));
                    }
                }
            }
            Some(Act::Confirm(k)) => {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    ws.soundtrack.confirm = Some(k);
                }
            }
            Some(Act::CancelConfirm) => {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    ws.soundtrack.confirm = None;
                }
            }
            Some(Act::Remove(k)) => {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    if let Some(a) = ws.soundtrack.data["faixas"].as_array_mut() {
                        a.retain(|t| tr::str_of(t, "k") != k);
                    }
                    ws.soundtrack.confirm = None;
                    ws.soundtrack.dirty = true;
                    ws.soundtrack.edited = Some(Instant::now());
                    save_now = true;
                }
            }
            None => {}
        }
        if save_now {
            self.letter_save_soundtrack(st);
        } else if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.soundtrack.dirty)
        {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn track_row(
    ui: &mut egui::Ui,
    num: usize,
    t: &Json,
    is_confirm: bool,
    capa_tex: Option<(egui::TextureId, egui::Vec2)>,
    width: f32,
    p: Palette,
) -> Option<Act> {
    let key = tr::str_of(t, "k").to_string();
    let name = tr::str_of(t, "nome");
    let artist = tr::str_of(t, "artista");
    let album = tr::str_of(t, "album");
    let dur = t["dur"].as_f64().unwrap_or(0.0);
    let link = tr::str_of(t, "link").to_string();
    let file = tr::str_of(t, "arquivo").to_string();

    let (rect, _) = ui.allocate_exact_size(vec2(width, 64.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return None;
    }
    if ui.rect_contains_pointer(rect) {
        ui.painter().rect_filled(rect, 6.0, p.bg_hover);
    }
    ui.painter().hline(
        rect.x_range().shrink(2.0),
        rect.bottom(),
        Stroke::new(1.0_f32, p.border),
    );

    // number
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!("{num:02}"),
        FontId::monospace(11.0),
        p.faint,
    );

    // art / cover
    let art = Rect::from_min_size(
        pos2(rect.left() + 40.0, rect.top() + 8.0),
        vec2(48.0, 48.0),
    );
    if let Some((id, sz)) = capa_tex {
        let k = (art.width() / sz.x.max(1.0)).max(art.height() / sz.y.max(1.0));
        let uv = Rect::from_center_size(
            pos2(0.5, 0.5),
            vec2(art.width() / (sz.x * k), art.height() / (sz.y * k)),
        );
        ui.painter().add(
            egui::epaint::RectShape::filled(art, 6.0, Color32::WHITE).with_texture(id, uv),
        );
    } else {
        ui.painter().rect_filled(art, 6.0, p.accent_soft);
        ui.painter().text(
            art.center(),
            Align2::CENTER_CENTER,
            icons::MUSIC,
            kit::icon_font(19.0),
            p.accent_strong,
        );
    }
    ui.painter().rect_stroke(
        art,
        6.0,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );

    // title + artist · album
    let actions_w = if is_confirm {
        152.0
    } else {
        let mut w = 32.0;
        if !link.is_empty() {
            w += 4.0 + 32.0;
        }
        if !file.is_empty() {
            w += 4.0 + 32.0;
        }
        w
    };
    let dur_reserve = if dur > 0.0 { 44.0 + 12.0 } else { 0.0 };
    let text_x = art.right() + 12.0;
    let text_right = rect.right() - 8.0 - actions_w - dur_reserve;
    let text_w = (text_right - text_x - 8.0).max(40.0);

    {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    pos2(text_x, rect.center().y - 20.0),
                    vec2(text_w, 40.0),
                ))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut child;
        ui.set_width(text_w);
        ui.spacing_mut().item_spacing.y = 4.0;
        let title = if name.trim().is_empty() {
            "Faixa sem título"
        } else {
            name
        };
        ui.add(
            egui::Label::new(
                RichText::new(title)
                    .font(kit::medium(13.5))
                    .color(p.text),
            )
            .truncate(),
        );
        let mut meta: Vec<&str> = Vec::new();
        if !artist.trim().is_empty() {
            meta.push(artist.trim());
        }
        if !album.trim().is_empty() {
            meta.push(album.trim());
        }
        let fallback;
        if meta.is_empty() {
            if !file.is_empty() {
                fallback = file.clone();
                meta.push(&fallback);
            } else if !link.is_empty() {
                fallback = tr::service(&link).unwrap_or("link").to_string();
                meta.push(&fallback);
            } else {
                meta.push("sem artista");
            }
        }
        ui.add(
            egui::Label::new(RichText::new(meta.join(" · ")).size(12.0).color(p.muted))
                .truncate(),
        );
    }

    // duration
    if dur > 0.0 {
        ui.painter().text(
            pos2(rect.right() - 8.0 - actions_w - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            tr::fmt_dur(dur),
            FontId::monospace(11.5),
            p.faint,
        );
    }

    // actions
    let actions_rect = Rect::from_min_max(
        pos2(rect.right() - 8.0 - actions_w, rect.center().y - 16.0),
        pos2(rect.right() - 8.0, rect.center().y + 16.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(actions_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let ui = &mut child;
    ui.spacing_mut().item_spacing.x = 4.0;
    let mut out = None;
    if is_confirm {
        if kit::danger_quiet(ui, "remover?", p).clicked() {
            out = Some(Act::Remove(key.clone()));
        }
        if kit::quiet(ui, None, "não", p).clicked() {
            out = Some(Act::CancelConfirm);
        }
    } else {
        if kit::icon_button(ui, icons::TRASH_2, "Remover faixa", false, p).clicked() {
            out = Some(Act::Confirm(key.clone()));
        }
        if !file.is_empty()
            && kit::icon_button(
                ui,
                icons::FILE_TEXT,
                &format!("Abrir arquivo · {file}"),
                false,
                p,
            )
            .clicked()
        {
            out = Some(Act::OpenFile(file.clone()));
        }
        if !link.is_empty() {
            let svc = tr::service(&link).unwrap_or("navegador");
            if kit::icon_button(
                ui,
                icons::EXTERNAL_LINK,
                &format!("Abrir no {svc}"),
                false,
                p,
            )
            .clicked()
            {
                out = Some(Act::OpenLink(link.clone()));
            }
        }
    }
    out
}
