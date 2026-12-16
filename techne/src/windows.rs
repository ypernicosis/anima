#![allow(dead_code)] // janela destacada (multi-janela) ainda não ligada na UI
//! Windows of their own: a tab (a note, a storyboard, a book, a view) can
//! leave the main window and live in a native OS window, like Obsidian's
//! "Open in new window". The tab keeps being saved, follows the vault, comes
//! back by its button, and is saved and closed with its window.

use crate::app::{App, Mode, Tab};
use crate::icons;
use crate::kit;
use eframe::egui::{self, KeyboardShortcut, Key, Modifiers, Sense};

/// A tab detached from the main window. `key` is the tab's uid: one window
/// per tab, and the egui viewport is named after it.
pub struct NoteWindow {
    pub key: u64,
    pub tab: Option<Tab>,
    pub size: [f32; 2],
    pub pos: Option<[f32; 2]>,
    /// The first frame: the new window asks for the focus once.
    pub first: bool,
}

impl NoteWindow {
    pub fn new(tab: Tab) -> NoteWindow {
        NoteWindow { key: tab.uid, tab: Some(tab), size: [980.0, 760.0], pos: None, first: true }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Decision {
    /// Back into the tab bar of the main window.
    Dock,
    /// Close the tab (after saving it).
    Close,
}

fn viewport_id(key: u64) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("ateliet-window", key))
}

fn restore_active(app: &mut App, uid: Option<u64>) {
    app.active = uid.and_then(|u| app.tabs.iter().position(|t| t.uid == u)).unwrap_or_else(|| app.tabs.len().saturating_sub(1));
}

/// Draws every detached window. Called once per root frame, before the main
/// window's UI: what happens in a window (a link, a new note) is then seen by
/// the main window in the same frame.
pub fn show(app: &mut App, ctx: &egui::Context) {
    let mut i = 0;
    while i < app.windows.len() {
        let key = app.windows[i].key;
        show_one(app, ctx, i);
        // a window that stayed keeps its place; a removed one lets the next
        // take its index
        if app.windows.get(i).is_some_and(|w| w.key == key) {
            i += 1;
        }
    }
}

fn show_one(app: &mut App, ctx: &egui::Context, wi: usize) {
    let key = app.windows[wi].key;
    let first = app.windows[wi].first;
    let Some(tab) = app.windows[wi].tab.take() else {
        app.windows.remove(wi);
        return;
    };
    let uid = tab.uid;
    let title = format!("{}{} — Techne", tab.title(), if tab.dirty() { " •" } else { "" });
    let mut builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_app_id("ateliet")
        .with_min_inner_size([420.0, 300.0]);
    if first {
        // only when the window is created: the user's resize and move win
        builder = builder.with_inner_size(app.windows[wi].size);
        if let Some(pos) = app.windows[wi].pos {
            builder = builder.with_position(pos);
        }
    }
    if let Some(icon) = app.icon.clone() {
        builder = builder.with_icon(icon);
    }

    // The tab goes among `tabs` for the drawing: the note editor, panes and
    // commands work on the tab in use. It is put back in the window after.
    let prev_uid = app.tabs.get(app.active).map(|t| t.uid);
    app.tabs.push(tab);
    let idx = app.tabs.len() - 1;
    let tabs_before = app.tabs.len();
    app.active = idx;
    app.window_in_flight = Some(uid);
    let id = viewport_id(key);
    let (decision, inner, outer) = ctx.show_viewport_immediate(id, builder, |c, class| {
        if class == egui::ViewportClass::Root {
            // no native windows on this backend: the tab comes back
            return (Some(Decision::Dock), None, None);
        }
        let (inner, outer) = c.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect));
        (window_ui(app, c, idx, uid), inner, outer)
    });
    app.window_in_flight = None;
    if first {
        if let Some(w) = app.windows.get_mut(wi).filter(|w| w.key == key) {
            w.first = false;
        }
        // the new window comes to the front, as its own app window would
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    // where the user left the window, for the next session
    if let Some(w) = app.windows.get_mut(wi).filter(|w| w.key == key) {
        if let Some(r) = inner {
            w.size = [r.width(), r.height()];
        }
        if let Some(r) = outer {
            w.pos = Some([r.min.x, r.min.y]);
        }
    }

    let Some(now) = app.tabs.iter().position(|t| t.uid == uid) else {
        // something else closed the tab
        app.windows.retain(|w| w.key != key);
        restore_active(app, prev_uid);
        app.save_session();
        return;
    };
    // a link followed in the window opened (or focused) a note in the main window
    let opened = app.tabs.len() > tabs_before;
    let focus_uid = app.tabs.get(app.active).map(|t| t.uid).filter(|u| *u != uid);

    match decision {
        None => {
            let tab = app.tabs.remove(now);
            if let Some(w) = app.windows.iter_mut().find(|w| w.key == key) {
                w.tab = Some(tab);
            }
            if opened {
                app.active = app.tabs.len().saturating_sub(1);
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            } else if let Some(u) = focus_uid {
                restore_active(app, Some(u));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            } else {
                restore_active(app, prev_uid);
            }
        }
        Some(Decision::Dock) => {
            app.active = now;
            app.windows.retain(|w| w.key != key);
            app.fix_panes();
            app.save_tab(now);
            app.save_session();
            ctx.request_repaint();
        }
        Some(Decision::Close) => {
            app.active = now;
            app.save_tab(now);
            if app.tabs.get(now).is_some_and(Tab::dirty) {
                // The note did not save: keep the window and its text.
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::CancelClose);
                let tab = app.tabs.remove(now);
                if let Some(w) = app.windows.iter_mut().find(|w| w.key == key) {
                    w.tab = Some(tab);
                }
                restore_active(app, prev_uid);
                app.toast("Não foi possível salvar a nota; a janela continua aberta.");
            } else {
                app.tabs.remove(now);
                app.windows.retain(|w| w.key != key);
                restore_active(app, prev_uid);
                app.save_session();
            }
        }
    }
}

fn window_ui(app: &mut App, ctx: &egui::Context, idx: usize, uid: u64) -> Option<Decision> {
    let p = app.palette;
    // pictures dropped from the Finder, and pasted ones, land in this note
    app.drops_and_paste(ctx);
    let mut decision = ctx.input(|i| i.viewport().close_requested()).then_some(Decision::Close);
    let (title, dirty) = {
        let t = &app.tabs[idx];
        (t.title(), t.dirty())
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{title}{} — Techne", if dirty { " •" } else { "" })));

    // The usual shortcuts, on this window's tab. The main window's shortcut
    // handling never sees this viewport's input.
    let cmd = Modifiers::COMMAND;
    if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::S))) {
        app.save_tab(idx);
    }
    if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::W))) {
        decision = Some(Decision::Close);
    }
    if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::E))) {
        if let Some(t) = app.tabs.get_mut(idx) {
            t.mode = if t.mode == Mode::Edit { Mode::Read } else { Mode::Edit };
        }
    }
    if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(cmd | Modifiers::ALT, Key::F))) {
        if let Some(t) = app.tabs.get_mut(idx) {
            t.find.open_replace();
        }
    } else if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::F))) {
        if let Some(t) = app.tabs.get_mut(idx) {
            t.find.open();
        }
    }

    let mut actions = Vec::new();
    let mut sc_actions = Vec::new();
    let mut open_board = None;
    ctx.root_ui(|ui| {
    egui::Panel::top(egui::Id::unique(("window-head", uid)))
        .exact_size(38.0)
        .frame(egui::Frame::new().fill(p.bg_secondary).inner_margin(egui::Margin { left: 12, right: 8, top: 5, bottom: 3 }))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let name = format!("{title}{}", if dirty { " •" } else { "" });
                let label = egui::Label::new(egui::RichText::new(name).size(13.0).color(p.text)).truncate().sense(Sense::click_and_drag());
                let r = ui.add(label);
                if r.drag_started() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                r.on_hover_text("Arraste para mover a janela.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button(ui, icons::X, "Fechar a nota (salva antes)", false, p).clicked() {
                        decision = Some(Decision::Close);
                    }
                    if kit::icon_button(ui, icons::MINIMIZE, "Trazer para a janela principal", false, p).clicked() {
                        decision = Some(Decision::Dock);
                    }
                    if app.tabs.get(idx).is_some_and(Tab::is_note) {
                        let edit = app.tabs[idx].mode == Mode::Edit;
                        let (g, tip) = if edit { (icons::BOOK_OPEN, "Modo leitura (Ctrl+E)") } else { (icons::PENCIL, "Modo edição (Ctrl+E)") };
                        if kit::icon_button(ui, g, tip, false, p).clicked() {
                            app.tabs[idx].mode = if edit { Mode::Read } else { Mode::Edit };
                        }
                    }
                });
            });
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg))
        .show(ui, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, p.bg);
            app.pane_ui(ui, &mut actions, &mut sc_actions, &mut open_board, true);
        });
    });
    for a in actions {
        // a link in a window opens its note in the main window, in a new tab
        // (else it would replace the tab this window is showing)
        match a {
            crate::markdown::Action::Open(target, _) => app.open_link(&target, true),
            a => app.apply(a),
        }
    }
    for a in sc_actions {
        app.sc_apply(a);
    }
    if let Some(path) = open_board {
        if let Some(v) = app.vault.as_mut() {
            v.rescan();
        }
        app.open(&path, true);
    }
    app.sync_clones();
    decision
}
