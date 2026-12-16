//! Renaming and trimming a video from the Videos panel, before it goes into
//! a note. The trim exports a new, shorter MP4 with AVFoundation; the
//! original file is never touched.

use crate::media_ui;
use crate::theme::Palette;
use crate::vault::Vault;
use eframe::egui::{self, RichText};
use std::time::Duration;

pub struct Rename {
    path: String,
    value: String,
}

pub struct Trim {
    path: String,
    name: String,
    duration: f64,
    start: String,
    end: String,
    insert: bool,
    error: String,
    /// The export running in AVFoundation and the vault path it will make.
    job: Option<(media_ui::TrimJob, String)>,
}

#[derive(Default)]
pub struct Tools {
    rename: Option<Rename>,
    trim: Option<Trim>,
}

pub enum Outcome {
    Rename { path: String, to: String },
    Insert(String),
    Toast(String),
}

/// `12`, `1:30`, `1:02:03`, with `.` or `,` decimals: seconds.
pub fn parse_time(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() { return None; }
    let mut total = 0.0;
    let mut parts = 0;
    for part in text.split(':') {
        let value: f64 = part.trim().parse().ok()?;
        if value < 0.0 || !value.is_finite() { return None; }
        total = total * 60.0 + value;
        parts += 1;
    }
    (parts > 0 && total.is_finite()).then_some(total)
}

/// `1:02:03` / `2:03`, for the dialog.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// The name typed in the rename box with the video's own extension kept.
pub fn with_extension(path: &str, value: &str) -> String {
    let value = value.trim();
    let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if ext.is_empty() || value.to_lowercase().ends_with(&format!(".{}", ext.to_lowercase())) {
        value.to_string()
    } else {
        format!("{value}.{ext}")
    }
}

impl Tools {
    pub fn open_rename(&mut self, path: &str) {
        let name = path.rsplit('/').next().unwrap_or(path);
        let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
        self.rename = Some(Rename { path: path.to_string(), value: stem.to_string() });
    }

    pub fn open_trim(&mut self, path: &str, info: Option<(f64, f64, f64)>) {
        let duration = info.map(|(_, _, s)| s).filter(|s| *s > 0.0).unwrap_or(0.0);
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        self.trim = Some(Trim {
            path: path.to_string(),
            name,
            duration,
            start: "0:00".into(),
            end: if duration > 0.0 { clock(duration) } else { String::new() },
            insert: true,
            error: String::new(),
            job: None,
        });
    }

    pub fn ui(&mut self, ctx: &egui::Context, vault: Option<&Vault>, p: Palette) -> Vec<Outcome> {
        let mut out = Vec::new();
        self.poll_trim(ctx, &mut out);
        self.rename_ui(ctx, p, &mut out);
        self.trim_ui(ctx, vault, p);
        out
    }

    fn poll_trim(&mut self, ctx: &egui::Context, out: &mut Vec<Outcome>) {
        let mut done: Option<(bool, String)> = None;
        let mut failed = false;
        if let Some(t) = &self.trim {
            if let Some((job, rel)) = &t.job {
                match job.status() {
                    1 => done = Some((t.insert, rel.clone())),
                    -1 => failed = true,
                    0 => ctx.request_repaint_after(Duration::from_millis(200)),
                    _ => {}
                }
            }
        }
        if failed {
            if let Some(t) = &mut self.trim {
                t.job = None;
                t.error = "Não foi possível cortar este vídeo.".into();
            }
        }
        if let Some((insert, rel)) = done {
            self.trim = None;
            if insert {
                out.push(Outcome::Insert(rel));
            } else {
                out.push(Outcome::Toast(format!("Corte salvo em {rel}")));
            }
        }
    }

    fn rename_ui(&mut self, ctx: &egui::Context, p: Palette, out: &mut Vec<Outcome>) {
        let Some(r) = self.rename.as_mut() else { return };
        let mut open = true;
        let mut submit = false;
        let mut cancel = false;
        egui::Window::new("Renomear vídeo")
            .id(egui::Id::unique("video-rename"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(320.0);
                ui.label(RichText::new(&r.path).size(11.0).color(p.faint));
                ui.add_space(4.0);
                let response = ui.add(egui::TextEdit::singleline(&mut r.value).desired_width(f32::INFINITY).hint_text("Nome do vídeo"));
                ui.label(RichText::new("A extensão é mantida.").size(10.5).color(p.faint));
                ui.add_space(8.0);
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { submit = true; }
                ui.horizontal(|ui| {
                    if ui.button("Renomear").clicked() { submit = true; }
                    if ui.button("Cancelar").clicked() { cancel = true; }
                });
            });
        if submit {
            if let Some(r) = self.rename.take() {
                let to = with_extension(&r.path, &r.value);
                if !to.is_empty() && to != r.path { out.push(Outcome::Rename { path: r.path, to }); }
            }
        } else if cancel || !open {
            self.rename = None;
        }
    }

    fn trim_ui(&mut self, ctx: &egui::Context, vault: Option<&Vault>, p: Palette) {
        let Some(t) = self.trim.as_mut() else { return };
        let mut open = true;
        let mut submit = false;
        let mut cancel = false;
        let running = t.job.is_some();
        egui::Window::new("Cortar vídeo")
            .id(egui::Id::unique("video-trim"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(RichText::new(&t.name).size(12.5).color(p.text));
                ui.label(RichText::new(if t.duration > 0.0 { format!("Duração: {}", clock(t.duration)) } else { "Duração: desconhecida".into() }).size(11.0).color(p.muted));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Início");
                    ui.add_enabled(!running, egui::TextEdit::singleline(&mut t.start).desired_width(70.0));
                    ui.add_space(8.0);
                    ui.label("Fim");
                    ui.add_enabled(!running, egui::TextEdit::singleline(&mut t.end).desired_width(70.0));
                });
                ui.checkbox(&mut t.insert, "Pôr o corte na nota");
                if !t.insert {
                    ui.label(RichText::new("O corte fica na pasta do vídeo, sem entrar na nota.").size(10.5).color(p.faint));
                }
                if !t.error.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&t.error).size(11.5).color(p.error));
                } else if running {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Cortando…").size(11.5).color(p.muted));
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let start = parse_time(&t.start);
                    let end = parse_time(&t.end);
                    let valid = start.is_some() && end.is_some_and(|e| start.is_some_and(|s| e > s + 0.05));
                    if ui.add_enabled(!running && valid, egui::Button::new("Cortar")).clicked() { submit = true; }
                    if ui.add_enabled(!running, egui::Button::new("Fechar")).clicked() { cancel = true; }
                    if running { ui.label(RichText::new("aguarde o corte").size(10.5).color(p.faint)); }
                    ui.label(RichText::new("Sem recodificar: mais leve e na hora.").size(10.5).color(p.faint));
                });
            });
        if submit {
            if let (Some(v), Some(start), Some(end)) = (vault, parse_time(&t.start), parse_time(&t.end)) {
                if end > start + 0.05 {
                    if let Some((_w, _h, seconds)) = media_ui::video_info(&v.abs(&t.path)) {
                        if seconds > 0.0 && end > seconds + 0.05 {
                            t.error = format!("O fim passa da duração ({})", clock(seconds));
                        } else {
                            let folder = t.path.rsplit_once('/').map(|(f, _)| f.to_string()).unwrap_or_default();
                            let stem = t.name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&t.name);
                            let base = if folder.is_empty() { format!("{stem} cortado") } else { format!("{folder}/{stem} cortado") };
                            let rel = v.available_path(&base, "mp4");
                            let abs = v.abs(&rel);
                            if let Some(job) = media_ui::trim_start(&v.abs(&t.path), start, end, &abs) {
                                t.job = Some((job, rel));
                                t.error.clear();
                            } else {
                                t.error = "Não foi possível iniciar o corte.".into();
                            }
                        }
                    } else {
                        t.error = "Não foi possível ler a duração deste vídeo.".into();
                    }
                } else {
                    t.error = "O fim precisa ser depois do início.".into();
                }
            }
        }
        // The export is not interrupted by closing the window mid-flight.
        if !open && !running { cancel = true; }
        if cancel && !running {
            self.trim = None;
        }
        let _ = ctx;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_seconds_minutes_or_hours() {
        assert_eq!(parse_time("12"), Some(12.0));
        assert_eq!(parse_time("12,5"), Some(12.5));
        assert_eq!(parse_time("1:30"), Some(90.0));
        assert_eq!(parse_time("1:02:03"), Some(3723.0));
        assert_eq!(parse_time(""), None);
        assert_eq!(parse_time("abc"), None);
        assert_eq!(parse_time("-1"), None);
    }

    #[test]
    fn renaming_keeps_the_videos_extension() {
        assert_eq!(with_extension("Anexos/clipe.MP4", "roteiro"), "roteiro.MP4");
        assert_eq!(with_extension("Anexos/clipe.MP4", "roteiro.mp4"), "roteiro.mp4");
        assert_eq!(with_extension("nota", "outro"), "outro");
    }
}
