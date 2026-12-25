//! The download tool: YouTube, Instagram, X/Twitter, TikTok and anything
//! yt-dlp understands, into a folder of the vault or of the computer. Shared
//! by the cinema, the audio studio and the techne hub.

use crate::theme::Palette;
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use techne_core::fetch::{self, Mode, Record, Request};

pub struct Downloads {
    pub open: bool,
    pub url: String,
    pub mode: Mode,
    pub quality: String,
    pub playlist: bool,
    pub folder: String,
    pub log: String,
    pub busy: Option<Receiver<Result<(PathBuf, String), String>>>,
    pub recent: Vec<Record>,
    pub notice: Option<String>,
    /// The folder saved in this vault was already read.
    folder_loaded: bool,
}

impl Default for Downloads {
    fn default() -> Self {
        Downloads {
            open: false,
            url: String::new(),
            mode: Mode::Video,
            quality: "1080".into(),
            playlist: false,
            folder: "Filmes/Baixados".into(),
            log: String::new(),
            busy: None,
            recent: Vec::new(),
            notice: None,
            folder_loaded: false,
        }
    }
}

impl Downloads {
    pub fn open_video(&mut self) {
        self.open = true;
        self.mode = Mode::Video;
        if self.folder.trim().is_empty() {
            self.folder = "Filmes/Baixados".into();
        }
    }

    pub fn open_audio(&mut self) {
        self.open = true;
        self.mode = Mode::Audio;
        if self.folder.trim().is_empty() || self.folder == "Filmes/Baixados" {
            self.folder = "Áudio/Baixados".into();
        }
    }

    #[allow(dead_code)]
    pub fn refresh(&mut self, root: &Path) {
        self.recent = fetch::load_history(root);
    }

    fn start(&mut self, root: &Path) {
        if self.busy.is_some() {
            return;
        }
        let _ = fetch::save_folder(root, &self.folder);
        let req = Request {
            url: self.url.clone(),
            mode: self.mode,
            quality: self.quality.clone(),
            playlist: self.playlist,
            folder: self.folder.clone(),
        };
        let root = root.to_path_buf();
        let (tx, rx) = mpsc::channel();
        self.busy = Some(rx);
        self.log.clear();
        self.notice = Some(format!("Baixando de {}…", fetch::site(&self.url)));
        std::thread::spawn(move || {
            let r = fetch::download(&req, &root);
            let _ = tx.send(r);
        });
    }

    fn poll(&mut self, ctx: &egui::Context, root: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let Some(rx) = &self.busy else { return out };
        match rx.try_recv() {
            Ok(Ok((path, log))) => {
                self.log = log
                    .chars()
                    .rev()
                    .take(12000)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                let rel = path
                    .strip_prefix(root)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| path.to_string_lossy().into_owned());
                let title = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| rel.clone());
                let rec = Record {
                    url: self.url.clone(),
                    title,
                    path: rel,
                    site: fetch::site(&self.url).into(),
                    at: chrono::Local::now().timestamp_millis(),
                };
                if let Err(e) = fetch::add_history(root, rec) {
                    self.notice = Some(e);
                }
                self.notice = Some(format!("Baixado: {}", path.display()));
                self.recent = fetch::load_history(root);
                self.busy = None;
                out.push(path);
            }
            Ok(Err(e)) => {
                self.notice = Some(e);
                self.busy = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.notice = Some("O yt-dlp terminou sem resposta.".into());
                self.busy = None;
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(400))
            }
        }
        out
    }

    pub fn ui(&mut self, ctx: &egui::Context, root: &Path, p: Palette) -> Vec<PathBuf> {
        let done = self.poll(ctx, root);
        if !self.open {
            return done;
        }
        if !self.folder_loaded {
            self.folder_loaded = true;
            if let Some(f) = fetch::load_folder(root) {
                self.folder = f;
            }
            self.recent = fetch::load_history(root);
        }
        let mut open = self.open;
        let mut start = false;
        egui::Window::new(egui::RichText::new("baixar da internet").font(crate::kit::bold(15.0)))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(egui::RichText::new("YouTube · Instagram · X/Twitter · TikTok · Vimeo · qualquer site que o yt-dlp entenda").size(11.0).color(p.faint));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if crate::kit::chip(ui, Some(crate::icons::FILM), "vídeo", self.mode == Mode::Video, p).clicked() {
                        self.mode = Mode::Video;
                        if self.folder == "Áudio/Baixados" { self.folder = "Filmes/Baixados".into(); }
                    }
                    if crate::kit::chip(ui, Some(crate::icons::MUSIC), "áudio", self.mode == Mode::Audio, p).clicked() {
                        self.mode = Mode::Audio;
                        if self.folder == "Filmes/Baixados" { self.folder = "Áudio/Baixados".into(); }
                    }
                    if self.mode == Mode::Video {
                        ui.label(egui::RichText::new("qualidade").size(10.5).color(p.faint));
                        egui::ComboBox::from_id_salt("dl-quality").width(80.0).selected_text(&self.quality).show_ui(ui, |ui| {
                            for q in ["best", "1080", "720", "480", "360"] {
                                if ui.selectable_label(self.quality == q, q).clicked() { self.quality = q.into(); }
                            }
                        });
                    }
                    ui.checkbox(&mut self.playlist, "playlist inteira");
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.url).hint_text("cole o link do vídeo").desired_width(390.0));
                    if crate::kit::quiet(ui, Some(crate::icons::CLIPBOARD), "colar", p).clicked() {
                        if let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                            self.url = text.trim().to_string();
                        }
                    }
                    if crate::kit::primary_icon(ui, crate::icons::DOWNLOAD, if self.busy.is_some() { "baixando…" } else { "baixar" }, p).clicked() && self.busy.is_none() {
                        start = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("pasta").size(10.5).color(p.faint));
                    if ui.add(egui::TextEdit::singleline(&mut self.folder).desired_width(280.0)).changed() {
                        let _ = fetch::save_folder(root, &self.folder);
                    }
                    if crate::kit::quiet(ui, Some(crate::icons::FOLDER_OPEN), "trocar…", p).on_hover_text("Escolher a pasta no computador").clicked() {
                        let dir = fetch::resolve_dir(root, &self.folder);
                        let mut picker = rfd::FileDialog::new();
                        picker = picker.set_directory(if dir.is_dir() { dir.as_path() } else { root });
                        if let Some(picked) = picker.pick_folder() {
                            self.folder = picked.display().to_string();
                            let _ = fetch::save_folder(root, &self.folder);
                        }
                    }
                    let outside = Path::new(self.folder.trim()).is_absolute();
                    ui.label(egui::RichText::new(if outside { "no computador" } else { "no cofre" }).size(10.0).color(p.faint));
                });
                let dest = fetch::resolve_dir(root, &self.folder);
                ui.add(egui::Label::new(egui::RichText::new(dest.display().to_string()).size(9.5).color(p.faint)).truncate()).on_hover_text("O arquivo é salvo exatamente aqui");
                if let Some(n) = &self.notice {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(n).size(11.0).color(if n.contains("Baixado") { p.accent_strong } else { p.muted }));
                }
                if !self.log.is_empty() {
                    egui::ScrollArea::vertical().max_height(80.0).id_salt("dl-log").show(ui, |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&self.log).monospace().size(9.5).color(p.faint)).wrap());
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("recentes · {}", self.recent.len())).font(crate::kit::medium(11.0)).color(p.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::kit::quiet(ui, Some(crate::icons::TRASH_2), "limpar histórico", p).clicked() {
                            let _ = std::fs::remove_file(fetch::history_path(root));
                            self.recent.clear();
                        }
                    });
                });
                egui::ScrollArea::vertical().max_height(180.0).id_salt("dl-recent").show(ui, |ui| {
                    if self.recent.is_empty() {
                        ui.label(egui::RichText::new("nada baixado ainda").size(11.0).color(p.faint));
                    }
                    for r in &self.recent {
                        ui.horizontal(|ui| {
                            ui.label(crate::kit::icon(crate::icons::FILM, 12.0).color(p.accent_strong));
                            ui.label(egui::RichText::new(&r.title).size(11.5).color(p.text));
                            ui.label(egui::RichText::new(&r.site).size(10.0).color(p.faint));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if crate::kit::quiet(ui, Some(crate::icons::EXTERNAL_LINK), "abrir", p).clicked() {
                                    let _ = open::that(root.join(&r.path));
                                }
                            });
                        });
                    }
                });
            });
        if start {
            self.start(root);
        }
        self.open = open;
        done
    }
}
