//! The arrangement: a Reaper-style item timeline over an FL-style playlist.
//! Tracks on the left, bars and beats on top, clips that are windows into
//! files (never destructive), fades, markers, loop and scrollbars.

use super::waveform;
use super::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Shape, Stroke};
use std::path::PathBuf;
use std::time::Duration;
use techne_core::daw::session::Marker;

enum Act {
    Track(usize),
    Clip(usize, usize),
    Seek(f64),
    Marker(f64),
    Mute(usize),
    Solo(usize),
    Begin(Drag),
    DragTo(f64, bool),
    EndDrag,
}

impl Audio {
    pub(super) fn snap_time(&self, t: f64, alt: bool) -> f64 {
        if let Some(s) = &self.session {
            s.snap(t, self.snap_beats, self.snap_on && !alt)
        } else {
            t.max(0.0)
        }
    }

    pub(super) fn arrange_ui(&mut self, ui: &mut egui::Ui, _root: &Path, p: Palette) {
        if self.session.is_none() {
            return self.arrange_empty(ui, p);
        }
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, Sense::hover());
        let header_w = 190.0f32;
        let ruler_h = 27.0f32;
        let bottom_h = 12.0f32;
        let vbar_w = 9.0f32;
        let timeline = Rect::from_min_max(
            pos2(full.left() + header_w, full.top() + ruler_h),
            pos2(full.right() - vbar_w, full.bottom() - bottom_h),
        );
        let ruler = Rect::from_min_max(
            pos2(timeline.left(), full.top() + 4.0),
            pos2(timeline.right(), full.top() + ruler_h),
        );
        let lanes = Rect::from_min_max(
            pos2(timeline.left(), timeline.top()),
            pos2(timeline.right(), timeline.bottom()),
        );
        let end = self
            .session
            .as_ref()
            .map(|s| s.end_time())
            .unwrap_or(0.0)
            .max(1.0);
        if self.fit_pending > 0 {
            // fit for a few frames: the first frame can be laid out before
            // the window has its final width (e.g. when a session is opened
            // by the environment at launch).
            self.fit_pending -= 1;
            self.zoom = (timeline.width() / end.max(1.0) as f32).clamp(0.5, 4000.0);
            self.scroll = 0.0;
            self.track_scroll = 0.0;
        }
        let view_dur = (timeline.width() / self.zoom.max(0.1)) as f64;
        // wheel: command zooms at the pointer, shift scrolls, plain wheel pans
        let hover = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|x| lanes.contains(x));
        if hover {
            let (dy, dx, cmd, shift, mx) = ui.input(|i| {
                (
                    i.smooth_scroll_delta.y,
                    i.smooth_scroll_delta.x,
                    i.modifiers.command || i.modifiers.ctrl,
                    i.modifiers.shift,
                    i.pointer
                        .hover_pos()
                        .map(|x| x.x)
                        .unwrap_or(timeline.center().x),
                )
            });
            if dy.abs() + dx.abs() > 0.1 {
                if cmd {
                    let anchor = self.scroll as f64 + ((mx - timeline.left()) / self.zoom) as f64;
                    let factor = (dy * 0.0018).exp().clamp(0.5, 2.0);
                    self.zoom = (self.zoom * factor).clamp(0.5, 4000.0);
                    self.scroll =
                        (anchor - ((mx - timeline.left()) / self.zoom) as f64).max(0.0) as f32;
                } else if shift {
                    self.scroll = (self.scroll - (dy + dx) / self.zoom).max(0.0);
                } else {
                    self.track_scroll = (self.track_scroll - dy - dx).max(0.0);
                }
            }
        }
        // follow the playhead while it plays
        if self.follow && self.playing {
            let pos = self.position();
            if pos < self.scroll as f64 || pos > self.scroll as f64 + view_dur * 0.96 {
                self.scroll = (pos - view_dur * 0.2).max(0.0) as f32;
            }
        }
        let max_scroll = (end - view_dur).max(0.0) as f32;
        self.scroll = self.scroll.clamp(0.0, max_scroll.max(0.0));

        let sess = self.session.as_ref().unwrap();
        let spb = sess.sec_per_beat();
        let spbar = sess.sec_per_bar();
        let bpb = sess.beats_per_bar();
        let sorted_markers = &sess.markers;
        let total_h: f32 = sess.tracks.iter().map(|t| t.height + 4.0).sum();
        self.track_scroll = self
            .track_scroll
            .clamp(0.0, (total_h - timeline.height()).max(0.0));
        // track peaks, from the waveform cache
        let mut track_peaks = vec![0.0f32; sess.tracks.len()];
        for (i, t) in sess.tracks.iter().enumerate() {
            for c in &t.clips {
                if let Some(pk) = self.peaks_for(&c.source) {
                    track_peaks[i] = track_peaks[i].max(pk.peak);
                }
            }
        }

        let painter = ui.painter();
        painter.rect_filled(full, 0.0, p.bg);
        let mut missing_peaks: Vec<PathBuf> = Vec::new();
        painter.rect_filled(
            Rect::from_min_max(
                pos2(full.left(), full.top() + ruler_h),
                pos2(full.left() + header_w, full.bottom()),
            ),
            0.0,
            p.bg_secondary,
        );
        painter.rect_filled(ruler, 0.0, p.bg_secondary);
        painter.hline(
            full.x_range(),
            full.top() + ruler_h,
            Stroke::new(1.0, p.border),
        );
        painter.vline(
            full.left() + header_w,
            full.y_range(),
            Stroke::new(1.0, p.border),
        );

        // loop shade
        if sess.loop_on && sess.loop_end > sess.loop_start {
            let x0 = timeline.left()
                + ((sess.loop_start - self.scroll as f64) * self.zoom as f64) as f32;
            let x1 =
                timeline.left() + ((sess.loop_end - self.scroll as f64) * self.zoom as f64) as f32;
            if x1 > timeline.left() && x0 < timeline.right() {
                let r = Rect::from_x_y_ranges(
                    x0.max(timeline.left())..=x1.min(timeline.right()),
                    ruler.y_range(),
                );
                painter.rect_filled(r, 2.0, crate::theme::veil(p.accent_strong, 0.16));
                let r2 = Rect::from_x_y_ranges(
                    x0.max(timeline.left())..=x1.min(timeline.right()),
                    timeline.y_range(),
                );
                painter.rect_filled(r2, 0.0, crate::theme::veil(p.accent_strong, 0.045));
            }
        }

        // grid and ruler
        let clamp_painter = painter.with_clip_rect(Rect::from_min_max(
            timeline.min,
            pos2(timeline.right(), timeline.bottom()),
        ));
        let first_bar = (self.scroll as f64 / spbar).floor() as i64 - 1;
        let last_bar = ((self.scroll as f64 + view_dur) / spbar).ceil() as i64 + 1;
        let px_bar = (spbar * self.zoom as f64) as f32;
        let label_every = if px_bar >= 46.0 {
            1
        } else if px_bar >= 24.0 {
            2
        } else if px_bar >= 12.0 {
            4
        } else {
            8
        };
        for bar in first_bar..=last_bar {
            let t = bar as f64 * spbar;
            let x = timeline.left() + ((t - self.scroll as f64) * self.zoom as f64) as f32;
            if x < timeline.left() - 1.0 || x > timeline.right() + 1.0 {
                continue;
            }
            clamp_painter.vline(
                x,
                timeline.y_range(),
                Stroke::new(
                    1.0,
                    crate::theme::veil(p.border, if bar % 4 == 0 { 1.0 } else { 0.55 }),
                ),
            );
            if bar >= 0 && bar % label_every == 0 {
                painter.text(
                    pos2(x + 3.0, ruler.top() + 2.0),
                    Align2::LEFT_TOP,
                    format!("{}", bar + 1),
                    FontId::proportional(9.5),
                    p.faint,
                );
            }
        }
        if px_bar as f64 / bpb > 13.0 {
            let n = (view_dur / spb).ceil() as i64 + 2;
            let start_beat = (self.scroll as f64 / spb).floor() as i64 - 1;
            for b in start_beat..start_beat + n {
                let t = b as f64 * spb;
                let x = timeline.left() + ((t - self.scroll as f64) * self.zoom as f64) as f32;
                if x < timeline.left() || x > timeline.right() {
                    continue;
                }
                clamp_painter.vline(
                    x,
                    timeline.y_range(),
                    Stroke::new(1.0, crate::theme::veil(p.border, 0.35)),
                );
            }
        }
        if self.snap_on && self.snap_beats < 1.0 && (spb * self.zoom as f64) > 42.0 {
            let step = self.snap_beats * spb;
            let start = (self.scroll as f64 / step).floor() as i64 - 1;
            let n = (view_dur / step).ceil() as i64 + 2;
            for b in start..start + n {
                let x = timeline.left()
                    + ((b as f64 * step - self.scroll as f64) * self.zoom as f64) as f32;
                if x >= timeline.left() && x <= timeline.right() {
                    clamp_painter.vline(
                        x,
                        timeline.y_range(),
                        Stroke::new(1.0, crate::theme::veil(p.border, 0.16)),
                    );
                }
            }
        }

        // empty lane click + drag (draw before clips so clips win the pointer)
        let lane_resp = ui.interact(
            lanes,
            ui.scope_id().with("arrange-lanes"),
            Sense::click_and_drag(),
        );
        let mut acts: Vec<Act> = Vec::new();
        let alt = ui.input(|i| i.modifiers.alt);
        if let Some(pos) = lane_resp.interact_pointer_pos() {
            let t = self.scroll as f64 + ((pos.x - timeline.left()) / self.zoom) as f64;
            if lane_resp.clicked() || lane_resp.dragged() {
                acts.push(Act::Seek(self.snap_time(t, alt)));
            }
        }
        // ruler scrub
        let ruler_resp = ui.interact(
            ruler,
            ui.scope_id().with("arrange-ruler"),
            Sense::click_and_drag(),
        );
        if let Some(pos) = ruler_resp.interact_pointer_pos() {
            let t = self.scroll as f64 + ((pos.x - timeline.left()) / self.zoom) as f64;
            if ruler_resp.clicked() {
                acts.push(Act::Seek(self.snap_time(t, alt)));
            } else if ruler_resp.dragged() {
                acts.push(Act::Seek(self.snap_time(t, alt)));
            }
            if ruler_resp.double_clicked() {
                acts.push(Act::Marker(self.snap_time(t, alt)));
            }
        }

        // tracks
        let mut y = timeline.top() - self.track_scroll;
        for (ti, track) in sess.tracks.iter().enumerate() {
            let h = track.height;
            let row = Rect::from_min_max(pos2(full.left(), y), pos2(full.right(), y + h));
            if row.bottom() < timeline.top() || row.top() > timeline.bottom() {
                y += h + 4.0;
                continue;
            }
            let bg = if ti % 2 == 0 {
                p.bg
            } else {
                crate::theme::veil(p.bg_secondary, 0.28)
            };
            painter.rect_filled(row, 0.0, bg);
            if ti == self.selected_track {
                painter.rect_filled(
                    Rect::from_min_max(pos2(full.left(), y), pos2(full.right(), y + h)),
                    0.0,
                    crate::theme::veil(p.accent_strong, 0.035),
                );
            }
            painter.hline(
                row.x_range(),
                row.bottom(),
                Stroke::new(1.0, crate::theme::veil(p.border, 0.5)),
            );
            // header
            let hr = Rect::from_min_max(
                pos2(full.left(), y),
                pos2(full.left() + header_w - 7.0, y + h),
            );
            let hr_resp = ui.interact(hr, ui.scope_id().with(("track-head", ti)), Sense::click());
            let color = waveform::color(&track.color);
            painter.rect_filled(Rect::from_min_size(hr.min, vec2(3.0, h)), 0.0, color);
            painter.text(
                pos2(hr.left() + 10.0, hr.top() + 8.0),
                Align2::LEFT_TOP,
                &track.name,
                FontId::proportional(12.0),
                if ti == self.selected_track {
                    p.text
                } else {
                    p.muted
                },
            );
            let tag = format!("{:+.1} dB", track.db);
            painter.text(
                pos2(hr.left() + 10.0, hr.bottom() - 19.0),
                Align2::LEFT_BOTTOM,
                tag,
                FontId::proportional(9.0),
                p.faint,
            );
            if !track.plugins.is_empty() {
                painter.text(
                    pos2(hr.right() - 8.0, hr.top() + 8.0),
                    Align2::RIGHT_TOP,
                    format!("{} fx", track.plugins.len()),
                    FontId::proportional(9.0),
                    p.accent_strong,
                );
            }
            if track.instrument.is_some() {
                painter.text(
                    pos2(hr.right() - 8.0, hr.top() + 20.0),
                    Align2::RIGHT_TOP,
                    format!("{} midi", track.midi.len()),
                    FontId::proportional(9.0),
                    p.muted,
                );
            }
            // M/S: alvos de 28×22 com 6 px de vão entre si e folga até o medidor
            let by = hr.bottom() - 26.0;
            let m_rect = Rect::from_min_size(pos2(hr.left() + 79.0, by), vec2(28.0, 22.0));
            let s_rect = Rect::from_min_size(pos2(hr.left() + 113.0, by), vec2(28.0, 22.0));
            for (r, on, label, col) in [
                (m_rect, track.mute, "M", p.error),
                (s_rect, track.solo, "S", p.accent_strong),
            ] {
                let rr = ui.interact(r, ui.scope_id().with((label, ti)), Sense::click());
                painter.rect_filled(r, 5.0, if on { col } else { p.bg_active });
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    crate::kit::medium(11.0),
                    if on { p.on_accent } else { p.faint },
                );
                if rr.clicked() {
                    acts.push(if label == "M" {
                        Act::Mute(ti)
                    } else {
                        Act::Solo(ti)
                    });
                }
                if rr.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
            // peak meter
            let dbv = techne_core::daw::peaks::db(track_peaks[ti]);
            let v = ((dbv + 60.0) / 60.0).clamp(0.0, 1.0);
            waveform::level_bar(
                &painter,
                Rect::from_min_size(pos2(hr.left() + 147.0, by + 8.0), vec2(30.0, 6.0)),
                v,
                color,
                p.bg_active,
            );
            if hr_resp.clicked() {
                acts.push(Act::Track(ti));
            }
            // clips
            for (ci, clip) in track.clips.iter().enumerate() {
                let x0 =
                    timeline.left() + ((clip.start - self.scroll as f64) * self.zoom as f64) as f32;
                let x1 =
                    timeline.left() + ((clip.end() - self.scroll as f64) * self.zoom as f64) as f32;
                if x1 < timeline.left() || x0 > timeline.right() {
                    continue;
                }
                let cr = Rect::from_min_max(
                    pos2(x0.max(timeline.left()) + 1.0, y + 4.0),
                    pos2(x1.min(timeline.right()) - 1.0, y + h - 4.0),
                );
                if cr.width() < 2.0 {
                    continue;
                }
                let selected = self.selected_clip == Some((ti, ci));
                let fill = waveform::alpha(color, if selected { 0.26 } else { 0.14 });
                painter.rect_filled(cr, 4.0, fill);
                let stroke = if selected {
                    Stroke::new(1.5, p.text)
                } else {
                    Stroke::new(1.0, waveform::alpha(color, 0.65))
                };
                painter.rect_stroke(cr, 4.0, stroke, egui::StrokeKind::Inside);
                if let Some(pk) = self.peaks_for(&clip.source) {
                    let vis_t0 = clip.start.max(self.scroll as f64 - 0.1);
                    let vis_t1 = clip.end().min(self.scroll as f64 + view_dur + 0.1);
                    let st0 = clip.offset + (vis_t0 - clip.start);
                    let st1 = clip.offset + (vis_t1 - clip.start);
                    let wave_rect = Rect::from_min_max(
                        pos2(cr.left(), cr.top() + 2.0),
                        pos2(cr.right(), cr.bottom() - 2.0),
                    );
                    waveform::draw(
                        &painter,
                        wave_rect,
                        &pk,
                        st0.max(clip.offset),
                        st1.min(clip.offset + clip.length),
                        waveform::alpha(color, 0.95),
                    );
                } else {
                    let abs = self.abs_source(&clip.source);
                    let failed = self
                        .peaks_failed
                        .contains(&abs.to_string_lossy().into_owned());
                    painter.hline(cr.x_range(), cr.center().y, Stroke::new(1.0, p.faint));
                    painter.text(
                        cr.center(),
                        Align2::CENTER_CENTER,
                        if failed {
                            "arquivo não encontrado"
                        } else {
                            "lendo a forma de onda…"
                        },
                        FontId::proportional(9.0),
                        if failed { p.error } else { p.faint },
                    );
                    if !failed {
                        missing_peaks.push(abs);
                    }
                }
                // fades
                if clip.fade_in > 0.001 {
                    let fx = cr.left() + (clip.fade_in * self.zoom as f64) as f32;
                    let poly = vec![
                        pos2(cr.left(), cr.top()),
                        pos2(fx.min(cr.right()), cr.top()),
                        pos2(cr.left(), cr.bottom()),
                    ];
                    painter.add(Shape::convex_polygon(
                        poly,
                        Color32::from_black_alpha(90),
                        Stroke::NONE,
                    ));
                    painter.line_segment(
                        [
                            pos2(cr.left(), cr.bottom()),
                            pos2(fx.min(cr.right()), cr.top()),
                        ],
                        Stroke::new(1.0, waveform::alpha(color, 0.9)),
                    );
                }
                if clip.fade_out > 0.001 {
                    let fx = cr.right() - (clip.fade_out * self.zoom as f64) as f32;
                    let poly = vec![
                        pos2(cr.right(), cr.top()),
                        pos2(fx.max(cr.left()), cr.top()),
                        pos2(cr.right(), cr.bottom()),
                    ];
                    painter.add(Shape::convex_polygon(
                        poly,
                        Color32::from_black_alpha(90),
                        Stroke::NONE,
                    ));
                    painter.line_segment(
                        [
                            pos2(cr.right(), cr.bottom()),
                            pos2(fx.max(cr.left()), cr.top()),
                        ],
                        Stroke::new(1.0, waveform::alpha(color, 0.9)),
                    );
                }
                if clip.mute {
                    painter.rect_filled(cr, 4.0, Color32::from_black_alpha(70));
                }
                // name
                if cr.width() > 46.0 {
                    let name = if clip.name.is_empty() {
                        &clip.source
                    } else {
                        &clip.name
                    };
                    let clip_painter = painter.with_clip_rect(Rect::from_min_max(
                        cr.min,
                        pos2(cr.right() - 3.0, cr.bottom()),
                    ));
                    clip_painter.text(
                        pos2(cr.left() + 6.0, cr.top() + 2.0),
                        Align2::LEFT_TOP,
                        name,
                        FontId::proportional(9.5),
                        p.text,
                    );
                }
                // fade handles
                for hx in [cr.left(), cr.right() - 5.0] {
                    painter.rect_filled(
                        Rect::from_min_size(pos2(hx, cr.top()), vec2(5.0, 5.0)),
                        1.0,
                        waveform::alpha(color, 0.9),
                    );
                }
                let resp = ui.interact(
                    cr,
                    ui.scope_id().with(("clip", ti, ci)),
                    Sense::click_and_drag(),
                );
                if resp.clicked() {
                    acts.push(Act::Clip(ti, ci));
                }
                if resp.double_clicked() {
                    acts.push(Act::Seek(clip.start));
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if resp.drag_started() {
                    let pp = resp.interact_pointer_pos().unwrap_or(cr.center());
                    let kind = if (pp.x - cr.left()).abs() < 7.0 {
                        if pp.y - cr.top() < 13.0 {
                            DragKind::FadeIn
                        } else {
                            DragKind::TrimLeft
                        }
                    } else if (cr.right() - pp.x).abs() < 7.0 {
                        if pp.y - cr.top() < 13.0 {
                            DragKind::FadeOut
                        } else {
                            DragKind::TrimRight
                        }
                    } else {
                        DragKind::Move
                    };
                    let t = self.scroll as f64 + ((pp.x - timeline.left()) / self.zoom) as f64;
                    acts.push(Act::Begin(Drag {
                        track: ti,
                        clip: ci,
                        kind,
                        grab: t - clip.start,
                    }));
                }
                if resp.dragged() {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        let t = self.scroll as f64 + ((pp.x - timeline.left()) / self.zoom) as f64;
                        acts.push(Act::DragTo(t, alt));
                    }
                }
                if resp.drag_stopped() {
                    acts.push(Act::EndDrag);
                }
            }
            if !track.midi.is_empty() {
                let (lo, hi) = track
                    .midi
                    .iter()
                    .fold((127u8, 0u8), |(lo, hi), n| (lo.min(n.key), hi.max(n.key)));
                let span = (hi.saturating_sub(lo)).max(1) as f32;
                let top = y + 7.0;
                let bottom = y + h - 7.0;
                for n in &track.midi {
                    let x0 = timeline.left()
                        + ((n.start - self.scroll as f64) * self.zoom as f64) as f32;
                    let x1 = timeline.left()
                        + ((n.end() - self.scroll as f64) * self.zoom as f64) as f32;
                    if x1 < timeline.left() || x0 > timeline.right() {
                        continue;
                    }
                    let frac = (n.key.saturating_sub(lo)) as f32 / span;
                    let ny = bottom - frac * (bottom - top);
                    let color = crate::theme::veil(color, 0.85);
                    painter.line_segment(
                        [
                            pos2(x0.max(timeline.left()), ny),
                            pos2(x1.min(timeline.right()).max(x0 + 1.0), ny),
                        ],
                        Stroke::new(2.0, color),
                    );
                }
            }
            y += h + 4.0;
        }

        // markers (after tracks so the labels are on top). Labels try two
        // rows in the ruler and give up if both collide, so a dense score
        // does not turn into an unreadable smear.
        let mut label_rects: Vec<Rect> = Vec::new();
        for (mi, m) in sorted_markers.iter().enumerate() {
            let x = timeline.left() + ((m.time - self.scroll as f64) * self.zoom as f64) as f32;
            if x < timeline.left() - 2.0 || x > timeline.right() + 2.0 {
                continue;
            }
            let col = waveform::color(if m.color.is_empty() {
                "#86C6E3"
            } else {
                &m.color
            });
            let marker_painter = painter.with_clip_rect(timeline);
            marker_painter.vline(
                x,
                timeline.y_range(),
                Stroke::new(1.0, waveform::alpha(col, 0.65)),
            );
            let name = if m.name.is_empty() {
                "•".to_string()
            } else {
                m.name.clone()
            };
            let galley = painter.layout_no_wrap(name.clone(), FontId::proportional(9.0), p.text);
            let w = (galley.size().x + 10.0).min(130.0);
            if x + 2.0 + w > ruler.right() {
                continue;
            }
            let mut label = Rect::from_min_size(pos2(x + 2.0, ruler.top() + 2.0), vec2(w, 12.0));
            if label_rects.iter().any(|r| r.intersects(label)) {
                label = Rect::from_min_size(pos2(x + 2.0, ruler.top() + 13.0), vec2(w, 12.0));
                if label_rects.iter().any(|r| r.intersects(label)) {
                    continue;
                }
            }
            label_rects.push(label);
            painter.rect_filled(label, 3.0, crate::theme::veil(col, 0.35));
            painter.text(
                pos2(label.left() + 4.0, label.center().y),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(8.5),
                p.text,
            );
            let lr = ui.interact(label, ui.scope_id().with(("marker", mi)), Sense::click());
            if lr.clicked() {
                acts.push(Act::Seek(m.time));
            }
            if lr.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }

        // playhead
        let pos = self.position();
        let px = timeline.left() + ((pos - self.scroll as f64) * self.zoom as f64) as f32;
        if px >= timeline.left() - 1.0 && px <= timeline.right() + 1.0 {
            let ph_painter = painter.with_clip_rect(Rect::from_min_max(
                pos2(timeline.left(), full.top()),
                pos2(timeline.right(), timeline.bottom()),
            ));
            ph_painter.vline(px, full.top()..=timeline.bottom(), Stroke::new(1.5, p.text));
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(px - 4.0, full.top() + 3.0),
                    pos2(px + 4.0, full.top() + 3.0),
                    pos2(px, full.top() + 10.0),
                ],
                p.accent_strong,
                Stroke::NONE,
            ));
        }

        // scrollbars
        let content_w = (end * self.zoom as f64) as f32;
        if content_w > timeline.width() + 1.0 {
            let track = Rect::from_min_max(
                pos2(timeline.left(), timeline.bottom() + 3.0),
                pos2(timeline.right(), timeline.bottom() + 7.0),
            );
            painter.rect_filled(track, 2.0, p.bg_active);
            let frac = (timeline.width() / content_w).clamp(0.0, 1.0);
            let tw = (track.width() * frac).max(22.0);
            let max_scroll = (end - view_dur).max(0.001) as f32;
            let tx = track.left() + (self.scroll / max_scroll) * (track.width() - tw);
            let thumb = Rect::from_min_size(pos2(tx, track.top()), vec2(tw, track.height()));
            painter.rect_filled(thumb, 2.0, p.border_strong);
            let hr = ui.interact(
                Rect::from_min_max(track.min, pos2(track.right(), track.bottom() + 4.0)),
                ui.scope_id().with("hscroll"),
                Sense::click_and_drag(),
            );
            if hr.dragged() {
                if let Some(pp) = hr.interact_pointer_pos() {
                    let f = ((pp.x - track.left() - tw / 2.0) / (track.width() - tw).max(1.0))
                        .clamp(0.0, 1.0);
                    self.scroll = f * max_scroll;
                }
            }
        }
        let content_h: f32 = sess.tracks.iter().map(|t| t.height + 4.0).sum();
        if content_h > timeline.height() + 1.0 {
            let track = Rect::from_min_max(
                pos2(full.right() - 6.0, timeline.top()),
                pos2(full.right() - 2.0, timeline.bottom()),
            );
            painter.rect_filled(track, 2.0, p.bg_active);
            let frac = (timeline.height() / content_h).clamp(0.0, 1.0);
            let th = (track.height() * frac).max(22.0);
            let max_scroll = (content_h - timeline.height()).max(0.001);
            let ty = track.top() + (self.track_scroll / max_scroll) * (track.height() - th);
            let thumb = Rect::from_min_size(pos2(track.left(), ty), vec2(track.width(), th));
            painter.rect_filled(thumb, 2.0, p.border_strong);
            let vr = ui.interact(
                Rect::from_min_max(
                    pos2(track.left() - 3.0, track.top()),
                    pos2(track.right() + 3.0, track.bottom()),
                ),
                ui.scope_id().with("vscroll"),
                Sense::click_and_drag(),
            );
            if vr.dragged() {
                if let Some(pp) = vr.interact_pointer_pos() {
                    let f = ((pp.y - track.top() - th / 2.0) / (track.height() - th).max(1.0))
                        .clamp(0.0, 1.0);
                    self.track_scroll = f * max_scroll;
                }
            }
        }

        for a in acts {
            self.apply_arrange(a);
        }
        for abs in missing_peaks {
            self.ensure_peaks(abs);
        }
        if self.playing {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }

    fn arrange_empty(&mut self, ui: &mut egui::Ui, p: Palette) {
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(full, 0.0, p.bg);
        ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((full.height() * 0.16).max(20.0));
                ui.label(crate::kit::icon(crate::icons::LIST_ORDERED, 40.0).color(p.faint));
                ui.add_space(14.0);
                ui.label(egui::RichText::new("Abra uma pasta de stems como sessão").font(crate::kit::medium(20.0)).color(p.text));
                ui.add_space(5.0);
                ui.label(egui::RichText::new("O techne encontra a pasta do multitrack, lê o tempo da partitura ou do MIDI\ne alinha as faixas no compasso zero — sem reamostrar nem reescrever o áudio.").size(12.0).color(p.muted));
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    let w = (full.width() * 0.5).min(520.0);
                    ui.add_space((full.width() - w) / 2.0);
                    if crate::kit::primary_icon(ui, crate::icons::FOLDER_OPEN, "abrir pasta como sessão", p).clicked() {
                        self.open_folder_dialog();
                    }
                    if crate::kit::button(ui, Some(crate::icons::FILE), "abrir .taudio", p).clicked() {
                        self.open_session_dialog();
                    }
                    if crate::kit::button(ui, Some(crate::icons::FILE_PLUS), "sessão vazia", p).clicked() {
                        self.add_empty_session();
                    }
                });
                ui.add_space(14.0);
                if self.import_job.is_some() {
                    ui.label(egui::RichText::new("lendo a pasta…").size(12.0).color(p.accent_strong));
                } else {
                    ui.label(egui::RichText::new("também aceita arrastar arquivos de áudio para a janela").size(11.0).color(p.faint));
                }
                if !self.files.is_empty() {
                    ui.add_space(24.0);
                    ui.label(egui::RichText::new("áudio do cofre").font(crate::kit::medium(12.0)).color(p.faint));
                    let list: Vec<String> = self.files.iter().take(6).map(|m| m.path.clone()).collect();
                    for path in list {
                        let name = path.rsplit('/').next().unwrap_or(&path);
                        if ui.link(name).clicked() {
                            let abs = self.base.join(&path);
                            let abs = if abs.exists() { abs } else { self.project_folder.join(&path) };
                            let abs = if abs.exists() { abs } else { PathBuf::from(&path) };
                            self.add_audio_files(vec![abs]);
                        }
                    }
                }
            });
        });
        if self.import_job.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
    }

    fn apply_arrange(&mut self, a: Act) {
        match a {
            Act::Track(t) => self.selected_track = t,
            Act::Clip(t, c) => {
                self.selected_track = t;
                self.selected_clip = Some((t, c));
            }
            Act::Seek(t) => self.seek(t),
            Act::Marker(t) => {
                self.push_undo();
                if let Some(s) = &mut self.session {
                    let n = s.markers.iter().filter(|m| m.kind == "user").count() + 1;
                    s.markers.push(Marker {
                        time: t,
                        name: format!("marcador {n}"),
                        color: "#D98B5F".into(),
                        kind: "user".into(),
                    });
                    s.normalize();
                }
                self.dirty = true;
            }
            Act::Mute(t) => {
                self.push_undo();
                if let Some(s) = &mut self.session {
                    if let Some(tr) = s.tracks.get_mut(t) {
                        tr.mute = !tr.mute;
                    }
                }
                self.dirty = true;
                self.invalidate(true);
            }
            Act::Solo(t) => {
                self.push_undo();
                if let Some(s) = &mut self.session {
                    if let Some(tr) = s.tracks.get_mut(t) {
                        tr.solo = !tr.solo;
                    }
                }
                self.dirty = true;
                self.invalidate(true);
            }
            Act::Begin(d) => {
                self.push_undo();
                self.stop_playback(false);
                self.mix_dirty = true;
                self.selected_track = d.track;
                self.selected_clip = Some((d.track, d.clip));
                self.drag = Some(d);
            }
            Act::DragTo(t, alt) => {
                let Some(d) = self.drag.clone() else { return };
                let snapped = self.snap_time(t, alt);
                let use_snap = self.snap_on && !alt;
                let grid_secs = self
                    .session
                    .as_ref()
                    .map(|s| self.snap_beats * s.sec_per_beat())
                    .unwrap_or(0.0);
                let Some(s) = &mut self.session else { return };
                let Some(tr) = s.tracks.get_mut(d.track) else {
                    return;
                };
                let Some(c) = tr.clips.get_mut(d.clip) else {
                    return;
                };
                match d.kind {
                    DragKind::Move => {
                        let new_start = (snapped - d.grab).max(0.0);
                        c.start = if use_snap && grid_secs > 0.0 {
                            (new_start / grid_secs).round() * grid_secs
                        } else {
                            new_start
                        };
                    }
                    DragKind::TrimLeft => {
                        let new_start = snapped.clamp(0.0, c.end() - 0.02);
                        let delta = new_start - c.start;
                        let delta = delta.max(-c.offset);
                        c.start += delta;
                        c.offset += delta;
                        c.length -= delta;
                        c.length = c.length.max(0.02);
                    }
                    DragKind::TrimRight => {
                        let new_end = snapped.max(c.start + 0.02);
                        c.length = (new_end - c.start).max(0.02);
                    }
                    DragKind::FadeIn => {
                        c.fade_in = (snapped - c.start).clamp(0.0, c.length);
                    }
                    DragKind::FadeOut => {
                        c.fade_out = (c.end() - snapped).clamp(0.0, c.length);
                    }
                }
                self.mix_dirty = true;
            }
            Act::EndDrag => {
                if let Some(s) = &mut self.session {
                    s.normalize();
                }
                self.drag = None;
                self.dirty = true;
                self.mix_dirty = true;
            }
        }
    }
}
