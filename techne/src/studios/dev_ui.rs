//! Host do dev studio: liga `App` e `Studio` ao crate `techne_dev`.

use super::dev::{cine, AskChoice, ExitAsk, Mode};
use super::{header, Studio};
use crate::app::App;
use eframe::egui;

impl App {
    pub(crate) fn dev_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) -> bool {
        let p = self.palette;
        // Closing the window with unsaved buffers asks first. The OS close is
        // cancelled while the dialog is up; answering "salvar" or "descartar"
        // sends Close again with nothing dirty, so it goes through.
        if ui.ctx().input(|i| i.viewport().close_requested())
            && (st.dev.exit_ask.is_some() || st.dev.has_unsaved_work())
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if st.dev.exit_ask.is_none() {
                st.dev.exit_ask = Some(ExitAsk::Close);
            }
        }
        let (hdr_title, hdr_sub) = match st.dev.mode {
            Mode::Pcb => ("techne eda", "esquema, placa, montagem e fabricação"),
            Mode::Engine => ("techne engine", "mundo 3d, cidade e jogos"),
            Mode::Ide => ("techne IDE", "código, terminal, busca e LSP"),
        };
        let act = header(self, st, ui, hdr_title, hdr_sub);
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return true;
        };
        if act.back {
            if st.dev.has_unsaved_work() {
                st.dev.exit_ask = Some(ExitAsk::Home);
            } else {
                st.dev.save(&root);
                st.kind = crate::studios::Kind::Home;
                return true;
            }
        }
        if act.notes {
            if st.dev.has_unsaved_work() {
                st.dev.exit_ask = Some(ExitAsk::Notes);
            } else {
                st.dev.save(&root);
                return false;
            }
        }
        st.dev.poll_run(ui.ctx());
        st.dev.pcb_poll(ui.ctx(), &root);
        let compact = st.dev.mode == Mode::Ide;
        ui.add_space(if compact { 2.0 } else { 6.0 });
        let before = st.dev.mode;
        let before_ws = st.dev.engine_ws;
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            let items = [
                (crate::icons::PUZZLE, "engine"),
                (crate::icons::CODE, "IDE"),
                (crate::icons::COMPONENT, "EDA"),
            ];
            if let Some(i) = crate::kit::segmented(ui, &items, st.dev.mode.index(), p) {
                st.dev.mode = Mode::from_index(i);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(2.0);
                if st.dev.mode == Mode::Engine {
                    let label = if st.dev.engine_dock_open {
                        "ocultar painéis"
                    } else {
                        "painéis"
                    };
                    if crate::kit::quiet(ui, Some(crate::icons::LAYOUT_GRID), label, p)
                        .on_hover_text(
                            "mostrar/ocultar o dock de obras, cofre, notas e atalhos (a tela inteira fica para a Engine)",
                        )
                        .clicked()
                    {
                        st.dev.engine_dock_open = !st.dev.engine_dock_open;
                    }
                    ui.add_space(6.0);
                }
                // No IDE o status vive na barra própria do editor; aqui fica só o aviso de pasta antiga.
                if !(st.dev.mode == Mode::Ide) {
                    if let Some(s) = &st.dev.status {
                        ui.add(
                            egui::Label::new(egui::RichText::new(s).size(10.5).color(p.faint))
                                .truncate(),
                        );
                    }
                }
                if let Some(notice) = &st.dev.legacy_notice {
                    if st.dev.mode != Mode::Engine {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(notice).size(9.5).color(p.faint));
                    }
                }
            });
        });
        if st.dev.mode != before || st.dev.engine_ws != before_ws {
            st.dev.save(&root);
        }
        crate::kit::hairline(ui, p);
        ui.add_space(if compact { 2.0 } else { 4.0 });
        match st.dev.mode {
            Mode::Engine => match st.dev.engine(ui, &root, p) {
                Some(cine::CineAct::OpenInModel(path)) => {
                    if st.model.dirty {
                        st.dev.cine.status = "o modelagem tem mudanças não salvas no modelo atual — salve-o antes de abrir outro.".into();
                    } else {
                        match st.model.open(&path) {
                            Ok(()) => {
                                st.model.rel = path
                                    .strip_prefix(&root)
                                    .ok()
                                    .map(|r| r.to_string_lossy().replace('\\', "/"));
                                st.visual.tab = crate::studios::visual::Tab::Model;
                                st.visual.tool = None;
                                st.kind = crate::studios::Kind::Visual;
                                st.toast =
                                    Some(format!("modelo aberto no modelagem: {}", path.display()));
                            }
                            Err(e) => {
                                st.dev.cine.status =
                                    format!("não consegui abrir o .tmodel no modelagem: {e}")
                            }
                        }
                    }
                }
                Some(cine::CineAct::SendToWork(asset)) => {
                    if st.works.items.is_empty() {
                        st.dev.cine.status =
                            "Crie uma obra no techne (hub) para juntar os estúdios.".into();
                    } else {
                        st.pending_asset = Some(asset);
                        st.kind = crate::studios::Kind::Home;
                    }
                }
                None => {}
            },
            Mode::Ide => st.dev.codigo(ui, &root, p),
            Mode::Pcb => st.dev.placa(ui, &root, p),
        }
        if st.dev.exit_ask.is_some() {
            if let Some(answer) = st.dev.exit_dialog(ui.ctx(), p) {
                let ask = st.dev.exit_ask.take().unwrap_or(ExitAsk::Home);
                match answer {
                    AskChoice::Save => {
                        st.dev.save_buffers(&root);
                        st.dev.save(&root);
                        if st.dev.has_unsaved_work() {
                            st.dev.status = Some(
                                "não foi possível salvar tudo — há conflito externo ou erro pendente.".into(),
                            );
                            return true;
                        }
                    }
                    AskChoice::Discard => {
                        st.dev.discard_buffers();
                        st.dev.discard_jogo3d();
                        st.dev.discard_pcb_changes(&root);
                    }
                    AskChoice::Cancel => return true,
                }
                match ask {
                    ExitAsk::Home => {
                        st.dev.save(&root);
                        st.kind = crate::studios::Kind::Home;
                    }
                    ExitAsk::Notes => {
                        st.dev.save(&root);
                        return false;
                    }
                    ExitAsk::Close => {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }
        true
    }
}
