//! Plugin browser, insert chain and parameter editor.
//!
//! The chain is made of VST3 (all platforms) and Audio Unit (macOS)
//! plugins. FL Studio itself appears in the AU list as an instrument; its
//! native Fruity plugins are reported but cannot be loaded outside FL, so
//! the browser explains that instead of offering a fake slot.

use super::waveform;
use super::*;
use eframe::egui;
use eframe::egui::Sense;
use techne_core::daw::plugin;

enum Act {
    Add(PluginRef),
    SetInstrument(PluginRef),
    ClearInstrument,
    ImportMidi,
    Remove(usize),
    Bypass(usize, bool),
    Move(usize, isize),
    Params(usize),
    State(usize),
}

impl Audio {
    pub(super) fn plugins_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        if !self.plugin_scanned && self.plugin_scan_job.is_none() {
            self.scan_plugins(root);
        }
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, Sense::hover());
        let left = egui::Rect::from_min_max(full.min, egui::pos2(full.left() + 360.0, full.max.y));
        let right = egui::Rect::from_min_max(egui::pos2(left.right() + 10.0, full.top()), full.max);
        ui.painter().vline(
            left.right() + 4.0,
            full.y_range(),
            egui::Stroke::new(1.0, p.border),
        );
        let mut pick: Option<usize> = None;
        let mut rescan = false;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(left.shrink2(egui::vec2(4.0, 6.0))),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("plugins do sistema")
                            .font(crate::kit::medium(12.0))
                            .color(p.text),
                    );
                    ui.label(
                        egui::RichText::new(format!("{}", self.plugins.len()))
                            .size(11.0)
                            .color(p.faint),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::kit::icon_button(
                            ui,
                            crate::icons::ROTATE_CW,
                            "varrer de novo",
                            false,
                            p,
                        )
                        .clicked()
                        {
                            rescan = true;
                        }
                    });
                });
                crate::kit::search_field(
                    ui,
                    &mut self.plugin_filter,
                    "filtrar por nome ou fabricante",
                    p,
                );
                ui.add_space(2.0);
                let list_h = (ui.available_height() - 40.0).max(80.0);
                let filter = self.plugin_filter.to_lowercase();
                egui::ScrollArea::vertical()
                    .id_salt("plugin-catalog")
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut shown = 0;
                        for (i, pl) in self.plugins.iter().enumerate() {
                            if !filter.is_empty()
                                && !format!("{} {} {}", pl.name, pl.vendor, pl.format)
                                    .to_lowercase()
                                    .contains(&filter)
                            {
                                continue;
                            }
                            shown += 1;
                            let sel = self.plugin_selected == Some(i);
                            let trailing = format!(
                                "{} · {}",
                                pl.format.to_uppercase(),
                                if pl.category.is_empty() {
                                    "plugin".into()
                                } else {
                                    pl.category.clone()
                                }
                            );
                            let r = crate::kit::Row::new(&pl.name)
                                .icon(crate::icons::PLUG)
                                .selected(sel)
                                .trailing(trailing)
                                .show(ui, p);
                            if r.clicked() {
                                pick = Some(i);
                            }
                        }
                        if shown == 0 {
                            ui.label(
                                egui::RichText::new(if self.plugin_scan_job.is_some() {
                                    "varrendo…"
                                } else {
                                    "nada encontrado"
                                })
                                .size(11.0)
                                .color(p.faint),
                            );
                        }
                    });
                ui.add_space(4.0);
                if let Some(n) = &self.plugin_notice {
                    if let Some(path) = n.strip_prefix("Render do FL pronto: ") {
                        let name = Path::new(path)
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.to_string());
                        crate::kit::done_row(
                            ui,
                            crate::icons::CHECK,
                            "render do FL pronto",
                            &name,
                            p,
                        );
                    } else {
                        ui.label(egui::RichText::new(n).size(10.0).color(p.muted));
                    }
                }
                if self.plugin_scan_job.is_some() {
                    ui.label(
                        egui::RichText::new("procurando Audio Units e VST3…")
                            .size(10.0)
                            .color(p.accent_strong),
                    );
                    ui.ctx().request_repaint_after(Duration::from_millis(200));
                }
            },
        );
        if rescan {
            self.plugin_scanned = false;
            self.scan_plugins(root);
        }
        if let Some(i) = pick {
            self.plugin_selected = Some(i);
        }
        let selected = self
            .plugin_selected
            .and_then(|i| self.plugins.get(i))
            .cloned();
        let Some((track_name, color, chain, instrument, note_count)) =
            self.session.as_ref().and_then(|s| {
                s.tracks.get(self.selected_track).map(|t| {
                    (
                        t.name.clone(),
                        t.color.clone(),
                        t.plugins.clone(),
                        t.instrument.clone(),
                        t.midi.len(),
                    )
                })
            })
        else {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(right.shrink2(egui::vec2(4.0, 6.0))),
                |ui| {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(crate::kit::icon(crate::icons::PLUG, 36.0).color(p.faint));
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Abra uma sessão para inserir plugins")
                                .font(crate::kit::medium(18.0))
                                .color(p.text),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Os plugins ficam na cadeia de inserts da faixa, antes do fader.",
                            )
                            .size(12.0)
                            .color(p.muted),
                        );
                    });
                },
            );
            return;
        };
        let mut acts: Vec<Act> = Vec::new();
        ui.scope_builder(egui::UiBuilder::new().max_rect(right.shrink2(egui::vec2(4.0, 6.0))), |ui| {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, waveform::color(&color));
                ui.label(egui::RichText::new(format!("inserts · {}", track_name)).font(crate::kit::medium(16.0)).color(p.text));
                ui.label(egui::RichText::new(format!("{} plugin(s)", chain.len())).size(10.5).color(p.faint));
            });
            ui.add_space(6.0);
            crate::kit::section(ui, "instrumento (MIDI)", p);
            if let Some(inst) = &instrument {
                egui::Frame::new().fill(p.bg_secondary).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(7.0).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(crate::kit::icon(crate::icons::MUSIC, 13.0).color(p.accent_strong));
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&inst.name).font(crate::kit::medium(12.0)).color(p.text));
                            ui.label(egui::RichText::new(format!("{} · {} · {} notas MIDI", inst.vendor, inst.format.to_uppercase(), note_count)).size(9.5).color(p.faint));
                        });
                        if crate::kit::quiet(ui, Some(crate::icons::FILE_PLUS), "importar MIDI", p).clicked() {
                            acts.push(Act::ImportMidi);
                        }
                        if crate::kit::quiet(ui, None, "parâmetros", p).clicked() {
                            self.open_plugin_params(self.selected_track, INSTRUMENT_SLOT);
                        }
                        if crate::kit::quiet(ui, None, "editor", p).clicked() {
                            self.open_native_editor(self.selected_track, INSTRUMENT_SLOT);
                        }
                        if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "", p).clicked() {
                            acts.push(Act::ClearInstrument);
                        }
                    });
                });
                if note_count == 0 {
                    ui.label(egui::RichText::new("Importe um .mid para gerar as notas; o instrumento recebe note-on/off sample-accurate no render.").size(10.0).color(p.faint));
                }
            } else {
                ui.label(egui::RichText::new("A faixa ainda não tem instrumento. Selecione um instrumento AU/VST3i à esquerda e use «usar como instrumento».").size(10.5).color(p.muted));
            }
            ui.add_space(8.0);
            crate::kit::section(ui, "inserts", p);
            if chain.is_empty() {
                ui.label(egui::RichText::new("A faixa ainda não tem inserts. Escolha um plugin à esquerda e adicione.").size(11.5).color(p.muted));
            }
            for (i, pl) in chain.iter().enumerate() {
                let color = if pl.bypass { p.faint } else { p.text };
                egui::Frame::new().fill(p.bg_secondary).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(7.0).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("{:02}", i + 1)).monospace().size(10.0).color(p.faint));
                        ui.label(crate::kit::icon(crate::icons::PLUG, 13.0).color(if pl.bypass { p.faint } else { p.accent_strong }));
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&pl.name).font(crate::kit::medium(12.0)).color(color));
                            ui.label(egui::RichText::new(format!("{} · {}", pl.vendor, pl.format.to_uppercase())).size(9.5).color(p.faint));
                        });
                        let mut bypass = pl.bypass;
                        if ui.checkbox(&mut bypass, "bypass").changed() {
                            acts.push(Act::Bypass(i, bypass));
                        }
                        if ui.add_enabled(true, egui::Button::new(egui::RichText::new("parâmetros").size(10.0))).clicked() {
                            acts.push(Act::Params(i));
                        }
                        if crate::kit::quiet(ui, None, "estado", p).clicked() {
                            acts.push(Act::State(i));
                        }
                        if crate::kit::quiet(ui, None, "editor", p).clicked() {
                            self.open_native_editor(self.selected_track, i);
                        }
                        if ui.add_enabled(i > 0, egui::Button::new(egui::RichText::new("↑").size(10.0))).clicked() {
                            acts.push(Act::Move(i, -1));
                        }
                        if ui.add_enabled(i + 1 < chain.len(), egui::Button::new(egui::RichText::new("↓").size(10.0))).clicked() {
                            acts.push(Act::Move(i, 1));
                        }
                        if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "", p).clicked() {
                            acts.push(Act::Remove(i));
                        }
                    });
                });
                ui.add_space(3.0);
            }
            if self.editor_target.is_some() {
                ui.add_space(6.0);
                egui::Frame::new().fill(crate::theme::veil(p.accent_strong, 0.08)).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(6.0).inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("editor nativo aberto").size(10.5).color(p.text));
                        if crate::kit::button(ui, Some(crate::icons::SAVE), "capturar estado do editor", p).clicked() {
                            self.capture_editor_state();
                        }
                        if crate::kit::quiet(ui, Some(crate::icons::X), "fechar editor", p).clicked() {
                            self.close_native_editor();
                        }
                    });
                });
            }
            ui.add_space(8.0);
            if let Some(pl) = &selected {
                let can = pl.is_effect();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("selecionado: {}", pl.name)).size(11.5).color(p.text));
                    ui.label(egui::RichText::new(format!("{} · {} · {}", pl.vendor, pl.format.to_uppercase(), pl.category)).size(10.0).color(p.faint));
                });
                if !pl.path.is_empty() {
                    ui.label(egui::RichText::new(&pl.path).monospace().size(9.5).color(p.faint));
                }
                if pl.category == "instrument" {
                    if crate::kit::primary_icon(ui, crate::icons::MUSIC, "usar como instrumento", p).clicked() {
                        acts.push(Act::SetInstrument(pl.clone()));
                    }
                    ui.label(egui::RichText::new("Instrumento: recebe as notas MIDI da faixa. Para efeitos, escolha um plugin de efeito.").size(10.0).color(p.faint));
                } else if can {
                    if crate::kit::primary_icon(ui, crate::icons::PLUS, "adicionar como insert", p).clicked() {
                        acts.push(Act::Add(pl.clone()));
                    }
                } else {
                    ui.label(egui::RichText::new("Este plugin não é um efeito de áudio.").size(10.5).color(p.error));
                }
            } else {
                ui.label(egui::RichText::new("Escolha um plugin na lista à esquerda.").size(11.5).color(p.muted));
            }
            ui.add_space(10.0);
            crate::kit::section(ui, "FL Studio", p);
            if self.fl_installed {
                ui.label(egui::RichText::new(format!(
                    "FL Studio encontrado · {} plugins nativos Fruity (efeitos/geradores). Eles não são VST/AU: só rodam dentro do FL. Para usar Fruity Limiter, Gross Beat, Sytrus etc., renderize o projeto .flp abaixo: o FL renderiza no próprio motor e o WAV entra na sessão como faixa. O FL Studio AU recebe MIDI, mas um projeto vazio sai silencioso, e o editor do AU não entrega a interface neste host (só o placeholder do wrapper) — por isso o botão de editor fica bloqueado.",
                    self.fl_native.len()
                )).size(10.5).color(p.muted));
                let vst2 = Path::new("/Library/Audio/Plug-Ins/VST/FL Studio VSTi.vst");
                if vst2.exists() {
                    ui.label(egui::RichText::new("O FL Studio VSTi (VST2) também está instalado; VST2 não é suportado. No macOS use a versão Audio Unit listada acima.").size(10.0).color(p.faint));
                }
                if let Some(path) = plugin::fl_studio_path() {
                    if crate::kit::quiet(ui, Some(crate::icons::EXTERNAL_LINK), "abrir FL Studio", p).clicked() {
                        let _ = open::that(path);
                    }
                }
                if crate::kit::button(ui, Some(crate::icons::FILE_PLUS), "renderizar projeto FL (.flp)", p).clicked() {
                    self.render_fl_project(root);
                }
                if self.fl_render_job.is_some() {
                    ui.label(egui::RichText::new("FL Studio renderizando em background…").size(10.0).color(p.accent_strong));
                    ui.ctx().request_repaint_after(Duration::from_millis(400));
                }
            } else {
                ui.label(egui::RichText::new("FL Studio não está instalado nesta máquina. Plugins VST3/AU de terceiros continuam disponíveis.").size(10.5).color(p.faint));
            }
            ui.add_space(6.0);
            ui.label(egui::RichText::new("A cadeia é não destrutiva: o áudio passa pelo plugin no render do mix, do playback e dos stems. O estado do plugin fica no .taudio.").size(10.5).color(p.faint));
        });
        for a in acts {
            match a {
                Act::Add(pl) => {
                    if !pl.is_effect() {
                        self.plugin_notice =
                            Some("Instrumentos ainda não têm faixa MIDI neste host.".into());
                        continue;
                    }
                    self.push_undo();
                    if let Some(t) = self
                        .session
                        .as_mut()
                        .and_then(|s| s.tracks.get_mut(self.selected_track))
                    {
                        t.plugins.push(pl);
                    }
                    self.dirty = true;
                    self.invalidate(true);
                    self.plugin_notice = Some("Insert adicionado. O mix será refeito.".into());
                }
                Act::Remove(i) => {
                    self.push_undo();
                    if let Some(t) = self
                        .session
                        .as_mut()
                        .and_then(|s| s.tracks.get_mut(self.selected_track))
                    {
                        if i < t.plugins.len() {
                            t.plugins.remove(i);
                        }
                    }
                    if self.plugin_params_for == Some((self.selected_track, i)) {
                        self.plugin_params_open = false;
                    }
                    self.dirty = true;
                    self.invalidate(true);
                }
                Act::Bypass(i, b) => {
                    self.push_undo();
                    if let Some(t) = self
                        .session
                        .as_mut()
                        .and_then(|s| s.tracks.get_mut(self.selected_track))
                    {
                        if let Some(pl) = t.plugins.get_mut(i) {
                            pl.bypass = b;
                        }
                    }
                    self.dirty = true;
                    self.invalidate(true);
                }
                Act::Move(i, d) => {
                    let j = i as isize + d as isize;
                    if j < 0 || j >= chain.len() as isize {
                        continue;
                    }
                    self.push_undo();
                    if let Some(t) = self
                        .session
                        .as_mut()
                        .and_then(|s| s.tracks.get_mut(self.selected_track))
                    {
                        t.plugins.swap(i, j as usize);
                    }
                    self.dirty = true;
                    self.invalidate(true);
                }
                Act::SetInstrument(pl) => {
                    self.push_undo();
                    if let Some(t) = self
                        .session
                        .as_mut()
                        .and_then(|s| s.tracks.get_mut(self.selected_track))
                    {
                        t.instrument = Some(pl);
                    }
                    self.dirty = true;
                    self.invalidate(true);
                    self.plugin_notice =
                        Some("Instrumento definido. Importe um .mid para gerar as notas.".into());
                }
                Act::ClearInstrument => {
                    self.push_undo();
                    if let Some(t) = self
                        .session
                        .as_mut()
                        .and_then(|s| s.tracks.get_mut(self.selected_track))
                    {
                        t.instrument = None;
                    }
                    self.dirty = true;
                    self.invalidate(true);
                }
                Act::ImportMidi => self.import_midi_for_track(self.selected_track),
                Act::Params(i) => self.open_plugin_params(self.selected_track, i),
                Act::State(i) => self.capture_plugin_state(self.selected_track, i),
            }
        }
        self.plugin_params_window(ui.ctx(), p);
    }

    fn plugin_params_window(&mut self, ctx: &egui::Context, p: Palette) {
        if !self.plugin_params_open {
            return;
        }
        let Some((ti, si)) = self.plugin_params_for else {
            self.plugin_params_open = false;
            return;
        };
        let name = self
            .session
            .as_ref()
            .and_then(|s| s.tracks.get(ti))
            .and_then(|t| {
                if si == INSTRUMENT_SLOT {
                    t.instrument.as_ref()
                } else {
                    t.plugins.get(si)
                }
            })
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "plugin".into());
        let mut open = self.plugin_params_open;
        let mut state = false;
        let mut changed: Vec<(u32, f64)> = Vec::new();
        egui::Window::new(
            egui::RichText::new(format!("parâmetros · {name}")).font(crate::kit::bold(14.0)),
        )
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(540.0)
        .max_height(640.0)
        .show(ctx, |ui| {
            if self.plugin_params.is_empty() {
                ui.label(
                    egui::RichText::new(
                        "Este plugin não expôs parâmetros editáveis (ou ainda está carregando).",
                    )
                    .size(11.5)
                    .color(p.muted),
                );
            }
            egui::ScrollArea::vertical()
                .id_salt("plugin-params")
                .max_height(520.0)
                .show(ui, |ui| {
                    for prm in &mut self.plugin_params {
                        ui.horizontal(|ui| {
                            let label = if prm.name.is_empty() {
                                &prm.short_name
                            } else {
                                &prm.name
                            };
                            ui.add_sized(
                                [190.0, 18.0],
                                egui::Label::new(
                                    egui::RichText::new(label).size(10.5).color(p.muted),
                                )
                                .truncate(),
                            );
                            let mut v = prm.value;
                            let r = if prm.max > prm.min {
                                ui.add(
                                    egui::Slider::new(&mut v, prm.min..=prm.max)
                                        .show_value(true)
                                        .suffix(if prm.unit.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" {}", prm.unit)
                                        }),
                                )
                            } else {
                                ui.add(egui::DragValue::new(&mut v).speed(0.01))
                            };
                            if r.changed() {
                                prm.value = v;
                                changed.push((prm.id, v));
                            }
                        });
                    }
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if crate::kit::button(ui, Some(crate::icons::SAVE), "capturar estado do plugin", p)
                    .clicked()
                {
                    state = true;
                }
                ui.label(
                    egui::RichText::new(
                        "O estado opaco é salvo no .taudio junto com os parâmetros.",
                    )
                    .size(9.5)
                    .color(p.faint),
                );
            });
        });
        self.plugin_params_open = open;
        if !changed.is_empty() {
            if let Some(t) = self.session.as_mut().and_then(|s| s.tracks.get_mut(ti)) {
                let pl = if si == INSTRUMENT_SLOT {
                    t.instrument.as_mut()
                } else {
                    t.plugins.get_mut(si)
                };
                if let Some(pl) = pl {
                    for (id, v) in changed {
                        pl.set_param(id, v);
                    }
                }
            }
            self.dirty = true;
            self.mix_dirty = true;
        }
        if state {
            self.capture_plugin_state(ti, si);
        }
    }
}
