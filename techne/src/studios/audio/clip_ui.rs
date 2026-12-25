//! The clip inspector and the old single-file trim editor.
//!
//! Selecting a clip shows what the file actually is (container, codec, bit
//! depth, frame count, peak/RMS) and lets you edit the *window* — start,
//! offset, length, fades and gain — without touching the source. With no
//! session, the same screen keeps the original trim-and-export workflow.

use super::waveform;
use super::*;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Rect, Sense, Stroke};
use std::path::Path;
use std::time::Duration;
use techne_core::daw::wav;
use techne_core::native::{Kind as NativeKind, Package};

impl Audio {
    pub(super) fn clip_ui(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, Sense::hover());
        let left = Rect::from_min_max(full.min, pos2(full.left() + 226.0, full.max.y));
        let right = Rect::from_min_max(pos2(left.right() + 10.0, full.top()), full.max);
        ui.painter().vline(
            left.right() + 4.0,
            full.y_range(),
            Stroke::new(1.0, p.border),
        );
        let mut pick: Option<String> = None;
        let mut add_pick: Option<String> = None;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(left.shrink2(vec2(4.0, 6.0))),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("áudio do cofre")
                            .font(crate::kit::medium(12.0))
                            .color(p.text),
                    );
                    ui.label(
                        egui::RichText::new(format!("{}", self.files.len()))
                            .size(11.0)
                            .color(p.faint),
                    );
                });
                crate::kit::search_field(ui, &mut self.filter, "filtrar", p);
                let list_h = (ui.available_height() - 34.0).max(70.0);
                egui::ScrollArea::vertical()
                    .id_salt("audio-files")
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let q = self.filter.to_lowercase();
                        for m in &self.files {
                            if !q.is_empty() && !m.path.to_lowercase().contains(&q) {
                                continue;
                            }
                            let sel = self.selected.as_deref() == Some(m.path.as_str());
                            let r = crate::kit::Row::new(&m.title)
                                .icon(crate::icons::MUSIC)
                                .selected(sel)
                                .show(ui, p);
                            if r.clicked() {
                                pick = Some(m.path.clone());
                            }
                            if r.double_clicked() {
                                add_pick = Some(m.path.clone());
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("clique para ouvir · duplo clique insere na sessão")
                        .size(10.0)
                        .color(p.faint),
                );
                ui.horizontal(|ui| {
                    if crate::kit::quiet(ui, Some(crate::icons::FOLDER_PLUS), "adicionar áudio…", p)
                        .clicked()
                    {
                        self.add_audio_dialog();
                    }
                });
            },
        );
        if let Some(path) = pick {
            self.select(root, &path);
            self.selected_clip = None;
        }
        if let Some(path) = add_pick {
            self.add_audio_files(vec![root.join(path)]);
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(right.shrink2(vec2(4.0, 6.0))), |ui| {
            if self.session.is_some() && self.selected_clip.is_some() {
                self.clip_inspector(ui, p);
            } else if self.selected.is_some() {
                self.legacy_editor(ui, root, p);
            } else if self.session.is_some() {
                self.session_overview(ui, p);
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.2);
                    ui.label(crate::kit::icon(crate::icons::MUSIC, 34.0).color(p.faint));
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("Escolha um som à esquerda").font(crate::kit::medium(17.0)).color(p.text));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("A forma de onda abre aqui, com o corte, o ganho\ne o que você gravar no microfone.").size(12.5).color(p.muted));
                });
            }
        });
    }

    fn session_overview(&mut self, ui: &mut egui::Ui, p: Palette) {
        let Some(s) = &self.session else { return };
        let name = s.name.clone();
        let n = s.tracks.len();
        let clips: usize = s.tracks.iter().map(|t| t.clips.len()).sum();
        let dur = s.end_time();
        let bars = s.bar_at(dur).ceil() as i64;
        let bpm = s.bpm;
        let markers = s.markers.len();
        let rows: Vec<(String, String, bool, bool, usize)> = s
            .tracks
            .iter()
            .map(|t| {
                (
                    t.name.clone(),
                    t.color.clone(),
                    t.mute,
                    t.solo,
                    t.clips.len(),
                )
            })
            .collect();
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(&name)
                .font(crate::kit::medium(18.0))
                .color(p.text),
        );
        ui.label(
            egui::RichText::new(format!(
                "{n} faixas · {clips} clipes · {bars} compassos · {:.0} BPM · {} marcadores",
                bpm, markers
            ))
            .size(11.5)
            .color(p.muted),
        );
        ui.add_space(14.0);
        crate::kit::section(ui, "faixas", p);
        let mut select: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("overview-tracks")
            .max_height(ui.available_height() - 50.0)
            .show(ui, |ui| {
                for (i, (name, color, mute, solo, nclips)) in rows.iter().enumerate() {
                    let color = waveform::color(color);
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, color);
                        if ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new(name).size(12.0).color(p.text),
                                )
                                .sense(Sense::click()),
                            )
                            .clicked()
                        {
                            select = Some(i);
                        }
                        ui.label(
                            egui::RichText::new(format!("{nclips} clipes"))
                                .size(10.0)
                                .color(p.faint),
                        );
                        if *mute {
                            ui.label(egui::RichText::new("M").size(9.0).color(p.error));
                        }
                        if *solo {
                            ui.label(egui::RichText::new("S").size(9.0).color(p.accent_strong));
                        }
                    });
                }
            });
        if let Some(i) = select {
            self.selected_track = i;
            self.selected_clip = self.session.as_ref().and_then(|s| {
                s.tracks
                    .get(i)
                    .filter(|t| !t.clips.is_empty())
                    .map(|_| (i, 0))
            });
        }
        ui.add_space(8.0);
        if crate::kit::button(ui, Some(crate::icons::LIST_ORDERED), "voltar ao arranjo", p)
            .clicked()
        {
            self.tab = Tab::Arrange;
        }
    }

    fn clip_inspector(&mut self, ui: &mut egui::Ui, p: Palette) {
        let Some((ti, ci)) = self.selected_clip else {
            return;
        };
        let Some((mut track_name, color, c, track_count)) =
            self.session.as_ref().and_then(|sess| {
                let track = sess.tracks.get(ti)?;
                let clip = track.clips.get(ci)?.clone();
                Some((
                    track.name.clone(),
                    waveform::color(&track.color),
                    clip,
                    sess.tracks.len(),
                ))
            })
        else {
            return;
        };
        let info = self.info_for(&c.source).cloned();
        let peaks = self.peaks_for(&c.source);
        let abs = self.abs_source(&c.source);
        let db_val = c.gain_db;
        let mut c = c;

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(if c.name.is_empty() { "clipe" } else { &c.name })
                    .font(crate::kit::medium(16.0))
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new(format!("· {track_name}"))
                    .size(11.5)
                    .color(p.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "remover", p).clicked() {
                    self.push_undo();
                    if let Some(s) = &mut self.session {
                        if let Some(t) = s.tracks.get_mut(ti) {
                            if ci < t.clips.len() {
                                t.clips.remove(ci);
                            }
                        }
                    }
                    self.selected_clip = None;
                    self.dirty = true;
                    self.invalidate(true);
                    return;
                }
                if crate::kit::quiet(ui, Some(crate::icons::COPY), "duplicar", p).clicked() {
                    self.push_undo();
                    let mut new_index = ci;
                    if let Some(s) = &mut self.session {
                        if let Some(t) = s.tracks.get_mut(ti) {
                            if let Some(orig) = t.clips.get(ci).cloned() {
                                let mut dup = orig.clone();
                                dup.start = orig.end();
                                dup.name = format!("{} (cópia)", orig.name);
                                t.clips.push(dup);
                                t.clips.sort_by(|a, b| {
                                    a.start
                                        .partial_cmp(&b.start)
                                        .unwrap_or(std::cmp::Ordering::Equal)
                                });
                                new_index = t
                                    .clips
                                    .iter()
                                    .position(|x| x.start == orig.end() && x.source == orig.source)
                                    .unwrap_or(ci);
                            }
                        }
                    }
                    self.selected_clip = Some((ti, new_index));
                    self.dirty = true;
                    self.invalidate(true);
                }
            });
        });
        ui.add_space(2.0);
        let mut renamed = false;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("faixa").size(10.0).color(p.faint));
            let mut tname = track_name.clone();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut tname)
                        .desired_width(130.0)
                        .font(egui::TextStyle::Small),
                )
                .changed()
            {
                track_name = tname;
                renamed = true;
            }
            ui.label(egui::RichText::new("clipe").size(10.0).color(p.faint));
            let mut cname = c.name.clone();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut cname)
                        .desired_width(180.0)
                        .font(egui::TextStyle::Small),
                )
                .changed()
            {
                c.name = cname;
                renamed = true;
            }
        });
        if renamed {
            if let Some(s) = &mut self.session {
                if let Some(t) = s.tracks.get_mut(ti) {
                    t.name = track_name.clone();
                    if let Some(x) = t.clips.get_mut(ci) {
                        x.name = c.name.clone();
                    }
                }
            }
            self.dirty = true;
        }
        ui.label(
            egui::RichText::new(abs.display().to_string())
                .monospace()
                .size(10.0)
                .color(p.faint),
        );
        if !abs.exists() {
            ui.label(egui::RichText::new("arquivo não encontrado — a faixa fica em silêncio; relink pelo .taudio ou mova o arquivo de volta.").size(10.5).color(p.error));
        }
        ui.add_space(8.0);
        crate::kit::section(ui, "o arquivo", p);
        if let Some(i) = &info {
            ui.label(
                egui::RichText::new(i.format_label())
                    .size(11.5)
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new(format!(
                    "{} amostras · {}",
                    i.frame_text(),
                    wav::fmt_time(i.duration)
                ))
                .size(10.5)
                .color(p.muted),
            );
            if !i.title.is_empty() || !i.artist.is_empty() {
                ui.label(
                    egui::RichText::new(format!("{} {}", i.title, i.artist))
                        .size(10.0)
                        .color(p.faint),
                );
            }
        } else {
            ui.label(
                egui::RichText::new("lendo o cabeçalho…")
                    .size(11.0)
                    .color(p.faint),
            );
        }
        if let Some(pk) = &peaks {
            ui.label(
                egui::RichText::new(format!(
                    "pico {:.2} dBFS · RMS {:.2} dBFS · {} canais · {} Hz",
                    pk.peak_db(),
                    pk.rms_db(),
                    pk.channels,
                    pk.sample_rate
                ))
                .size(10.5)
                .color(p.muted),
            );
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 112.0), Sense::hover());
            ui.painter().rect_filled(rect, 5.0, p.code_bg);
            waveform::draw_source(
                ui.painter(),
                rect.shrink2(vec2(1.0, 3.0)),
                pk,
                color,
                Some((c.offset, c.offset + c.length)),
            );
            ui.label(
                egui::RichText::new("a faixa clara é a janela do clipe no arquivo")
                    .size(9.5)
                    .color(p.faint),
            );
        } else if self
            .peaks_failed
            .contains(&abs.to_string_lossy().into_owned())
        {
            ui.label(
                egui::RichText::new(
                    "não consegui decodificar este arquivo (ele existe? o formato abre no ffmpeg?)",
                )
                .size(11.0)
                .color(p.error),
            );
        } else {
            ui.label(
                egui::RichText::new("calculando a forma de onda…")
                    .size(11.0)
                    .color(p.faint),
            );
            self.ensure_peaks(abs.clone());
        }
        ui.add_space(10.0);
        crate::kit::section(ui, "a janela do clipe", p);
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("início").size(10.5).color(p.faint));
            changed |= ui
                .add(
                    egui::DragValue::new(&mut c.start)
                        .range(0.0..=36000.0)
                        .speed(0.001)
                        .fixed_decimals(3)
                        .suffix(" s"),
                )
                .changed();
            ui.add_space(8.0);
            ui.label(egui::RichText::new("offset").size(10.5).color(p.faint));
            changed |= ui
                .add(
                    egui::DragValue::new(&mut c.offset)
                        .range(0.0..=36000.0)
                        .speed(0.001)
                        .fixed_decimals(3)
                        .suffix(" s"),
                )
                .changed();
            ui.add_space(8.0);
            ui.label(egui::RichText::new("duração").size(10.5).color(p.faint));
            changed |= ui
                .add(
                    egui::DragValue::new(&mut c.length)
                        .range(0.01..=36000.0)
                        .speed(0.001)
                        .fixed_decimals(3)
                        .suffix(" s"),
                )
                .changed();
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("fade in").size(10.5).color(p.faint));
            changed |= ui
                .add(
                    egui::DragValue::new(&mut c.fade_in)
                        .range(0.0..=c.length)
                        .speed(0.001)
                        .fixed_decimals(3)
                        .suffix(" s"),
                )
                .changed();
            ui.add_space(8.0);
            ui.label(egui::RichText::new("fade out").size(10.5).color(p.faint));
            changed |= ui
                .add(
                    egui::DragValue::new(&mut c.fade_out)
                        .range(0.0..=c.length)
                        .speed(0.001)
                        .fixed_decimals(3)
                        .suffix(" s"),
                )
                .changed();
            ui.add_space(8.0);
            ui.label(egui::RichText::new("ganho").size(10.5).color(p.faint));
            changed |= ui
                .add(
                    egui::DragValue::new(&mut c.gain_db)
                        .range(-60.0..=12.0)
                        .speed(0.1)
                        .fixed_decimals(2)
                        .suffix(" dB"),
                )
                .changed();
            let mut mute = c.mute;
            if ui.checkbox(&mut mute, "mudo").changed() {
                c.mute = mute;
                changed = true;
            }
        });
        if changed {
            if let Some(s) = &mut self.session {
                if let Some(t) = s.tracks.get_mut(ti) {
                    if let Some(x) = t.clips.get_mut(ci) {
                        *x = c.clone();
                    }
                }
                s.normalize();
            }
            self.dirty = true;
            self.mix_dirty = true;
        }
        ui.add_space(8.0);
        if db_val <= -60.0 {
            ui.label(
                egui::RichText::new("a faixa está silenciada pelo ganho do clipe")
                    .size(10.0)
                    .color(p.error),
            );
        }
        ui.horizontal_wrapped(|ui| {
            if crate::kit::primary_icon(ui, crate::icons::PLAY, "tocar do início do clipe", p)
                .clicked()
            {
                self.stop_playback(false);
                self.seek(c.start);
                self.toggle_play(Path::new(""));
            }
            if crate::kit::button(ui, Some(crate::icons::SCISSORS), "dividir no cursor", p)
                .clicked()
            {
                let at = self.position();
                self.push_undo();
                if let Some(s) = &mut self.session {
                    if let Some(i) = s.split_clip(ti, ci, at) {
                        self.selected_clip = Some((ti, i));
                    }
                }
                self.dirty = true;
                self.invalidate(true);
            }
            if crate::kit::button(ui, Some(crate::icons::CIRCLE_DOT), "loop = clipe", p).clicked() {
                if let Some(s) = &mut self.session {
                    s.loop_start = c.start;
                    s.loop_end = c.end();
                    s.loop_on = true;
                }
                self.dirty = true;
            }
            if crate::kit::quiet(ui, Some(crate::icons::EXTERNAL_LINK), "revelar", p).clicked() {
                if let Some(dir) = abs.parent() {
                    let _ = open::that(dir);
                }
            }
            ui.label(
                egui::RichText::new(format!("faixa {}/{}", ti + 1, track_count))
                    .size(10.0)
                    .color(p.faint),
            );
        });
        ui.add_space(4.0);
        ui.label(egui::RichText::new("O arquivo original nunca é reescrito: cortar, arrastar ou fazer fade muda só a sessão.").size(10.5).color(p.faint));
    }

    fn legacy_editor(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let Some(sel) = self.selected.clone() else {
            return;
        };
        let name = sel.rsplit('/').next().unwrap_or(&sel).to_string();
        let info = self.info_for_abs(&root.join(&sel)).cloned();
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&name)
                    .font(crate::kit::medium(15.0))
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new(format!("{:.2}s", self.duration))
                    .size(11.5)
                    .color(p.faint),
            );
            if let Some(i) = &info {
                ui.label(
                    egui::RichText::new(i.format_label())
                        .size(10.0)
                        .color(p.faint),
                );
            }
        });
        ui.add_space(8.0);
        let (rect, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::click_and_drag());
        ui.painter().rect_filled(rect, 6.0, p.code_bg);
        let mid = rect.center().y;
        if let Some((_, peaks)) = &self.peaks {
            let w = rect.width().max(1.0);
            let n = peaks.len().max(1);
            let max = peaks.iter().copied().fold(0.0f32, f32::max).max(0.001);
            for (i, v) in peaks.iter().enumerate() {
                let x = rect.left() + w * i as f32 / n as f32;
                let h = (v / max * rect.height() * 0.46).max(0.5);
                ui.painter().vline(
                    x,
                    (mid - h)..=(mid + h),
                    Stroke::new(1.0_f32, p.accent_strong),
                );
            }
        } else if self.peaks_job.is_some() {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "lendo a forma de onda…",
                FontId::proportional(12.0),
                p.faint,
            );
        } else {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "sem forma de onda",
                FontId::proportional(12.0),
                p.faint,
            );
        }
        if self.duration > 0.0 {
            let x =
                |t: f64| rect.left() + (t / self.duration).clamp(0.0, 1.0) as f32 * rect.width();
            let (a, b) = (x(self.start), x(self.end));
            ui.painter().rect_filled(
                Rect::from_x_y_ranges(a..=b, rect.y_range()),
                0.0,
                crate::theme::veil(p.accent_strong, 0.10),
            );
            for xx in [a, b] {
                ui.painter()
                    .vline(xx, rect.y_range(), Stroke::new(2.0, p.accent_strong));
            }
            if self.playing {
                let px = x(self.position());
                ui.painter()
                    .vline(px, rect.y_range(), Stroke::new(1.5, p.text));
            }
            if let Some(pos) = resp.interact_pointer_pos() {
                let t =
                    ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * self.duration;
                if resp.drag_started() {
                    self.drag = Some(Drag {
                        track: 0,
                        clip: if (pos.x - a).abs() < (pos.x - b).abs() {
                            0
                        } else {
                            1
                        },
                        kind: DragKind::TrimLeft,
                        grab: 0.0,
                    });
                }
                if resp.dragged() {
                    match self.drag.as_ref().map(|d| d.clip) {
                        Some(0) => self.start = t.min(self.end - 0.05).max(0.0),
                        Some(1) => self.end = t.max(self.start + 0.05).min(self.duration),
                        _ => {}
                    }
                }
                if resp.drag_stopped() {
                    self.drag = None;
                }
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if crate::kit::icon_button(
                ui,
                if self.playing {
                    crate::icons::PAUSE
                } else {
                    crate::icons::PLAY
                },
                "tocar a seleção",
                self.playing,
                p,
            )
            .clicked()
            {
                if self.playing {
                    self.stop_legacy();
                } else {
                    self.play_legacy(root);
                }
            }
            if crate::kit::icon_button(ui, crate::icons::CIRCLE_STOP, "parar", false, p).clicked() {
                self.stop_legacy();
            }
            if self.playing {
                ui.label(
                    egui::RichText::new(format!("{:.2}s", self.position()))
                        .monospace()
                        .size(11.0)
                        .color(p.muted),
                );
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            ui.add_space(16.0);
            let mut start = self.start;
            if ui
                .add(
                    egui::DragValue::new(&mut start)
                        .range(0.0..=self.duration.max(0.0))
                        .speed(0.01)
                        .prefix("in ")
                        .suffix(" s"),
                )
                .changed()
            {
                self.start = start.min(self.end - 0.02).max(0.0);
            }
            let mut end = self.end;
            if ui
                .add(
                    egui::DragValue::new(&mut end)
                        .range(self.start.max(0.0)..=self.duration.max(0.1))
                        .speed(0.01)
                        .prefix("out ")
                        .suffix(" s"),
                )
                .changed()
            {
                self.end = end.max(self.start + 0.02);
            }
            let mut gain = self.gain;
            if ui
                .add(
                    egui::Slider::new(&mut gain, -24.0..=12.0)
                        .suffix(" dB")
                        .text("ganho"),
                )
                .changed()
            {
                self.gain = gain;
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("salvar como").size(12.0).color(p.muted));
            ui.add(egui::TextEdit::singleline(&mut self.output_name).desired_width(200.0));
            ui.label(
                egui::RichText::new(".wav em Áudio/Editados")
                    .size(11.0)
                    .color(p.faint),
            );
            if crate::kit::primary(ui, "cortar", p).clicked() && self.output.is_none() {
                self.trim(root);
            }
        });
        ui.add_space(2.0);
        ui.label(egui::RichText::new("O corte leva um fade de 8 ms na entrada e 20 ms na saída. O arquivo original não é tocado.").size(11.0).color(p.faint));
        ui.horizontal(|ui| {
            if crate::kit::quiet(ui, Some(crate::icons::SAVE), "salvar .taudio do editor", p)
                .clicked()
            {
                let content = serde_json::json!({
                    "selected": self.selected,
                    "start": self.start,
                    "end": self.end,
                    "gain": self.gain,
                    "beat": self.beat,
                });
                let name = sel
                    .rsplit('/')
                    .next()
                    .unwrap_or(&sel)
                    .rsplit_once('.')
                    .map(|x| x.0.to_string())
                    .unwrap_or_else(|| "áudio".into());
                let pkg = Package::new(NativeKind::Audio, &name, content);
                let rel = format!("Áudio/{}.taudio", techne_core::techne::slug(&name));
                match pkg.save(&root.join(&rel)) {
                    Ok(()) => self.status = Some(format!("Salvo em {rel}")),
                    Err(e) => self.status = Some(e),
                }
            }
            if self.session.is_some() {
                if crate::kit::button(
                    ui,
                    Some(crate::icons::PLUS),
                    "inserir este arquivo na sessão",
                    p,
                )
                .clicked()
                {
                    self.add_audio_files(vec![root.join(&sel)]);
                }
            }
        });
    }
}
