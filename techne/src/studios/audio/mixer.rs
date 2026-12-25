//! The mixer: one channel strip per track, with pan, fader, mute/solo and a
//! peak meter, plus the master. Faders move in dB; the renderer reads the
//! same values, so the mix you see is the mix that exports.

use super::waveform;
use super::*;
use eframe::egui::{self, pos2, vec2, FontId, Rect, Sense, Stroke};
use std::path::Path;
use techne_core::daw::peaks::db;

impl Audio {
    pub(super) fn mixer_ui(&mut self, ui: &mut egui::Ui, _root: &Path, p: Palette) {
        if self.session.is_none() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(crate::kit::icon(crate::icons::SLIDERS_HORIZONTAL, 36.0).color(p.faint));
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("O mixer abre com uma sessão")
                        .font(crate::kit::medium(18.0))
                        .color(p.text),
                );
                ui.label(
                    egui::RichText::new("Abra uma pasta de stems no arranjo.")
                        .size(12.0)
                        .color(p.muted),
                );
            });
            return;
        }
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, Sense::hover());
        let master_w = 122.0;
        let strips = Rect::from_min_max(
            full.min,
            pos2(full.right() - master_w - 10.0, full.bottom()),
        );
        let master = Rect::from_min_max(pos2(full.right() - master_w, full.top()), full.max);
        let n = self.session.as_ref().map(|s| s.tracks.len()).unwrap_or(0);
        let mut peaks = vec![0.0f32; n];
        for i in 0..n {
            if let Some(s) = &self.session {
                for c in &s.tracks[i].clips {
                    if let Some(pk) = self.peaks_for(&c.source) {
                        peaks[i] = peaks[i].max(pk.peak);
                    }
                }
            }
        }
        let strip_h = (full.height() - 26.0).max(220.0);
        let mut add = false;
        let mut remove: Option<usize> = None;
        let mut clear_solo = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(strips), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("mixer-scroll")
                .auto_shrink([false, false])
                .scroll_bar_visibility(
                    egui::containers::scroll_area::ScrollBarVisibility::AlwaysVisible,
                )
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for i in 0..n {
                            let (
                                name,
                                color,
                                mut track_db,
                                mut pan,
                                mut mute,
                                mut solo,
                                clips,
                                n_plugins,
                            ) = {
                                let t = &self.session.as_ref().unwrap().tracks[i];
                                (
                                    t.name.clone(),
                                    waveform::color(&t.color),
                                    t.db,
                                    t.pan,
                                    t.mute,
                                    t.solo,
                                    t.clips.len(),
                                    t.plugins.len(),
                                )
                            };
                            let selected = self.selected_track == i;
                            let mut changed = false;
                            egui::Frame::new()
                                .fill(if selected {
                                    p.bg_active
                                } else {
                                    p.bg_secondary
                                })
                                .stroke(Stroke::new(
                                    1.0,
                                    if selected { p.border_strong } else { p.border },
                                ))
                                .corner_radius(8.0)
                                .inner_margin(egui::Margin::same(7))
                                .show(ui, |ui| {
                                    ui.set_width(92.0);
                                    ui.set_height(strip_h - 14.0);
                                    ui.vertical_centered(|ui| {
                                        let (r, _) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), 3.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(r, 1.0, color);
                                        ui.add_space(3.0);
                                        let name = if name.len() > 13 {
                                            format!(
                                                "{}…",
                                                name.chars().take(12).collect::<String>()
                                            )
                                        } else {
                                            name.clone()
                                        };
                                        if ui
                                            .add(
                                                egui::Label::new(
                                                    egui::RichText::new(name)
                                                        .font(crate::kit::medium(11.0))
                                                        .color(if selected {
                                                            p.text
                                                        } else {
                                                            p.muted
                                                        }),
                                                )
                                                .truncate(),
                                            )
                                            .clicked()
                                        {
                                            self.selected_track = i;
                                            self.selected_clip =
                                                if clips > 0 { Some((i, 0)) } else { None };
                                        }
                                        ui.label(
                                            egui::RichText::new(format!("{i:02}"))
                                                .size(8.5)
                                                .color(p.faint),
                                        );
                                        if n_plugins > 0 {
                                            ui.label(
                                                egui::RichText::new(format!("{n_plugins} fx"))
                                                    .size(8.0)
                                                    .color(p.accent_strong),
                                            );
                                        }
                                        ui.add_space(4.0);
                                        // pan
                                        if ui
                                            .add(
                                                egui::Slider::new(&mut pan, -1.0..=1.0)
                                                    .show_value(false),
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        ui.label(
                                            egui::RichText::new(if pan.abs() < 0.005 {
                                                "C".to_string()
                                            } else if pan < 0.0 {
                                                format!("L{:.0}", pan.abs() * 100.0)
                                            } else {
                                                format!("R{:.0}", pan * 100.0)
                                            })
                                            .size(8.5)
                                            .color(p.faint),
                                        );
                                        ui.add_space(4.0);
                                        // fader + meter
                                        let fader_h = (strip_h - 236.0).max(100.0);
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [22.0, fader_h],
                                                egui::Slider::new(&mut track_db, -60.0..=12.0)
                                                    .vertical()
                                                    .show_value(false),
                                            );
                                            let (mr, _) = ui.allocate_exact_size(
                                                vec2(7.0, fader_h),
                                                Sense::hover(),
                                            );
                                            ui.painter().rect_filled(mr, 3.0, p.bg);
                                            let v = ((db(peaks[i]) + 60.0) / 60.0).clamp(0.0, 1.0);
                                            let hh = mr.height() * v;
                                            if hh > 0.5 {
                                                ui.painter().rect_filled(
                                                    Rect::from_min_max(
                                                        pos2(mr.left(), mr.bottom() - hh),
                                                        mr.max,
                                                    ),
                                                    3.0,
                                                    if peaks[i] > 0.98 { p.error } else { color },
                                                );
                                            }
                                        });
                                        ui.label(
                                            egui::RichText::new(format!("{track_db:+.1} dB"))
                                                .monospace()
                                                .size(9.0)
                                                .color(p.muted),
                                        );
                                        ui.add_space(2.0);
                                        ui.horizontal(|ui| {
                                            let m = ui.add_sized(
                                                [20.0, 16.0],
                                                egui::Button::new(
                                                    egui::RichText::new("M").size(9.0).color(
                                                        if mute { p.on_accent } else { p.faint },
                                                    ),
                                                )
                                                .fill(if mute { p.error } else { p.bg })
                                                .stroke(Stroke::NONE)
                                                .corner_radius(3.0),
                                            );
                                            if m.clicked() {
                                                mute = !mute;
                                                changed = true;
                                            }
                                            let s = ui.add_sized(
                                                [20.0, 16.0],
                                                egui::Button::new(
                                                    egui::RichText::new("S").size(9.0).color(
                                                        if solo { p.on_accent } else { p.faint },
                                                    ),
                                                )
                                                .fill(if solo { p.accent_strong } else { p.bg })
                                                .stroke(Stroke::NONE)
                                                .corner_radius(3.0),
                                            );
                                            if s.clicked() {
                                                solo = !solo;
                                                changed = true;
                                            }
                                            if ui
                                                .add_sized(
                                                    [16.0, 16.0],
                                                    egui::Button::new(
                                                        egui::RichText::new("×")
                                                            .size(10.0)
                                                            .color(p.faint),
                                                    )
                                                    .frame(false),
                                                )
                                                .on_hover_text("remover a faixa")
                                                .clicked()
                                            {
                                                remove = Some(i);
                                            }
                                        });
                                    });
                                });
                            if changed {
                                self.push_undo();
                                if let Some(s) = &mut self.session {
                                    let t = &mut s.tracks[i];
                                    t.db = track_db;
                                    t.pan = pan;
                                    t.mute = mute;
                                    t.solo = solo;
                                }
                                self.dirty = true;
                                self.mix_dirty = true;
                            }
                        }
                        // add track
                        let (r, resp) =
                            ui.allocate_exact_size(vec2(92.0, strip_h - 14.0), Sense::click());
                        ui.painter().rect_filled(r, 8.0, p.bg);
                        ui.painter().rect_stroke(
                            r,
                            8.0,
                            Stroke::new(1.0, p.border),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            "+",
                            FontId::proportional(26.0),
                            p.faint,
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                r,
                                8.0,
                                crate::theme::veil(p.accent_strong, 0.08),
                            );
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            add = true;
                        }
                    });
                });
        });
        if add {
            self.push_undo();
            if let Some(s) = &mut self.session {
                s.tracks.push(daw::Track {
                    name: format!("faixa {}", s.tracks.len() + 1),
                    ..Default::default()
                });
                self.selected_track = s.tracks.len() - 1;
                s.normalize();
            }
            self.dirty = true;
            self.mix_dirty = true;
        }
        if let Some(i) = remove {
            self.push_undo();
            if let Some(s) = &mut self.session {
                if i < s.tracks.len() {
                    s.tracks.remove(i);
                }
                self.selected_track = self.selected_track.min(s.tracks.len().saturating_sub(1));
                s.normalize();
            }
            self.selected_clip = None;
            self.dirty = true;
            self.invalidate(true);
        }
        // master strip
        let mut master_db = self.session.as_ref().map(|s| s.master_db).unwrap_or(0.0);
        let master_peak = self.mix_report.as_ref().map(|r| r.peak).unwrap_or(0.0);
        let level = if self.playing {
            self.level
        } else {
            master_peak
        };
        let mut changed = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(master), |ui| {
            egui::Frame::new()
                .fill(p.bg_secondary)
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::same(9))
                .show(ui, |ui| {
                    ui.set_width(master_w - 20.0);
                    ui.set_height(full.height() - 20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("master")
                                .font(crate::kit::medium(12.0))
                                .color(p.text),
                        );
                        ui.add_space(6.0);
                        let fader_h = (full.height() - 210.0).max(100.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    [24.0, fader_h],
                                    egui::Slider::new(&mut master_db, -60.0..=12.0)
                                        .vertical()
                                        .show_value(false),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            let (mr, _) =
                                ui.allocate_exact_size(vec2(9.0, fader_h), Sense::hover());
                            ui.painter().rect_filled(mr, 4.0, p.bg);
                            let v = ((db(level) + 60.0) / 60.0).clamp(0.0, 1.0);
                            let hh = mr.height() * v;
                            if hh > 0.5 {
                                ui.painter().rect_filled(
                                    Rect::from_min_max(pos2(mr.left(), mr.bottom() - hh), mr.max),
                                    4.0,
                                    if level > 0.99 {
                                        p.error
                                    } else {
                                        p.accent_strong
                                    },
                                );
                            }
                        });
                        ui.label(
                            egui::RichText::new(format!("{master_db:+.1} dB"))
                                .monospace()
                                .size(9.5)
                                .color(p.muted),
                        );
                        if let Some(r) = &self.mix_report {
                            ui.label(
                                egui::RichText::new(format!("pico {:.2} dB", r.peak_db()))
                                    .size(8.5)
                                    .color(if r.peak >= 0.99 { p.error } else { p.faint }),
                            );
                        }
                        ui.add_space(6.0);
                        if crate::kit::quiet(ui, None, "limpar solos", p).clicked() {
                            clear_solo = true;
                        }
                    });
                });
        });
        if changed {
            if let Some(s) = &mut self.session {
                s.master_db = master_db;
            }
            self.dirty = true;
            self.mix_dirty = true;
        }
        if clear_solo {
            self.push_undo();
            if let Some(s) = &mut self.session {
                for t in &mut s.tracks {
                    t.solo = false;
                }
            }
            self.dirty = true;
            self.invalidate(true);
        }
    }
}
