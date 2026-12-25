//! The step sequencer: four tracks of sixteen steps, one sample per track.

use super::*;
use eframe::egui;
use std::path::Path;
use std::time::{Duration, Instant};

impl Audio {
    pub(super) fn beat_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("passos de 1/16")
                    .font(crate::kit::medium(13.0))
                    .color(p.text),
            );
            ui.add_space(10.0);
            let mut bpm = self.beat.bpm;
            if ui
                .add(
                    egui::DragValue::new(&mut bpm)
                        .range(40.0..=240.0)
                        .suffix(" BPM"),
                )
                .changed()
            {
                self.beat.bpm = bpm;
                self.beat.last = Some(Instant::now());
            }
            // botão secundário: o primário da tela é o "tocar" da barra de transporte
            if crate::kit::button(
                ui,
                Some(if self.beat.playing {
                    crate::icons::PAUSE
                } else {
                    crate::icons::PLAY
                }),
                if self.beat.playing {
                    "parar"
                } else {
                    "tocar beat"
                },
                p,
            )
            .clicked()
            {
                if !self.beat.playing {
                    self.stop_playback(false);
                }
                self.beat.playing = !self.beat.playing;
                self.beat.step = 16 - 1;
                self.beat.last = Some(Instant::now());
            }
            if crate::kit::quiet(ui, Some(crate::icons::SAVE), "salvar beat", p).clicked() {
                self.save_beat(root);
                self.status = Some("Beat salvo.".into());
            }
        });
        ui.add_space(10.0);
        let audios: Vec<String> = self.files.iter().map(|m| m.path.clone()).collect();
        egui::Grid::new("beat-grid")
            .num_columns(18)
            .spacing([4.0, 4.0])
            .show(ui, |ui| {
                ui.label("");
                for s in 0..16 {
                    ui.label(
                        egui::RichText::new(if s % 4 == 0 {
                            format!("{}", s / 4 + 1)
                        } else {
                            "·".into()
                        })
                        .size(10.0)
                        .color(p.faint),
                    );
                }
                for track in 0..4 {
                    let current = if self.beat.samples[track].is_empty() {
                        "escolher sample".to_string()
                    } else {
                        self.beat.samples[track]
                            .rsplit('/')
                            .next()
                            .unwrap_or("")
                            .to_string()
                    };
                    egui::ComboBox::from_id_salt(("beat-sample", track))
                        .width(130.0)
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for a in &audios {
                                let n = a.rsplit('/').next().unwrap_or(a);
                                if ui
                                    .selectable_label(self.beat.samples[track] == *a, n)
                                    .clicked()
                                {
                                    self.beat.samples[track] = a.clone();
                                }
                            }
                        });
                    for s in 0..16 {
                        let on = self.beat.steps[track][s];
                        let fill = if on {
                            p.accent_strong
                        } else if s % 4 == 0 {
                            p.bg_active
                        } else {
                            p.bg_secondary
                        };
                        let (rect, r) =
                            ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
                        ui.painter().rect_filled(rect, 5.0, fill);
                        ui.painter().rect_stroke(
                            rect,
                            5.0,
                            egui::Stroke::new(
                                1.0_f32,
                                if self.beat.playing && self.beat.step == s {
                                    p.text
                                } else {
                                    p.border
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        if r.clicked() {
                            self.beat.steps[track][s] = !on;
                        }
                    }
                    ui.end_row();
                }
            });
        if self.beat.playing {
            self.beat_tick(root);
            ui.ctx().request_repaint_after(Duration::from_millis(25));
        }
        ui.add_space(10.0);
        ui.label(egui::RichText::new("Cada passo é um sample do cofre. Toque com o botão acima e monte um beat de quatro trilhas;\no arquivo é salvo em .anima/techne/beat.json e fica para a próxima sessão.").size(11.5).color(p.faint));
        ui.add_space(8.0);
        ui.label(egui::RichText::new("O sequenciador é um rascunho: para um beat no arranjo, grave os samples como faixas e use o mixer\ne o snap de 1/16 do arranjo — os dois compartilham a mesma saída de áudio.").size(10.5).color(p.faint));
    }
}
