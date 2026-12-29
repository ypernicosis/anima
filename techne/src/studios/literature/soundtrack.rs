//! Trilha: the book's soundtrack (`<book>/Trilha.md`) as a native playlist.
//! Add tracks by link or vault audio, open links/files, remove with a two-click
//! confirmation; everything persists in the plugin's JSON block.

use super::style;
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use eframe::egui::{self, vec2, RichText};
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

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("Trilha").font(kit::serif(24.0)).color(p.text));
                let mut sub = format!(
                    "{} · {} {}",
                    b.title,
                    faixas.len(),
                    if faixas.len() == 1 { "faixa" } else { "faixas" }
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
                let r = if faixas.is_empty() {
                    kit::primary_icon(ui, icons::PLUS, "Adicionar faixa", p)
                } else {
                    kit::button(ui, Some(icons::PLUS), "Adicionar faixa", p)
                };
                if r.clicked() {
                    add_clicked = true;
                }
                if !faixas.is_empty() {
                    ui.allocate_ui(vec2(190.0, 32.0), |ui| {
                        kit::search_field(ui, &mut query2, "Buscar faixa", p);
                    });
                }
            });
        });
        ui.add_space(8.0);

        if add_open {
            let taken = st
                .literature
                .workspace
                .as_mut()
                .and_then(|ws| ws.soundtrack.add.take());
            if let Some(mut form) = taken {
                let mut cancel = false;
                let mut confirm_add = false;
                style::soft_frame(p).inner_margin(12).show(ui, |ui| {
                    ui.label(
                        RichText::new("Nova faixa")
                            .font(kit::medium(13.0))
                            .color(p.text),
                    );
                    ui.add_space(4.0);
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
                            cols[ci].label(RichText::new(label).size(11.0).color(p.muted));
                            cols[ci].add(
                                egui::TextEdit::singleline(field)
                                    .desired_width(f32::INFINITY)
                                    .margin(egui::Margin::symmetric(7, 5)),
                            );
                            cols[ci].add_space(4.0);
                        }
                    });
                    if let Some(e) = &form.error {
                        ui.label(RichText::new(e).size(11.5).color(p.error));
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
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
                        let valid_link =
                            link.is_empty() || link.starts_with("http://") || link.starts_with("https://");
                        let rel_file = if file.is_empty() {
                            None
                        } else {
                            super::letter_safe_rel(&file)
                        };
                        let file_ok = rel_file.as_ref().is_some_and(|rel| {
                            self.vault
                                .as_ref()
                                .is_some_and(|v| v.root.join(rel).is_file())
                        });
                        if !valid_link {
                            form.error = Some("O link precisa começar com http:// ou https://.".into());
                        } else if link.is_empty() && file.is_empty() {
                            form.error = Some("Informe um link ou um arquivo de áudio do cofre.".into());
                        } else if !file.is_empty() && !file_ok {
                            form.error = Some("Arquivo do cofre não encontrado (use um caminho relativo dentro do cofre).".into());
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
            ui.add_space(8.0);
        }

        if faixas.is_empty() {
            let mut create = false;
            style::empty_state(
                ui,
                icons::MUSIC,
                "Nenhuma faixa na trilha",
                "Adicione um link ou um arquivo de áudio do cofre para ouvir enquanto escreve.",
                p,
                |ui| {
                    if kit::primary_icon(ui, icons::PLUS, "Adicionar primeira faixa", p).clicked() {
                        create = true;
                    }
                },
            );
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
            egui::ScrollArea::vertical()
                .id_salt("letter-trilha")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if shown.is_empty() {
                        ui.add_space(16.0);
                        ui.label(RichText::new("Nenhuma faixa com esse filtro.").color(p.muted));
                    }
                    for (i, t) in shown.iter().enumerate() {
                        let key = tr::str_of(t, "k").to_string();
                        let name = tr::str_of(t, "nome").to_string();
                        let artist = tr::str_of(t, "artista").to_string();
                        let album = tr::str_of(t, "album").to_string();
                        let dur = t["dur"].as_f64().unwrap_or(0.0);
                        let link = tr::str_of(t, "link").to_string();
                        let file = tr::str_of(t, "arquivo").to_string();
                        let is_confirm = confirm.as_deref() == Some(key.as_str());
                        style::panel_frame(p)
                            .inner_margin(egui::Margin {
                                left: 12,
                                right: 10,
                                top: 8,
                                bottom: 8,
                            })
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{:02}", i + 1))
                                            .font(egui::FontId::monospace(10.0))
                                            .color(p.faint),
                                    );
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&name)
                                                        .font(kit::medium(13.5))
                                                        .color(p.text),
                                                )
                                                .truncate(),
                                            );
                                            if dur > 0.0 {
                                                ui.label(
                                                    RichText::new(tr::fmt_dur(dur))
                                                        .font(egui::FontId::monospace(10.0))
                                                        .color(p.faint),
                                                );
                                            }
                                        });
                                        let mut sub = String::new();
                                        if !artist.is_empty() {
                                            sub.push_str(&artist);
                                        }
                                        if !album.is_empty() {
                                            if !sub.is_empty() {
                                                sub.push_str(" · ");
                                            }
                                            sub.push_str(&album);
                                        }
                                        if !file.is_empty() {
                                            if !sub.is_empty() {
                                                sub.push_str(" · ");
                                            }
                                            sub.push_str(&file);
                                        }
                                        if !sub.is_empty() {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(sub).size(11.5).color(p.muted),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            if is_confirm {
                                                if kit::danger_quiet(ui, "remover?", p).clicked() {
                                                    act = Some(Act::Remove(key.clone()));
                                                }
                                                if kit::quiet(ui, None, "não", p).clicked() {
                                                    act = Some(Act::CancelConfirm);
                                                }
                                            } else if kit::icon_button_sized(
                                                ui,
                                                icons::TRASH_2,
                                                "Remover faixa",
                                                false,
                                                p,
                                                28.0,
                                                13.0,
                                            )
                                            .clicked()
                                            {
                                                act = Some(Act::Confirm(key.clone()));
                                            }
                                            if !file.is_empty()
                                                && kit::quiet(
                                                    ui,
                                                    Some(icons::FILE_TEXT),
                                                    "arquivo",
                                                    p,
                                                )
                                                .clicked()
                                            {
                                                act = Some(Act::OpenFile(file.clone()));
                                            }
                                            if !link.is_empty() {
                                                let svc = tr::service(&link).unwrap_or("link");
                                                if kit::quiet(
                                                    ui,
                                                    Some(icons::EXTERNAL_LINK),
                                                    &format!("abrir no {svc}"),
                                                    p,
                                                )
                                                .clicked()
                                                {
                                                    act = Some(Act::OpenLink(link.clone()));
                                                }
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(6.0);
                    }
                    ui.add_space(12.0);
                    style::hints(
                        ui,
                        &[("clique", "abrir link/arquivo"), ("esc", "estante")],
                        p,
                    );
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
