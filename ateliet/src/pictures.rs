//! A small picker of the vault's pictures for the Journal's material panel.
//! It reads the vault only: the image studio (shared library, CLIP search,
//! Pinterest, moodboards) lives in the techne app, not here.

use crate::kit;
use crate::theme::Palette;
use ateliet_core::images::{self, ImageEntry};
use eframe::egui::{self, Color32, RichText, Sense};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

const THUMB: u32 = 240;

pub fn thumb_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("ateliet")
        .join("thumbnails")
}

enum Thumb {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct ThumbKey {
    key: String,
    tier: u32,
}

struct Job {
    id: ThumbKey,
    abs: PathBuf,
    mtime: i64,
    size: u64,
}

struct Loader {
    queue: Mutex<VecDeque<Job>>,
    ready: Mutex<Vec<(ThumbKey, Option<egui::ColorImage>)>>,
    wake: Condvar,
}

impl Loader {
    fn start(ctx: egui::Context) -> Arc<Loader> {
        let l = Arc::new(Loader {
            queue: Mutex::new(VecDeque::new()),
            ready: Mutex::new(Vec::new()),
            wake: Condvar::new(),
        });
        let n = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 6);
        for _ in 0..n {
            let (l2, c) = (l.clone(), ctx.clone());
            std::thread::spawn(move || loop {
                let job = {
                    let mut q = l2.queue.lock().unwrap();
                    while q.is_empty() {
                        q = l2.wake.wait(q).unwrap();
                    }
                    q.pop_back()
                };
                let Some(job) = job else { continue };
                let img = preview(&job.abs, job.mtime, job.size, job.id.tier);
                l2.ready.lock().unwrap().push((job.id, img));
                c.request_repaint();
            });
        }
        l
    }
}

fn preview(abs: &Path, mtime: i64, size: u64, tier: u32) -> Option<egui::ColorImage> {
    let dir = thumb_dir();
    let cached = images::thumbnail_path(&dir, abs, mtime, size, tier);
    let img = match image::open(&cached) {
        Ok(i) => i,
        Err(_) => {
            let full = images::open_oriented(abs).ok()?;
            let (bytes, _) = images::thumbnail(&full, tier);
            if let Some(d) = cached.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(&cached, &bytes);
            image::load_from_memory(&bytes).ok()?
        }
    };
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

const TEX: egui::TextureOptions = egui::TextureOptions {
    magnification: egui::TextureFilter::Linear,
    minification: egui::TextureFilter::Linear,
    wrap_mode: egui::TextureWrapMode::ClampToEdge,
    mipmap_mode: Some(egui::TextureFilter::Linear),
};

/// The vault's pictures, for the Journal.
#[derive(Default)]
pub struct Pictures {
    entries: Vec<ImageEntry>,
    root: PathBuf,
    scanning: Option<std::sync::mpsc::Receiver<Vec<ImageEntry>>>,
    thumbs: HashMap<ThumbKey, Thumb>,
    loader: Option<Arc<Loader>>,
    query: String,
}

impl Pictures {
    /// Scan the vault once (and again when it changes), starting the
    /// background thumbnail loader.
    pub fn open(&mut self, root: &Path, ctx: &egui::Context) {
        if self.root == root {
            return;
        }
        self.root = root.to_path_buf();
        self.rescan();
        if self.loader.is_none() {
            self.loader = Some(Loader::start(ctx.clone()));
        }
    }

    pub fn rescan(&mut self) {
        if self.root.as_os_str().is_empty() {
            return;
        }
        let root = self.root.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let index_path = ateliet_core::vault::config_dir(&root).join("ateliet/images/index.bin");
            let mut index = images::Index::load(&index_path, "", 0);
            let found = images::scan(&[images::Source::vault(root)]);
            let entries = index.update_from_scan(&found);
            let _ = tx.send(entries);
        });
        self.scanning = Some(rx);
    }

    /// Picture files changed on disk.
    pub fn changed(&mut self, rels: &[String]) {
        if rels.iter().any(|r| images::is_image(r)) && !self.root.as_os_str().is_empty() {
            self.rescan();
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.scanning {
            if let Ok(entries) = rx.try_recv() {
                self.entries = entries;
                self.scanning = None;
            }
        }
        if let Some(l) = &self.loader {
            let done: Vec<_> = std::mem::take(&mut *l.ready.lock().unwrap());
            for (id, img) in done {
                let t = match img {
                    Some(img) => Thumb::Ready(ctx.load_texture(
                        format!("thumb:{}:{}", id.key, id.tier),
                        img,
                        TEX,
                    )),
                    None => Thumb::Failed,
                };
                self.thumbs.insert(id, t);
            }
        }
    }

    fn thumb(&mut self, i: usize) -> Option<egui::TextureId> {
        let e = &self.entries[i];
        let id = ThumbKey {
            key: e.key.clone(),
            tier: THUMB,
        };
        if !self.thumbs.contains_key(&id) {
            self.thumbs.insert(id.clone(), Thumb::Loading);
            if let Some(l) = &self.loader {
                l.queue.lock().unwrap().push_back(Job {
                    id: id.clone(),
                    abs: PathBuf::from(&e.abs),
                    mtime: e.mtime,
                    size: e.size,
                });
                l.wake.notify_one();
            }
        }
        match self.thumbs.get(&id) {
            Some(Thumb::Ready(t)) => Some(t.id()),
            _ => None,
        }
    }

    fn shown(&self) -> Vec<usize> {
        let q = self.query.to_lowercase();
        let mut out: Vec<usize> = (0..self.entries.len())
            .filter(|&i| {
                q.is_empty()
                    || self.entries[i].name.to_lowercase().contains(&q)
                    || self.entries[i].key.to_lowercase().contains(&q)
            })
            .collect();
        out.sort_by_key(|&i| std::cmp::Reverse(self.entries[i].created));
        out
    }

    /// The pictures in the Journal's panel: search, squares to drag onto a
    /// page.
    pub fn material_ui(&mut self, ui: &mut egui::Ui, p: Palette) {
        self.poll(ui.ctx());
        kit::search_field(ui, &mut self.query, "Buscar imagens", p);
        ui.add_space(8.0);
        let shown = self.shown();
        if shown.is_empty() {
            let text = if self.scanning.is_some() {
                "Procurando imagens…"
            } else {
                "Nenhuma imagem."
            };
            ui.label(RichText::new(text).size(12.5).color(p.faint));
            return;
        }
        let gap = 6.0;
        let avail_w = ui.available_width() - 14.0;
        let cols = ((avail_w + gap) / (96.0 + gap)).floor().max(2.0) as usize;
        let cell = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let rows = shown.len().div_ceil(cols);
        egui::ScrollArea::vertical()
            .id_salt("journal-pictures")
            .auto_shrink([false, false])
            .show_rows(ui, cell + gap, rows, |ui, range| {
                for r in range {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for c in 0..cols {
                            let Some(&i) = shown.get(r * cols + c) else {
                                break;
                            };
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(cell, cell),
                                Sense::click_and_drag(),
                            );
                            ui.painter().rect_filled(rect, 6.0, p.bg_hover);
                            if let Some(t) = self.thumb(i) {
                                let e = &self.entries[i];
                                let k = (e.width.max(1) as f32 / e.height.max(1) as f32).max(1e-3);
                                let uv = if k > 1.0 {
                                    egui::Rect::from_center_size(
                                        egui::pos2(0.5, 0.5),
                                        egui::vec2(1.0 / k, 1.0),
                                    )
                                } else {
                                    egui::Rect::from_center_size(
                                        egui::pos2(0.5, 0.5),
                                        egui::vec2(1.0, k),
                                    )
                                };
                                ui.painter().add(
                                    egui::epaint::RectShape::filled(rect, 6.0, Color32::WHITE)
                                        .with_texture(t, uv),
                                );
                            }
                            if resp.hovered() {
                                ui.painter().rect_stroke(
                                    rect,
                                    6.0,
                                    egui::Stroke::new(2.0_f32, p.accent_strong),
                                    egui::StrokeKind::Inside,
                                );
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                            if resp.drag_started() {
                                resp.dnd_set_drag_payload(crate::journal_ui::Payload::Picture(
                                    self.entries[i].key.clone(),
                                ));
                            }
                            let name = self.entries[i].name.clone();
                            resp.on_hover_text(name);
                        }
                    });
                    ui.add_space(gap - ui.spacing().item_spacing.y);
                }
            });
    }
}
