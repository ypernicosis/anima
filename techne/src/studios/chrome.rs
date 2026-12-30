//! Wrapper do chrome compartilhado (em `techne_gui`) mais o menu do dock,
//! que conhece o `Workspace` do techne.

pub use techne_gui::chrome::*;
use crate::{icons, kit};
use crate::theme::Palette;
use eframe::egui::{self, Color32, Ui};

/// The "painéis" menu of the shared studio header: opens and closes the dock
/// panels, switches between workspace presets and restores the default layout
/// (two columns, default height). Returns true when the workspace changed.
pub fn workspace_menu(ui: &mut Ui, p: Palette, ws: &mut crate::studios::dock::Workspace) -> bool {
    use crate::studios::dock::{self, Layout};
    let mut changed = false;
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.bg_stroke = egui::Stroke::NONE;
        }
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.hovered.weak_bg_fill = p.bg_hover;
        w.active.weak_bg_fill = p.bg_active;
        w.open.weak_bg_fill = p.bg_hover;
        let resp = ui.menu_button(kit::icon(icons::LAYOUT_GRID, 14.0).color(p.muted), |ui| {
            ui.set_min_width(220.0);
            kit::eyebrow(ui, "painéis do dock", p);
            ui.add_space(4.0);
            for info in dock::PANELS {
                let open = ws.layout.contains(info.id);
                if kit::menu_check(ui, open, info.title, p) {
                    let did = if open {
                        ws.layout.close(info.id)
                    } else {
                        ws.layout.open(info.id)
                    };
                    if did {
                        changed = true;
                    }
                }
            }
            kit::menu_sep(ui, p);
            if kit::menu_item(ui, icons::LAYOUT_TEMPLATE, "layout padrão", p) {
                let default = Layout::default_for(&dock::PANEL_IDS);
                if ws.layout != default || (ws.height - dock::DEFAULT_HEIGHT).abs() > 0.05 {
                    ws.layout = default;
                    ws.height = dock::DEFAULT_HEIGHT;
                    changed = true;
                }
            }
            if kit::menu_item(ui, icons::LAYOUT_LIST, "todas em abas", p) {
                let tabs = Layout::tabs(&dock::PANEL_IDS);
                if ws.layout != tabs {
                    ws.layout = tabs;
                    changed = true;
                }
            }
            if kit::menu_item(ui, icons::X, "fechar todos os painéis", p) {
                if ws.layout.close_all() {
                    changed = true;
                }
            }
        });
        resp.response
            .on_hover_text("Painéis do dock · arraste as abas para reorganizar ou dividir");
    });
    changed
}
