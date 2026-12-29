//! Mundo & mapas: the world bible (codex over the vault's world notes, with a
//! native reader/editor for each entry and its sources) and the book's maps
//! (list, create from a vault image, native canvas with pins/labels/routes and
//! a small layer inspector). The organisation lives in `Mundo/Mundo.md`; the
//! notes themselves stay where they are.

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
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use techne_core::scriptorium::enredo::{self as en, str_of};
use techne_core::scriptorium::mapa as ma;
use techne_core::scriptorium::mundo::{self as mu, Codex};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WorldTab {
    World,
    Maps,
}

impl Default for WorldTab {
    fn default() -> Self {
        WorldTab::World
    }
}

pub(super) struct NewWorldForm {
    pub name: String,
    pub source: String,
    pub error: Option<String>,
}

pub(super) struct SourceForm {
    pub filter: String,
    pub path: String,
    pub label: String,
    pub error: Option<String>,
}

pub(super) struct NewMapForm {
    pub name: String,
    pub image: Option<String>,
    pub filter: String,
    pub error: Option<String>,
}

struct MapEdit {
    path: String,
    data: Json,
    dirty: bool,
    edited: Option<Instant>,
    sel_layer: Option<String>,
    add_pin: bool,
}

pub struct WorldState {
    pub dirty: bool,
    data_dirty: bool,
    loaded: bool,
    tab: WorldTab,
    data: Json,
    home: Option<String>,
    world_id: Option<String>,
    edited: Option<Instant>,
    query: String,
    cat: String,
    sel_entry: Option<String>,
    edit_key: Option<String>,
    edit_text: Option<String>,
    entry_dirty: bool,
    codex: Option<Arc<Codex>>,
    codex_sig: String,
    new_world: Option<NewWorldForm>,
    source_form: Option<SourceForm>,
    maps: Option<Vec<(String, Json)>>,
    map_sel: Option<String>,
    map_edit: Option<MapEdit>,
    new_map: Option<NewMapForm>,
}

impl Default for WorldState {
    fn default() -> WorldState {
        WorldState {
            dirty: false,
            data_dirty: false,
            loaded: false,
            tab: WorldTab::World,
            data: mu::blank(),
            home: None,
            world_id: None,
            edited: None,
            query: String::new(),
            cat: "tudo".into(),
            sel_entry: None,
            edit_key: None,
            edit_text: None,
            entry_dirty: false,
            codex: None,
            codex_sig: String::new(),
            new_world: None,
            source_form: None,
            maps: None,
            map_sel: None,
            map_edit: None,
            new_map: None,
        }
    }
}

struct WorldFlags {
    save: bool,
    select_entry: Option<String>,
}

fn image_path(p: &str) -> bool {
    let l = p.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg"]
        .iter()
        .any(|e| l.ends_with(e))
}

impl App {
    pub(super) fn letter_save_world(&mut self, st: &mut Studio) {
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.world.sync_dirty();
        }
        // organisation of the world (Mundo/Mundo.md)
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.world.data_dirty)
        {
            let (home, data, book) = {
                let Some(ws) = st.literature.workspace.as_ref() else {
                    return;
                };
                (
                    ws.world.home.clone(),
                    ws.world.data.clone(),
                    ws.book.clone(),
                )
            };
            let home_path = home.unwrap_or_else(|| book.clone());
            if let Some((home_book, _)) = self.letter_book(&home_path) {
                let root = self.vault.as_ref().map(|v| v.root.clone());
                if let Some(root) = root {
                    let res = {
                        let Some(v) = self.vault.as_ref() else { return };
                        let Ok(ix) = v.index.read() else { return };
                        mu::save(&root, &ix, &home_book, &data)
                    };
                    match res {
                        Ok(path) => {
                            self.letter_written(std::slice::from_ref(&path));
                            if let Some(ws) = st.literature.workspace.as_mut() {
                                if ws.book == book {
                                    ws.world.data_dirty = false;
                                    ws.world.home = Some(home_book.path.clone());
                                    ws.world.sync_dirty();
                                }
                            }
                        }
                        Err(e) => {
                            st.toast = Some(format!("Não foi possível salvar o mundo: {e}"));
                        }
                    }
                }
            }
        }
        // an edited codex entry written back to its source note
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.world.entry_dirty)
        {
            let prepared = {
                let Some(ws) = st.literature.workspace.as_ref() else {
                    return;
                };
                let Some(codex) = ws.world.codex.as_ref() else {
                    return;
                };
                let key = ws.world.edit_key.clone();
                let text = ws.world.edit_text.clone();
                let entry = key
                    .as_deref()
                    .and_then(|k| codex.get(k))
                    .map(|e| (e.path.clone(), e.line, e.end));
                entry.zip(text)
            };
            if let Some(((path, line, end), text)) = prepared {
                if let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) {
                    if let Ok(orig) = std::fs::read_to_string(root.join(&path)) {
                        let trailing = orig.ends_with('\n');
                        let mut lines: Vec<String> = orig.lines().map(String::from).collect();
                        let start = line.min(lines.len());
                        let stop = end.min(lines.len());
                        let new_lines: Vec<String> = text.lines().map(String::from).collect();
                        lines.splice(start..stop, new_lines);
                        let mut out = lines.join("\n");
                        if trailing {
                            out.push('\n');
                        }
                        match self.letter_write(&path, &out) {
                            Ok(()) => {
                                if let Some(ws) = st.literature.workspace.as_mut() {
                                    ws.world.entry_dirty = false;
                                    // O códice será reconstruído com as linhas
                                    // novas; limpa o buffer para o próximo load
                                    // não reinserir o texto antigo na faixa nova.
                                    ws.world.codex = None;
                                    ws.world.codex_sig.clear();
                                    ws.world.edit_key = None;
                                    ws.world.edit_text = None;
                                    ws.world.sync_dirty();
                                }
                            }
                            Err(e) => {
                                st.toast = Some(e);
                            }
                        }
                    } else {
                        st.toast = Some(format!(
                            "Não foi possível ler a nota do verbete: {path}"
                        ));
                    }
                }
            } else if st
                .literature
                .workspace
                .as_ref()
                .is_some_and(|w| w.world.entry_dirty)
            {
                st.toast = Some("O verbete está sem referência no códice; salve de novo após reabrir.".into());
            }
        }
        // edits to a map note
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.world.map_edit.as_ref().is_some_and(|m| m.dirty))
        {
            let (book, path, data) = {
                let Some(ws) = st.literature.workspace.as_ref() else {
                    return;
                };
                let Some(edit) = ws.world.map_edit.as_ref() else {
                    return;
                };
                (ws.book.clone(), edit.path.clone(), edit.data.clone())
            };
            let root = self.vault.as_ref().map(|v| v.root.clone());
            if let Some(root) = root {
                // `mapa::save` expects the note to exist; it does (created above)
                let res = if root.join(&path).exists() {
                    ma::save(&root, &path, &data)
                } else {
                    Err("mapa não encontrado no disco".to_string())
                };
                match res {
                    Ok(()) => {
                        self.letter_written(std::slice::from_ref(&path));
                        if let Some(ws) = st.literature.workspace.as_mut() {
                            if ws.book == book {
                                if let Some(edit) = ws.world.map_edit.as_mut() {
                                    edit.dirty = false;
                                }
                                ws.world.maps = None;
                                ws.world.sync_dirty();
                            }
                        }
                    }
                    Err(e) => {
                        st.toast = Some(format!("Não foi possível salvar o mapa: {e}"));
                    }
                }
            }
        }
    }

    pub(super) fn world_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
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
        let author = self.letter_author();
        let book_title = b.title.clone();
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        let home_book = {
            let Some(v) = self.vault.as_ref() else { return };
            let Ok(ix) = v.index.read() else { return };
            mu::home(&root, &ix, &b, &author)
        };
        let loaded = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.world.loaded);
        if !loaded {
            let mut data = mu::load(&root, &home_book);
            let removed = prune_unsafe_sources(&mut data);
            let pruned = removed > 0;
            if pruned {
                st.toast = Some(format!(
                    "{} fonte(s) com caminho inseguro foram removidas do mundo.",
                    removed
                ));
            }
            let wid = data["mundos"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|w| w["id"].as_str())
                .map(String::from);
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.data = data;
                ws.world.home = Some(home_book.path.clone());
                ws.world.world_id = wid;
                ws.world.loaded = true;
                ws.world.data_dirty = pruned;
                ws.world.dirty = pruned;
                if pruned {
                    ws.world.edited = Some(Instant::now());
                }
            }
        }
        // keep the selected world valid
        {
            let Some(ws) = st.literature.workspace.as_mut() else {
                return;
            };
            let worlds: Vec<String> = ws.world.data["mundos"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|w| w["id"].as_str().map(String::from))
                .collect();
            let wid = ws
                .world
                .world_id
                .clone()
                .filter(|id| worlds.contains(id))
                .or_else(|| worlds.first().cloned());
            if ws.world.world_id != wid {
                ws.world.world_id = wid;
                ws.world.sel_entry = None;
                ws.world.edit_key = None;
                ws.world.edit_text = None;
                ws.world.codex = None;
                ws.world.codex_sig.clear();
            }
        }
        // rebuild the codex when its signature changed
        let codex = {
            let (world_opt, sig, need, data_snapshot, cached) = {
                let Some(ws) = st.literature.workspace.as_ref() else {
                    return;
                };
                let world = ws.world.world_id.as_deref().and_then(|id| {
                    ws.world.data["mundos"]
                        .as_array()?
                        .iter()
                        .find(|w| w["id"] == id)
                        .cloned()
                });
                let sig = world
                    .as_ref()
                    .map(|w| mu::signature(&root, w, &ws.world.data));
                let need = world.is_some()
                    && (ws.world.codex.is_none()
                        || ws.world.codex_sig != sig.clone().unwrap_or_default());
                (
                    world,
                    sig,
                    need,
                    ws.world.data.clone(),
                    ws.world.codex.clone(),
                )
            };
            match world_opt {
                Some(w) => {
                    if need {
                        let built = Arc::new(mu::index(&root, &w, &data_snapshot));
                        let sig = sig.unwrap_or_default();
                        if let Some(ws) = st.literature.workspace.as_mut() {
                            ws.world.codex = Some(built.clone());
                            ws.world.codex_sig = sig;
                        }
                        Some(built)
                    } else {
                        cached
                    }
                }
                None => None,
            }
        };
        // load the entry text when the selected key changed
        {
            let need = st.literature.workspace.as_ref().and_then(|w| {
                let w = &w.world;
                w.sel_entry
                    .clone()
                    .filter(|k| w.edit_key.as_deref() != Some(k.as_str()))
            });
            if let Some(key) = need {
                if let Some(cx) = codex.as_ref() {
                    if let Some(e) = cx.get(&key) {
                        let text = mu::section_text(&root, e);
                        if let Some(ws) = st.literature.workspace.as_mut() {
                            ws.world.edit_text = Some(text);
                            ws.world.edit_key = Some(key);
                            ws.world.entry_dirty = false;
                        }
                    }
                }
            }
        }
        // maps cache + selected map
        let refresh_maps = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.world.tab == WorldTab::Maps && w.world.maps.is_none());
        if refresh_maps {
            let sagas = {
                let Some(v) = self.vault.as_ref() else { return };
                let Ok(ix) = v.index.read() else { return };
                en::saga_books(&ix, &b, &author)
            };
            let list = {
                let Some(v) = self.vault.as_ref() else { return };
                let Ok(ix) = v.index.read() else { return };
                ma::list(&ix, &sagas)
            };
            let loaded_maps: Vec<(String, Json)> = list
                .into_iter()
                .map(|p| {
                    let d = ma::load(&root, &p);
                    (p, d)
                })
                .collect();
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.maps = Some(loaded_maps);
            }
        }
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.world.tab == WorldTab::Maps)
        {
            self.letter_world_sync_map(st, &root);
        }
        let maps_list = st
            .literature
            .workspace
            .as_ref()
            .and_then(|w| w.world.maps.clone())
            .unwrap_or_default();

        let due = st.literature.workspace.as_ref().is_some_and(|w| {
            w.world.dirty
                && w.world
                    .edited
                    .is_some_and(|t| t.elapsed() >= Duration::from_millis(650))
        });
        if due {
            self.letter_save_world(st);
        }
        if st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.world.dirty)
        {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }

        // ── content ────────────────────────────────────────────────────────
        let dirty = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|w| w.world.dirty);
        let worlds: Vec<(String, String, String)> = st
            .literature
            .workspace
            .as_ref()
            .map(|ws| {
                ws.world.data["mundos"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|w| {
                        (
                            str_of(w, "id").to_string(),
                            str_of(w, "nome").to_string(),
                            str_of(w, "cor").to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut flags = WorldFlags {
            save: false,
            select_entry: None,
        };
        let mut switch_world: Option<String> = None;
        let mut tab = st
            .literature
            .workspace
            .as_ref()
            .map(|w| w.world.tab)
            .unwrap_or(WorldTab::World);
        let mut new_world = false;
        let mut new_map = false;

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new("Mundo & mapas")
                        .font(kit::serif(24.0))
                        .color(p.text),
                );
                ui.label(
                    RichText::new(format!(
                        "{book_title} · {} {} · {} {}",
                        worlds.len(),
                        if worlds.len() == 1 { "mundo" } else { "mundos" },
                        maps_list.len(),
                        if maps_list.len() == 1 {
                            "mapa"
                        } else {
                            "mapas"
                        }
                    ))
                    .size(12.0)
                    .color(p.faint),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                style::save_state(ui, dirty, p);
                if kit::segmented(
                    ui,
                    &[(icons::GLOBE, "mundo"), (icons::MAP, "mapas")],
                    if tab == WorldTab::World { 0 } else { 1 },
                    p,
                )
                .is_some_and(|i| {
                    let t = if i == 0 {
                        WorldTab::World
                    } else {
                        WorldTab::Maps
                    };
                    if t != tab {
                        tab = t;
                        true
                    } else {
                        false
                    }
                }) {}
                if tab == WorldTab::World {
                    let r = if worlds.is_empty() {
                        kit::primary_icon(ui, icons::PLUS, "Novo mundo", p)
                    } else {
                        kit::button(ui, Some(icons::PLUS), "Novo mundo", p)
                    };
                    if r.clicked() {
                        new_world = true;
                    }
                } else {
                    let r = if maps_list.is_empty() {
                        kit::primary_icon(ui, icons::PLUS, "Novo mapa", p)
                    } else {
                        kit::button(ui, Some(icons::PLUS), "Novo mapa", p)
                    };
                    if r.clicked() {
                        new_map = true;
                    }
                }
            });
        });
        ui.add_space(8.0);
        kit::hairline(ui, p);
        ui.add_space(8.0);

        let mut world_changed = false;
        let mut world_switched = false;
        let mut entry_changed = false;
        {
            let vault = self.vault.as_ref();
            let caches = &mut self.caches;
            if let Some(ws) = st.literature.workspace.as_mut() {
                let WorldState {
                    data,
                    world_id,
                    query,
                    cat,
                    sel_entry,
                    edit_key,
                    edit_text,
                    entry_dirty,
                    source_form,
                    maps,
                    map_sel,
                    map_edit,
                    ..
                } = &mut ws.world;
                if tab == WorldTab::Maps {
                    if maps_list.is_empty() {
                        style::empty_state(
                            ui,
                            icons::MAP,
                            "Nenhum mapa ainda",
                            "Crie um mapa a partir de uma imagem do cofre; depois marque pinos, rotas, áreas e rótulos.",
                            p,
                            |ui| {
                                if kit::primary_icon(ui, icons::PLUS, "Criar mapa", p).clicked()
                                {
                                    new_map = true;
                                }
                            },
                        );
                    } else if let Some(vault) = vault {
                        flags.save |= maps_body_ui(ui, p, maps, map_sel, map_edit, vault, caches);
                    }
                } else if worlds.is_empty() {
                    style::empty_state(
                        ui,
                        icons::GLOBE,
                        "Nenhum mundo ainda",
                        "Reúna as notas de geografia, povos, história e magia num só códice.",
                        p,
                        |ui| {
                            if kit::primary_icon(ui, icons::PLUS, "Criar mundo", p).clicked() {
                                new_world = true;
                            }
                        },
                    );
                } else {
                    let wid = world_id.as_deref().unwrap_or("").to_string();
                    let world = data["mundos"]
                        .as_array()
                        .and_then(|a| a.iter().find(|w| w["id"] == wid.as_str()))
                        .cloned()
                        .unwrap_or(Json::Null);
                    let (changed, switched, entry_changed_flag) = world_body_ui(
                        ui,
                        p,
                        data,
                        world_id,
                        &world,
                        &worlds,
                        query,
                        cat,
                        sel_entry,
                        edit_key,
                        edit_text,
                        entry_dirty,
                        codex.as_ref().map(|c| c.as_ref()),
                        &root,
                        &mut flags.select_entry,
                        &mut switch_world,
                        source_form,
                    );
                    world_changed = changed;
                    world_switched = switched;
                    entry_changed = entry_changed_flag;
                }
            }
        }
        if world_changed {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.data_dirty = true;
                ws.world.edited = Some(Instant::now());
                ws.world.sync_dirty();
            }
            flags.save = true;
        }
        if let Some(target) = switch_world {
            // Grava o verbete/edições pendentes antes de trocar de mundo; se
            // o save falhar, permanece no mundo atual com o buffer sujo.
            self.letter_save_world(st);
            let can_switch = st
                .literature
                .workspace
                .as_ref()
                .is_some_and(|ws| !ws.world.entry_dirty);
            if can_switch {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    ws.world.world_id = Some(target);
                    ws.world.sel_entry = None;
                    ws.world.edit_key = None;
                    ws.world.edit_text = None;
                    ws.world.entry_dirty = false;
                    ws.world.codex = None;
                    ws.world.codex_sig.clear();
                    ws.world.sync_dirty();
                }
            }
        } else if world_switched {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.codex = None;
                ws.world.codex_sig.clear();
            }
        }
        if entry_changed {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.edited = Some(Instant::now());
                ws.world.sync_dirty();
            }
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.world.tab = tab;
        }
        if new_world
            && !st.literature.workspace.as_ref().is_some_and(|ws| {
                ws.world.new_world.is_some()
                    || ws.world.source_form.is_some()
                    || ws.world.new_map.is_some()
            })
        {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.new_world = Some(NewWorldForm {
                    name: String::new(),
                    source: String::new(),
                    error: None,
                });
            }
        }
        if new_map
            && !st.literature.workspace.as_ref().is_some_and(|ws| {
                ws.world.new_world.is_some()
                    || ws.world.source_form.is_some()
                    || ws.world.new_map.is_some()
            })
        {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.new_map = Some(NewMapForm {
                    name: String::new(),
                    image: None,
                    filter: String::new(),
                    error: None,
                });
            }
        }
        self.world_dialogs(st, ui.ctx());
        if tab == WorldTab::Maps {
            self.letter_world_sync_map(st, &root);
        }
        if let Some(key) = flags.select_entry {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.sync_dirty();
            }
            self.letter_save_world(st);
            let clean = st
                .literature
                .workspace
                .as_ref()
                .is_some_and(|ws| !ws.world.dirty);
            if clean {
                if let Some(ws) = st.literature.workspace.as_mut() {
                    ws.world.sel_entry = Some(key);
                    ws.world.edit_key = None;
                    ws.world.edit_text = None;
                    ws.world.entry_dirty = false;
                }
            }
        }
        if flags.save {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.sync_dirty();
            }
            self.letter_save_world(st);
        }
    }

    fn world_dialogs(&mut self, st: &mut Studio, ctx: &egui::Context) {
        let p = self.palette;
        // take whichever form is open (only one at a time)
        let form = {
            let Some(ws) = st.literature.workspace.as_mut() else {
                return;
            };
            if ws.world.new_world.is_some() {
                DialogKind::World(ws.world.new_world.take().unwrap())
            } else if ws.world.source_form.is_some() {
                DialogKind::Source(ws.world.source_form.take().unwrap())
            } else if ws.world.new_map.is_some() {
                DialogKind::Map(ws.world.new_map.take().unwrap())
            } else {
                return;
            }
        };
        enum DialogKind {
            World(NewWorldForm),
            Source(SourceForm),
            Map(NewMapForm),
        }
        // O formulário fica acima do resto do workspace e leva o ponteiro
        // consigo: clicar atrás não abre outro diálogo nem mexe no fundo.
        modal_blocker(ctx);
        match form {
            DialogKind::World(mut f) => {
                let mut confirm = false;
                let mut cancel = false;
                kit::scrim(ctx, p);
                egui::Window::new("letter-new-world")
                    .order(egui::Order::Foreground)
                    .title_bar(false)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_width(420.0);
                        ui.label(
                            RichText::new("Novo mundo")
                                .font(kit::serif(21.0))
                                .color(p.text),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new("Nome").size(11.5).color(p.muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut f.name)
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(8, 6)),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Pasta ou nota com as notas do mundo (opcional)")
                                .size(11.5)
                                .color(p.muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut f.source)
                                .hint_text(
                                    RichText::new("ex.: Mundo ou Mundo/Bíblia.md").color(p.faint),
                                )
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(8, 6)),
                        );
                        if let Some(e) = &f.error {
                            ui.add_space(4.0);
                            ui.label(RichText::new(e).size(11.5).color(p.error));
                        }
                        ui.add_space(10.0);
                        let popup = ui.ctx().any_popup_open();
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) && !popup {
                            cancel = true;
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !popup {
                            confirm = true;
                        }
                        ui.horizontal(|ui| {
                            if kit::primary(ui, "Criar mundo", p).clicked() {
                                confirm = true;
                            }
                            if kit::quiet(ui, None, "cancelar", p).clicked() {
                                cancel = true;
                            }
                        });
                    });
                if cancel {
                    return;
                }
                if !confirm {
                    if let Some(ws) = st.literature.workspace.as_mut() {
                        ws.world.new_world = Some(f);
                    }
                    return;
                }
                if f.name.trim().is_empty() {
                    f.error = Some("Dê um nome ao mundo.".into());
                    if let Some(ws) = st.literature.workspace.as_mut() {
                        ws.world.new_world = Some(f);
                    }
                    return;
                }
                if let Some(ws) = st.literature.workspace.as_mut() {
                    ws.world.sync_dirty();
                }
                self.letter_save_world(st);
                if st
                    .literature
                    .workspace
                    .as_ref()
                    .is_some_and(|ws| ws.world.dirty)
                {
                    f.error = Some("salve as edições atuais antes de criar outro mundo.".into());
                    if let Some(ws) = st.literature.workspace.as_mut() {
                        ws.world.new_world = Some(f);
                    }
                    return;
                }
                let raw_src = f.source.trim().to_string();
                let src = if raw_src.is_empty() {
                    String::new()
                } else {
                    match super::letter_safe_rel(&raw_src) {
                        Some(s) => s,
                        None => {
                            f.error = Some("Caminho da fonte inválido: use relativo dentro do cofre, sem '..' ou raiz absoluta.".into());
                            if let Some(ws) = st.literature.workspace.as_mut() {
                                ws.world.new_world = Some(f);
                            }
                            return;
                        }
                    }
                };
                let id = en::uid("w");
                let name = f.name.trim().to_string();
                if let Some(ws) = st.literature.workspace.as_mut() {
                    let n = ws.world.data["mundos"]
                        .as_array()
                        .map(|a| a.len())
                        .unwrap_or(0);
                    let mut w = json!({
                        "id": id,
                        "nome": name,
                        "cor": en::TRAMA_CORES[n % en::TRAMA_CORES.len()],
                        "fontes": []
                    });
                    if !src.is_empty() {
                        let folder = self
                            .vault
                            .as_ref()
                            .is_some_and(|v| v.root.join(&src).is_dir());
                        let kind = if folder { "pasta" } else { "nota" };
                        let label = src.rsplit('/').next().unwrap_or(&src);
                        w["fontes"] = json!([{
                            "id": en::uid("f"),
                            "tipo": kind,
                            "caminho": src,
                            "rotulo": label,
                            "cat": ""
                        }]);
                    }
                    if !ws.world.data["mundos"].is_array() {
                        ws.world.data["mundos"] = json!([]);
                    }
                    ws.world.data["mundos"].as_array_mut().unwrap().push(w);
                    ws.world.world_id = Some(id);
                    ws.world.codex = None;
                    ws.world.codex_sig.clear();
                    ws.world.data_dirty = true;
                    ws.world.edited = Some(Instant::now());
                    ws.world.sync_dirty();
                }
                self.letter_save_world(st);
            }
            DialogKind::Source(mut f) => {
                let suggestions: Vec<(String, bool)> = self
                    .vault
                    .as_ref()
                    .map(|v| {
                        v.files
                            .iter()
                            .filter(|e| e.folder || e.path.to_lowercase().ends_with(".md"))
                            .map(|e| (e.path.clone(), e.folder))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut confirm = false;
                let mut cancel = false;
                kit::scrim(ctx, p);
                egui::Window::new("letter-source")
                    .order(egui::Order::Foreground)
                    .title_bar(false)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_width(460.0);
                        ui.label(
                            RichText::new("Adicionar fonte")
                                .font(kit::serif(21.0))
                                .color(p.text),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new("Rótulo").size(11.5).color(p.muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut f.label)
                                .hint_text(RichText::new("opcional").color(p.faint))
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(8, 6)),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Caminho da pasta ou nota")
                                .size(11.5)
                                .color(p.muted),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut f.path)
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(8, 6)),
                        );
                        ui.add_space(6.0);
                        let r = kit::search_field(ui, &mut f.filter, "Filtrar pastas e notas", p);
                        let needle = f.filter.trim().to_lowercase();
                        let _ = r;
                        egui::ScrollArea::vertical()
                            .max_height(210.0)
                            .show(ui, |ui| {
                                let mut shown = 0;
                                for (path, folder) in &suggestions {
                                    if !needle.is_empty() && !path.to_lowercase().contains(&needle)
                                    {
                                        continue;
                                    }
                                    shown += 1;
                                    if shown > 120 {
                                        break;
                                    }
                                    let icon = if *folder {
                                        icons::FOLDER
                                    } else {
                                        icons::FILE_TEXT
                                    };
                                    if kit::Row::new(path)
                                        .icon(icon)
                                        .selected(f.path == *path)
                                        .show(ui, p)
                                        .clicked()
                                    {
                                        f.path = path.clone();
                                        if f.label.trim().is_empty() {
                                            f.label =
                                                path.rsplit('/').next().unwrap_or(path).to_string();
                                        }
                                    }
                                }
                                if shown == 0 {
                                    ui.label(
                                        RichText::new("Nada encontrado.").size(11.5).color(p.faint),
                                    );
                                }
                            });
                        if let Some(e) = &f.error {
                            ui.add_space(4.0);
                            ui.label(RichText::new(e).size(11.5).color(p.error));
                        }
                        ui.add_space(10.0);
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            cancel = true;
                        }
                        ui.horizontal(|ui| {
                            if kit::primary(ui, "Adicionar", p).clicked() {
                                confirm = true;
                            }
                            if kit::quiet(ui, None, "cancelar", p).clicked() {
                                cancel = true;
                            }
                        });
                    });
                if cancel {
                    return;
                }
                if !confirm {
                    if let Some(ws) = st.literature.workspace.as_mut() {
                        ws.world.source_form = Some(f);
                    }
                    return;
                }
                let raw_path = f.path.trim().trim_matches('/').to_string();
                let Some(path) = super::letter_safe_rel(&raw_path) else {
                    f.error = Some("Caminho inválido: use um caminho relativo dentro do cofre, sem '..' ou raiz absoluta.".into());
                    if let Some(ws) = st.literature.workspace.as_mut() {
                        ws.world.source_form = Some(f);
                    }
                    return;
                };
                let folder = self
                    .vault
                    .as_ref()
                    .is_some_and(|v| v.root.join(&path).is_dir());
                let label = if f.label.trim().is_empty() {
                    path.rsplit('/').next().unwrap_or(&path).to_string()
                } else {
                    f.label.trim().to_string()
                };
                let wid = st
                    .literature
                    .workspace
                    .as_ref()
                    .and_then(|w| w.world.world_id.clone());
                if let Some(ws) = st.literature.workspace.as_mut() {
                    let added = if let Some(w) = wid.and_then(|id| {
                        ws.world.data["mundos"]
                            .as_array_mut()
                            .and_then(|a| a.iter_mut().find(|w| w["id"] == id.as_str()))
                    }) {
                        if !w["fontes"].is_array() {
                            w["fontes"] = json!([]);
                        }
                        w["fontes"].as_array_mut().unwrap().push(json!({
                            "id": en::uid("f"),
                            "tipo": if folder { "pasta" } else { "nota" },
                            "caminho": path,
                            "rotulo": label,
                            "cat": ""
                        }));
                        true
                    } else {
                        false
                    };
                    if added {
                        ws.world.data_dirty = true;
                        ws.world.edited = Some(Instant::now());
                        ws.world.sync_dirty();
                    }
                }
                self.letter_save_world(st);
                if let Some(ws) = st.literature.workspace.as_mut() {
                    // limpa só depois de salvar: letter_save_world precisa do
                    // códice para gravar um verbete pendente antes do mapa.
                    ws.world.codex = None;
                    ws.world.codex_sig.clear();
                }
            }
            DialogKind::Map(mut f) => {
                let images: Vec<String> = self
                    .vault
                    .as_ref()
                    .and_then(|v| {
                        let ix = v.index.read().ok()?;
                        let mut list: Vec<String> = ix
                            .file_paths()
                            .filter(|p| image_path(p.as_str()))
                            .cloned()
                            .collect();
                        list.sort();
                        Some(list)
                    })
                    .unwrap_or_default();
                let mut confirm = false;
                let mut cancel = false;
                kit::scrim(ctx, p);
                egui::Window::new("letter-new-map")
                    .order(egui::Order::Foreground)
                    .title_bar(false)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_width(460.0);
                        ui.label(RichText::new("Novo mapa").font(kit::serif(21.0)).color(p.text));
                        ui.add_space(6.0);
                        ui.label(RichText::new("Nome").size(11.5).color(p.muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut f.name)
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(8, 6)),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new("Imagem base (opcional)").size(11.5).color(p.muted));
                        if let Some(img) = f.image.clone() {
                            ui.horizontal(|ui| {
                                ui.label(kit::icon(icons::IMAGE, 13.0).color(p.muted));
                                ui.label(RichText::new(img).color(p.text));
                                if kit::quiet(ui, None, "trocar", p).clicked() {
                                    f.image = None;
                                }
                            });
                        }
                        let needle = f.filter.trim().to_lowercase();
                        let _ = kit::search_field(ui, &mut f.filter, "Filtrar imagens do cofre", p);
                        egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                            let mut shown = 0;
                            for img in &images {
                                if !needle.is_empty() && !img.to_lowercase().contains(&needle) {
                                    continue;
                                }
                                shown += 1;
                                if shown > 120 {
                                    break;
                                }
                                if kit::Row::new(img)
                                    .icon(icons::IMAGE)
                                    .selected(f.image.as_deref() == Some(img.as_str()))
                                    .show(ui, p)
                                    .clicked()
                                {
                                    f.image = Some(img.clone());
                                    if f.name.trim().is_empty() {
                                        let stem = img.rsplit('/').next().unwrap_or(img);
                                        let stem = stem.rsplit_once('.').map(|x| x.0).unwrap_or(stem);
                                        f.name = stem.replace(['_', '-'], " ");
                                    }
                                }
                            }
                            if images.is_empty() {
                                ui.label(
                                    RichText::new("Nenhuma imagem no cofre; o mapa pode começar em branco.")
                                        .size(11.5)
                                        .color(p.faint),
                                );
                            }
                        });
                        if let Some(e) = &f.error {
                            ui.add_space(4.0);
                            ui.label(RichText::new(e).size(11.5).color(p.error));
                        }
                        ui.add_space(10.0);
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            cancel = true;
                        }
                        ui.horizontal(|ui| {
                            if kit::primary(ui, "Criar mapa", p).clicked() {
                                confirm = true;
                            }
                            if kit::quiet(ui, None, "cancelar", p).clicked() {
                                cancel = true;
                            }
                        });
                    });
                if cancel {
                    return;
                }
                if !confirm {
                    if let Some(ws) = st.literature.workspace.as_mut() {
                        ws.world.new_map = Some(f);
                    }
                    return;
                }
                if f.name.trim().is_empty() {
                    f.error = Some("Dê um nome ao mapa.".into());
                    if let Some(ws) = st.literature.workspace.as_mut() {
                        ws.world.new_map = Some(f);
                    }
                    return;
                }
                match self.letter_create_map(st, &f.name, f.image.as_deref().unwrap_or("")) {
                    Ok(path) => {
                        if let Some(ws) = st.literature.workspace.as_mut() {
                            ws.world.tab = WorldTab::Maps;
                            ws.world.maps = None;
                            ws.world.map_sel = Some(path.clone());
                            ws.world.map_edit = None;
                        }
                        st.toast = Some(format!("Mapa criado em {path}"));
                    }
                    Err(e) => {
                        f.error = Some(e);
                        if let Some(ws) = st.literature.workspace.as_mut() {
                            ws.world.new_map = Some(f);
                        }
                    }
                }
            }
        }
    }

    fn letter_world_sync_map(&mut self, st: &mut Studio, root: &Path) {
        let (target, cur) = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            let list = ws.world.maps.as_ref();
            let explicit = ws.world.map_sel.clone();
            let target = match (&explicit, list) {
                (Some(s), Some(l)) if !l.is_empty() && !l.iter().any(|(p, _)| p == s) => {
                    l.first().map(|(p, _)| p.clone())
                }
                (Some(s), _) => Some(s.clone()),
                (None, Some(l)) => l.first().map(|(p, _)| p.clone()),
                (None, None) => None,
            };
            (target, ws.world.map_edit.as_ref().map(|m| m.path.clone()))
        };
        if target == cur {
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.map_sel = target;
            }
            return;
        }
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.world.sync_dirty();
        }
        self.letter_save_world(st);
        let clean = st
            .literature
            .workspace
            .as_ref()
            .is_some_and(|ws| !ws.world.dirty);
        if !clean {
            return;
        }
        if let Some(ws) = st.literature.workspace.as_mut() {
            ws.world.map_sel = target.clone();
            ws.world.map_edit = None;
        }
        if let Some(sel) = target {
            let data = ma::load(root, &sel);
            if let Some(ws) = st.literature.workspace.as_mut() {
                ws.world.map_sel = Some(sel.clone());
                ws.world.map_edit = Some(MapEdit {
                    path: sel,
                    data,
                    dirty: false,
                    edited: None,
                    sel_layer: None,
                    add_pin: false,
                });
                ws.world.sync_dirty();
            }
        }
    }

    fn letter_create_map(
        &mut self,
        st: &mut Studio,
        name: &str,
        image: &str,
    ) -> Result<String, String> {
        let root = self
            .vault
            .as_ref()
            .map(|v| v.root.clone())
            .ok_or_else(|| "Cofre fechado.".to_string())?;
        let home_path = st
            .literature
            .workspace
            .as_ref()
            .and_then(|w| w.world.home.clone())
            .or_else(|| st.literature.workspace.as_ref().map(|w| w.book.clone()));
        let Some(home_path) = home_path else {
            return Err("Nenhum livro aberto.".into());
        };
        let Some((home_book, _)) = self.letter_book(&home_path) else {
            return Err("Livro do mundo não encontrado.".into());
        };
        let res = {
            let Some(v) = self.vault.as_ref() else {
                return Err("Cofre fechado.".into());
            };
            let ix = v.index.read().map_err(|e| e.to_string())?;
            ma::create(&root, &ix, &home_book, name, image, None)
        };
        let path = res?;
        self.letter_written(std::slice::from_ref(&path));
        Ok(path)
    }
}

fn modal_blocker(ctx: &egui::Context) {
    let screen = ctx.input(|i| i.viewport_rect());
    egui::Area::new(egui::Id::unique("letter-world-modal-block"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
        });
}

impl WorldState {
    fn sync_dirty(&mut self) {
        let map_dirty = self.map_edit.as_ref().is_some_and(|m| m.dirty);
        self.dirty = self.data_dirty || self.entry_dirty || map_dirty;
    }

    pub(super) fn has_dialog(&self) -> bool {
        self.new_world.is_some() || self.source_form.is_some() || self.new_map.is_some()
    }
}

#[allow(clippy::too_many_arguments)]
fn world_body_ui(
    ui: &mut egui::Ui,
    p: Palette,
    data: &mut Json,
    world_id: &mut Option<String>,
    world: &Json,
    worlds: &[(String, String, String)],
    query: &mut String,
    cat: &mut String,
    sel_entry: &mut Option<String>,
    edit_key: &mut Option<String>,
    edit_text: &mut Option<String>,
    entry_dirty: &mut bool,
    codex: Option<&Codex>,
    _root: &Path,
    pending_select: &mut Option<String>,
    switch_to: &mut Option<String>,
    source_form: &mut Option<SourceForm>,
) -> (bool, bool, bool) {
    let mut changed_data = false;
    let mut text_changed = false;
    let wid = world_id.as_deref().unwrap_or("").to_string();
    let mut switched = false;
    // world switch + sources
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (id, name, color) in worlds {
            let on = world_id.as_deref() == Some(id.as_str());
            if trama_chip(ui, name, color, on, p).clicked() && !on {
                *switch_to = Some(id.clone());
                switched = true;
            }
        }
    });
    if switched {
        return (false, true, false);
    }
    // sources
    let sources: Vec<Json> = world["fontes"].as_array().cloned().unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        ui.label(RichText::new("fontes").size(10.5).color(p.faint));
        if sources.is_empty() {
            ui.label(RichText::new("nenhuma ainda").size(11.0).color(p.faint));
        }
        let mut remove: Option<String> = None;
        for s in &sources {
            let path = str_of(s, "caminho");
            let label = str_of(s, "rotulo");
            let label = if label.is_empty() { path } else { label };
            let icon = if s["tipo"] == "pasta" {
                icons::FOLDER
            } else {
                icons::FILE_TEXT
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.label(kit::icon(icon, 11.0).color(p.faint));
                ui.label(RichText::new(label).size(11.5).color(p.muted));
                if kit::icon_button_sized(ui, icons::X, "Remover fonte", false, p, 22.0, 10.0)
                    .clicked()
                {
                    remove = Some(str_of(s, "id").to_string());
                }
            });
        }
        if source_form.is_none() && kit::quiet(ui, Some(icons::PLUS), "fonte", p).clicked() {
            *source_form = Some(SourceForm {
                filter: String::new(),
                path: String::new(),
                label: String::new(),
                error: None,
            });
        }
        if let Some(id) = remove {
            if let Some(arr) = data["mundos"].as_array_mut() {
                if let Some(w) = arr.iter_mut().find(|w| w["id"] == wid.as_str()) {
                    if let Some(list) = w["fontes"].as_array_mut() {
                        list.retain(|s| str_of(s, "id") != id);
                    }
                    changed_data = true;
                }
            }
        }
    });
    ui.add_space(8.0);
    let avail_h = ui.available_height().max(200.0);
    let entries: Vec<&mu::Entry> = codex
        .map(|c| {
            c.entries
                .iter()
                .filter(|e| !e.legado && (cat.as_str() == "tudo" || e.cat == cat.as_str()))
                .filter(|e| {
                    let q = query.trim().to_lowercase();
                    q.is_empty()
                        || e.titulo.to_lowercase().contains(&q)
                        || e.snippet.to_lowercase().contains(&q)
                })
                .collect()
        })
        .unwrap_or_default();
    let total_entries = codex
        .map(|c| c.entries.iter().filter(|e| !e.legado).count())
        .unwrap_or(0);
    let total_words: usize = codex
        .map(|c| {
            c.entries
                .iter()
                .filter(|e| !e.legado && e.parent.is_none())
                .map(|e| e.words)
                .sum()
        })
        .unwrap_or(0);
    ui.horizontal_top(|ui| {
        // ── entries list ───────────────────────────────────────────────────
        let side_w = 278.0f32.min(ui.available_width() * 0.38);
        ui.allocate_ui_with_layout(
            vec2(side_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(side_w);
                kit::search_field(ui, query, "Buscar verbete", p);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("categoria").size(10.5).color(p.faint));
                    let cur_name = if cat.as_str() == "tudo" {
                        "Todas".to_string()
                    } else {
                        mu::cat_name(cat.as_str()).to_string()
                    };
                    egui::ComboBox::from_id_salt("letter-world-cat")
                        .width(150.0)
                        .selected_text(cur_name)
                        .show_ui(ui, |ui| {
                            if ui.selectable_value(cat, "tudo".to_string(), "Todas").clicked() {}
                            for (k, name, _) in mu::CATS.iter() {
                                if ui
                                    .selectable_value(cat, (*k).to_string(), *name)
                                    .clicked()
                                {}
                            }
                        });
                });
                ui.add_space(4.0);
                if codex.is_none() || total_entries == 0 {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(if codex.is_none() {
                                "Escolha ou crie um mundo."
                            } else if sources.is_empty() {
                                "Adicione uma fonte: a pasta ou as notas onde o mundo está escrito."
                            } else {
                                "Nenhum verbete encontrado."
                            })
                            .size(12.0)
                            .color(p.muted),
                        );
                    });
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("letter-world-entries")
                        .auto_shrink([false, false])
                        .max_height(avail_h - 100.0)
                        .show(ui, |ui| {
                            for (i, e) in entries.iter().enumerate() {
                                let on = sel_entry.as_deref() == Some(e.key.as_str());
                                let label = if e.parent.is_some() {
                                    format!("  · {}", e.titulo)
                                } else {
                                    e.titulo.clone()
                                };
                                let r = kit::Row::new(&label)
                                    .icon(crate::sc::mundo_ui::cat_icon(&e.cat))
                                    .selected(on)
                                    .show(ui, p);
                                if r.clicked() {
                                    *pending_select = Some(e.key.clone());
                                }
                                let _ = i;
                            }
                        });
                    ui.label(
                        RichText::new(format!(
                            "{} verbetes · {} palavras",
                            total_entries,
                            techne_core::scriptorium::fmt_n(total_words as i64)
                        ))
                        .size(10.5)
                        .color(p.faint),
                    );
                }
            },
        );
        let r = ui.available_rect_before_wrap();
        ui.painter().vline(
            r.left() - 10.0,
            r.y_range(),
            Stroke::new(1.0_f32, p.border),
        );
        ui.add_space(20.0);

        // ── reader / editor ────────────────────────────────────────────────
        ui.vertical(|ui| {
            let entry = sel_entry
                .as_deref()
                .and_then(|k| codex.and_then(|c| c.get(k)));
            let Some(entry) = entry else {
                style::empty_state(
                    ui,
                    icons::BOOK_OPEN,
                    if worlds.is_empty() {
                        "Crie um mundo"
                    } else {
                        "Escolha um verbete"
                    },
                    "As notas continuam onde estão; o mundo só as organiza e permite editá-las aqui.",
                    p,
                    |_ui| {},
                );
                return;
            };
            let heading = entry
                .parent
                .as_ref()
                .and_then(|k| codex.and_then(|c| c.get(k)))
                .map(|p| p.titulo.clone());
            if let Some(h) = heading {
                ui.label(RichText::new(h).size(11.0).color(p.faint));
            }
            ui.label(
                RichText::new(&entry.titulo)
                    .font(kit::serif(23.0))
                    .color(p.text),
            );
            ui.horizontal(|ui| {
                ui.label(
                    kit::icon(crate::sc::mundo_ui::cat_icon(&entry.cat), 11.0)
                        .color(p.faint),
                );
                ui.label(RichText::new(mu::cat_name(&entry.cat)).size(11.0).color(p.faint));
                ui.label(RichText::new("·").color(p.faint));
                ui.label(
                    RichText::new(format!("{} · linhas {}-{}", entry.path, entry.line + 1, entry.end))
                        .size(10.5)
                        .color(p.faint),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    style::save_state(ui, *entry_dirty, p);
                });
            });
            ui.add_space(6.0);
            let text = edit_text.get_or_insert_with(String::new);
            egui::ScrollArea::vertical()
                .id_salt(("letter-world-reader", &entry.key))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let changed = ui
                        .add(
                            egui::TextEdit::multiline(text)
                                .desired_width(f32::INFINITY)
                                .desired_rows(18)
                                .margin(egui::Margin::symmetric(0, 4)),
                        )
                        .changed();
                    if changed {
                        *entry_dirty = true;
                        text_changed = true;
                    }
                    ui.add_space(8.0);
                    style::hints(
                        ui,
                        &[
                            ("editar", "reescreve este trecho da nota"),
                            ("esc", "estante"),
                        ],
                        p,
                    );
                });
        });
    });
    (changed_data, false, text_changed)
}

/// Remove fontes com caminho fora do cofre que possam ter vindo de um
/// `Mundo.md` antigo/manual. Devolve quantas foram removidas.
fn prune_unsafe_sources(data: &mut Json) -> usize {
    let mut removed = 0usize;
    if let Some(mundos) = data["mundos"].as_array_mut() {
        for w in mundos {
            if let Some(fontes) = w["fontes"].as_array_mut() {
                let before = fontes.len();
                fontes.retain(|f| {
                    let p = f["caminho"].as_str().unwrap_or("");
                    super::letter_safe_rel(p).is_some()
                });
                removed += before.saturating_sub(fontes.len());
            }
        }
    }
    removed
}

fn trama_chip(
    ui: &mut egui::Ui,
    name: &str,
    color: &str,
    active: bool,
    p: Palette,
) -> egui::Response {
    let g = ui.fonts_mut(|f| {
        f.layout_no_wrap(name.to_string(), egui::FontId::proportional(12.5), p.text)
    });
    let (rect, r) =
        ui.allocate_exact_size(vec2((g.size().x + 34.0).min(240.0), 30.0), Sense::click());
    let fill = if active {
        p.accent_soft
    } else if r.is_pointer_button_down_on() {
        p.accent_soft
    } else if r.hovered() {
        p.bg_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 7.0, fill);
    let dot = style::hex_color(color).unwrap_or(p.muted);
    ui.painter()
        .circle_filled(pos2(rect.left() + 12.0, rect.center().y), 3.5, dot);
    let g = crate::sc::enredo_ui::truncated(
        ui,
        name,
        egui::FontId::proportional(12.5),
        p.text,
        rect.width() - 26.0,
    );
    ui.painter().galley(
        pos2(rect.left() + 22.0, rect.center().y - g.size().y / 2.0),
        g,
        p.text,
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

#[allow(clippy::too_many_arguments)]
fn maps_body_ui(
    ui: &mut egui::Ui,
    p: Palette,
    maps: &mut Option<Vec<(String, Json)>>,
    map_sel: &mut Option<String>,
    map_edit: &mut Option<MapEdit>,
    vault: &Vault,
    caches: &mut Caches,
) -> bool {
    let mut save = false;
    let list = maps.as_ref().cloned().unwrap_or_default();
    if list.is_empty() {
        return save;
    }
    let avail_h = ui.available_height().max(200.0);
    ui.horizontal_top(|ui| {
        let side_w = 226.0f32.min(ui.available_width() * 0.3);
        ui.allocate_ui_with_layout(
            vec2(side_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(side_w);
                ui.label(RichText::new("mapas").font(kit::medium(13.0)).color(p.text));
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("letter-maps-list")
                    .auto_shrink([false, false])
                    .max_height(avail_h)
                    .show(ui, |ui| {
                        for (path, d) in &list {
                            let name = path
                                .rsplit('/')
                                .next()
                                .unwrap_or(path)
                                .trim_end_matches(".md")
                                .to_string();
                            let pins = d["camadas"]
                                .as_array()
                                .map(|a| a.iter().filter(|l| l["t"] == "pino").count())
                                .unwrap_or(0);
                            let on = map_sel.as_deref() == Some(path.as_str());
                            let row = kit::Row::new(&name)
                                .icon(icons::MAP)
                                .selected(on)
                                .trailing(format!("{pins} pinos"));
                            if row.show(ui, p).clicked() && !on {
                                *map_sel = Some(path.clone());
                            }
                        }
                    });
            },
        );
        let r = ui.available_rect_before_wrap();
        ui.painter()
            .vline(r.left() - 10.0, r.y_range(), Stroke::new(1.0_f32, p.border));
        ui.add_space(18.0);
        ui.vertical(|ui| {
            let Some(edit) = map_edit.as_mut() else {
                style::empty_state(
                    ui,
                    icons::MAP_PIN,
                    "Selecione um mapa",
                    "Escolha um mapa na lista ao lado.",
                    p,
                    |_ui| {},
                );
                return;
            };
            let map_name = edit
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&edit.path)
                .trim_end_matches(".md")
                .to_string();
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        RichText::new(&map_name)
                            .font(kit::serif(20.0))
                            .color(p.text),
                    );
                    let img = str_of(&edit.data, "imagem");
                    ui.label(
                        RichText::new(if img.is_empty() {
                            "mapa sem imagem base".to_string()
                        } else {
                            format!("imagem: {img}")
                        })
                        .size(11.0)
                        .color(p.faint),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    style::save_state(ui, edit.dirty || save, p);
                    let r = if edit.add_pin {
                        kit::primary_icon(ui, icons::MAP_PIN, "pino armado", p)
                    } else {
                        kit::button(ui, Some(icons::MAP_PIN), "Adicionar pino", p)
                    };
                    if r.on_hover_text("Clique no mapa para posicionar o pino")
                        .clicked()
                    {
                        edit.add_pin = !edit.add_pin;
                    }
                });
            });
            ui.add_space(6.0);
            let canvas_h = (ui.available_height() - 12.0).max(200.0);
            let inspector_w = if ui.available_width() > 640.0 {
                236.0
            } else {
                0.0
            };
            ui.horizontal_top(|ui| {
                let canvas_w = (ui.available_width()
                    - inspector_w
                    - if inspector_w > 0.0 { 12.0 } else { 0.0 })
                .max(240.0);
                let (rect, resp) = ui.allocate_exact_size(vec2(canvas_w, canvas_h), Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 3.0, p.bg_secondary);
                painter.rect_stroke(
                    rect,
                    3.0,
                    Stroke::new(1.0_f32, p.border),
                    egui::StrokeKind::Inside,
                );
                let img_rel = str_of(&edit.data, "imagem").to_string();
                let (tex, isz) = if img_rel.is_empty() {
                    (None, vec2(16.0, 10.0))
                } else {
                    match host::image(ui.ctx(), vault, caches, &img_rel, &edit.path) {
                        Some((t, s)) => (Some(t), s),
                        None => (None, vec2(16.0, 10.0)),
                    }
                };
                let pad = 16.0;
                let fit_w = (rect.width() - 2.0 * pad).max(40.0);
                let fit_h = (rect.height() - 2.0 * pad).max(40.0);
                let scale = (fit_w / isz.x.max(1.0)).min(fit_h / isz.y.max(1.0));
                let map_size = vec2(isz.x * scale, isz.y * scale);
                let map_rect = egui::Rect::from_center_size(rect.center(), map_size);
                if let Some(t) = tex {
                    painter.image(
                        t,
                        map_rect,
                        egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    painter.rect_filled(map_rect, 2.0, if p.dark { p.bg } else { style::paper() });
                    painter.text(
                        map_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "sem imagem base",
                        egui::FontId::proportional(11.0),
                        p.faint,
                    );
                }
                painter.rect_stroke(
                    map_rect,
                    2.0,
                    Stroke::new(1.0_f32, p.border_strong),
                    egui::StrokeKind::Inside,
                );
                let to_pos = |x: f64, y: f64| -> egui::Pos2 {
                    pos2(
                        map_rect.left() + (x as f32 / 100.0) * map_rect.width(),
                        map_rect.top() + (y as f32 / 100.0) * map_rect.height(),
                    )
                };
                let layers = edit.data["camadas"].as_array().cloned().unwrap_or_default();
                for l in &layers {
                    let id = str_of(l, "id").to_string();
                    let sel = edit.sel_layer.as_deref() == Some(id.as_str());
                    let color = style::hex_color(str_of(l, "cor")).unwrap_or(p.text);
                    match str_of(l, "t") {
                        "area" => {
                            let pts: Vec<egui::Pos2> = l["pts"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|q| {
                                    let x = q.get(0)?.as_f64()?;
                                    let y = q.get(1)?.as_f64()?;
                                    Some(to_pos(x, y))
                                })
                                .collect();
                            if pts.len() >= 3 {
                                let fill = Color32::from_rgba_unmultiplied(
                                    color.r(),
                                    color.g(),
                                    color.b(),
                                    54,
                                );
                                painter.add(egui::Shape::convex_polygon(
                                    pts.clone(),
                                    fill,
                                    Stroke::new(if sel { 2.0 } else { 1.0 }, color),
                                ));
                            }
                        }
                        "rota" => {
                            let pts: Vec<egui::Pos2> = l["pts"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|q| {
                                    let x = q.get(0)?.as_f64()?;
                                    let y = q.get(1)?.as_f64()?;
                                    Some(to_pos(x, y))
                                })
                                .collect();
                            if pts.len() >= 2 {
                                if sel {
                                    painter.add(egui::Shape::line(
                                        pts.clone(),
                                        Stroke::new(5.0, p.accent_strong),
                                    ));
                                }
                                painter.add(egui::Shape::line(pts, Stroke::new(2.0, color)));
                            }
                        }
                        "rotulo" => {
                            let pos = to_pos(
                                l["x"].as_f64().unwrap_or(50.0),
                                l["y"].as_f64().unwrap_or(50.0),
                            );
                            let fs = (l["tam"].as_f64().unwrap_or(1.6) as f32 * map_rect.width()
                                / 100.0)
                                .clamp(10.0, 28.0);
                            painter.text(
                                pos,
                                egui::Align2::CENTER_CENTER,
                                str_of(l, "texto"),
                                kit::serif(fs),
                                color,
                            );
                        }
                        "pino" => {
                            let pos = to_pos(
                                l["x"].as_f64().unwrap_or(50.0),
                                l["y"].as_f64().unwrap_or(50.0),
                            );
                            let r = if sel { 8.0 } else { 6.0 };
                            painter.circle_filled(pos, r, color);
                            painter.circle_stroke(pos, r, Stroke::new(1.5, style::paper()));
                            let label = str_of(l, "rotulo");
                            if !label.is_empty() {
                                let g = crate::sc::enredo_ui::truncated(
                                    ui,
                                    label,
                                    kit::medium(11.0),
                                    p.text,
                                    140.0,
                                );
                                let bg = egui::Rect::from_min_size(
                                    pos + vec2(9.0, -7.0),
                                    g.size() + vec2(6.0, 4.0),
                                );
                                painter.rect_filled(
                                    bg,
                                    2.0,
                                    Color32::from_rgba_unmultiplied(
                                        p.bg.r(),
                                        p.bg.g(),
                                        p.bg.b(),
                                        220,
                                    ),
                                );
                                painter.galley(pos + vec2(12.0, -5.0), g, p.text);
                            }
                        }
                        "carimbo" => {
                            let pos = to_pos(
                                l["x"].as_f64().unwrap_or(50.0),
                                l["y"].as_f64().unwrap_or(50.0),
                            );
                            painter.text(
                                pos,
                                egui::Align2::CENTER_CENTER,
                                icons::TREES,
                                kit::icon_font(15.0),
                                color,
                            );
                        }
                        _ => {}
                    }
                }
                if resp.clicked() && edit.add_pin {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        if map_rect.contains(pos) {
                            let x = ((pos.x - map_rect.left()) / map_rect.width() * 100.0) as f64;
                            let y = ((pos.y - map_rect.top()) / map_rect.height() * 100.0) as f64;
                            let id = en::uid("l");
                            edit.data["camadas"].as_array_mut().unwrap().push(json!({
                                "id": id,
                                "t": "pino",
                                "x": x,
                                "y": y,
                                "rotulo": "",
                                "cor": ma::PIN
                            }));
                            edit.sel_layer = Some(id);
                            edit.add_pin = false;
                            changed = true;
                        }
                    }
                }
                if inspector_w > 0.0 {
                    ui.add_space(12.0);
                    ui.allocate_ui_with_layout(
                        vec2(inspector_w, canvas_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(inspector_w);
                            ui.label(
                                RichText::new("camadas")
                                    .font(kit::medium(12.5))
                                    .color(p.text),
                            );
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical()
                                .id_salt("letter-map-layers")
                                .auto_shrink([false, false])
                                .max_height(160.0)
                                .show(ui, |ui| {
                                    for (i, l) in layers.iter().enumerate() {
                                        let id = str_of(l, "id").to_string();
                                        let label = match str_of(l, "t") {
                                            "pino" => {
                                                let n = str_of(l, "rotulo");
                                                if n.is_empty() {
                                                    "pino".into()
                                                } else {
                                                    format!("pino · {n}")
                                                }
                                            }
                                            "rotulo" => format!("rótulo · {}", str_of(l, "texto")),
                                            "rota" => "rota".into(),
                                            "area" => "área".into(),
                                            "carimbo" => {
                                                format!("carimbo · {}", str_of(l, "stamp"))
                                            }
                                            other => other.to_string(),
                                        };
                                        let on = edit.sel_layer.as_deref() == Some(id.as_str());
                                        if kit::Row::new(&label)
                                            .icon(icons::LAYERS)
                                            .selected(on)
                                            .show(ui, p)
                                            .clicked()
                                        {
                                            edit.sel_layer = Some(id.clone());
                                        }
                                        let _ = i;
                                    }
                                });
                            if let Some(id) = edit.sel_layer.clone() {
                                if let Some(i) = edit.data["camadas"]
                                    .as_array()
                                    .and_then(|a| a.iter().position(|l| l["id"] == id.as_str()))
                                {
                                    ui.add_space(8.0);
                                    kit::hairline(ui, p);
                                    ui.add_space(6.0);
                                    let layer_type =
                                        str_of(&edit.data["camadas"][i], "t").to_string();
                                    match layer_type.as_str() {
                                        "pino" => {
                                            let mut label =
                                                str_of(&edit.data["camadas"][i], "rotulo")
                                                    .to_string();
                                            ui.label(
                                                RichText::new("Rótulo do pino")
                                                    .size(11.0)
                                                    .color(p.muted),
                                            );
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(&mut label)
                                                        .desired_width(f32::INFINITY)
                                                        .margin(egui::Margin::symmetric(7, 5)),
                                                )
                                                .changed()
                                            {
                                                edit.data["camadas"][i]["rotulo"] = json!(label);
                                                changed = true;
                                            }
                                        }
                                        "rotulo" => {
                                            let mut label =
                                                str_of(&edit.data["camadas"][i], "texto")
                                                    .to_string();
                                            ui.label(
                                                RichText::new("Texto").size(11.0).color(p.muted),
                                            );
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(&mut label)
                                                        .desired_width(f32::INFINITY)
                                                        .margin(egui::Margin::symmetric(7, 5)),
                                                )
                                                .changed()
                                            {
                                                edit.data["camadas"][i]["texto"] = json!(label);
                                                changed = true;
                                            }
                                        }
                                        "rota" | "area" => {
                                            let mut label =
                                                str_of(&edit.data["camadas"][i], "rotulo")
                                                    .to_string();
                                            ui.label(
                                                RichText::new("Rótulo").size(11.0).color(p.muted),
                                            );
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(&mut label)
                                                        .desired_width(f32::INFINITY)
                                                        .margin(egui::Margin::symmetric(7, 5)),
                                                )
                                                .changed()
                                            {
                                                edit.data["camadas"][i]["rotulo"] = json!(label);
                                                changed = true;
                                            }
                                        }
                                        _ => {}
                                    }
                                    ui.add_space(8.0);
                                    if kit::button(ui, Some(icons::TRASH_2), "Remover camada", p)
                                        .clicked()
                                    {
                                        edit.data["camadas"].as_array_mut().unwrap().remove(i);
                                        edit.sel_layer = None;
                                        changed = true;
                                    }
                                }
                            }
                        },
                    );
                }
            });
            if changed {
                edit.dirty = true;
                edit.edited = Some(Instant::now());
                save = true;
            }
        });
    });
    save
}
