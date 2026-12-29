//! Exportar: native export screen of the book. The format picker reuses the
//! app's `ExportDialog` (shown as a modal by the host, no tab is opened) while
//! the `.ttext`/`.tbook` packages and the text import stay native here.

use super::style;
use crate::app::App;
use crate::icons;
use crate::kit;
use crate::studios::Studio;
use eframe::egui::{self, vec2, RichText};
use serde_json::json;
use techne_core::native::{Kind as NativeKind, Package};
use techne_core::scriptorium::book;

impl App {
    pub(super) fn letter_export_ttext(&mut self, st: &mut Studio, book: &str) {
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        let (title, folder) = self
            .letter_book(book)
            .map(|(b, _)| (b.title, b.folder))
            .unwrap_or_else(|| (book::title_from_name(book), String::new()));
        let text = match std::fs::read_to_string(root.join(book)) {
            Ok(t) => t,
            Err(e) => {
                st.toast = Some(format!("Não foi possível ler o livro: {e}"));
                return;
            }
        };
        let mut pkg = Package::new(
            NativeKind::Text,
            &title,
            json!({ "markdown": text, "source": book }),
        );
        pkg = pkg.with_source(book);
        let dir = if folder.trim().is_empty() {
            "Exportações".to_string()
        } else {
            format!("{}/Exportações", folder.trim_matches('/'))
        };
        let out = format!("{dir}/{}.ttext", techne_core::techne::slug(&title));
        match pkg.save(&root.join(&out)) {
            Ok(()) => {
                self.letter_written(std::slice::from_ref(&out));
                st.toast = Some(format!("Salvo em {out}"));
            }
            Err(e) => st.toast = Some(e),
        }
    }

    pub(super) fn letter_export_tbook(&mut self, st: &mut Studio, book: &str) {
        let Some((b, _)) = self.letter_book(book) else {
            st.toast = Some("Livro não encontrado.".into());
            return;
        };
        let chapters: Result<Vec<serde_json::Value>, String> = {
            let Some(v) = self.vault.as_ref() else { return };
            let Ok(ix) = v.index.read() else {
                st.toast = Some("Índice do cofre indisponível.".into());
                return;
            };
            book::chapters(&ix, &b)
                .iter()
                .map(|c| {
                    std::fs::read_to_string(v.root.join(&c.path))
                        .map(|text| json!({ "title": c.title, "path": c.path, "markdown": text }))
                        .map_err(|e| format!("Não foi possível ler {}: {e}", c.path))
                })
                .collect()
        };
        let chapters = match chapters {
            Ok(ch) => ch,
            Err(e) => {
                st.toast = Some(e);
                return;
            }
        };
        let title = b.title.clone();
        let author = b.author.clone();
        let folder = b.folder.clone();
        let mut pkg = Package::new(
            NativeKind::Book,
            &title,
            json!({ "title": title, "author": author, "chapters": chapters }),
        );
        pkg = pkg.with_source(book);
        let dir = if folder.trim().is_empty() {
            "Exportações".to_string()
        } else {
            format!("{}/Exportações", folder.trim_matches('/'))
        };
        let out = format!("{dir}/{}.tbook", techne_core::techne::slug(&title));
        let Some(root) = self.vault.as_ref().map(|v| v.root.clone()) else {
            return;
        };
        match pkg.save(&root.join(&out)) {
            Ok(()) => {
                self.letter_written(std::slice::from_ref(&out));
                st.toast = Some(format!("Livro salvo em {out}"));
            }
            Err(e) => st.toast = Some(e),
        }
    }

    pub(super) fn letter_import_text_dialog(&mut self, st: &mut Studio) {
        let Some(f) = rfd::FileDialog::new()
            .add_filter(
                "texto",
                &["ttext", "tbook", "docx", "odt", "txt", "md", "html"],
            )
            .pick_file()
        else {
            return;
        };
        let name = f
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Importado".into());
        let ext = f
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let loaded: Result<(String, String), String> = if ext == "docx" || ext == "odt" {
            std::fs::read(&f)
                .map_err(|e| e.to_string())
                .and_then(|b| {
                    if ext == "docx" {
                        techne_core::docx_import::docx(&b)
                    } else {
                        techne_core::docx_import::odt(&b)
                    }
                })
                .map(|text| (name.clone(), text))
        } else if ext == "ttext" || ext == "tbook" {
            Package::load(&f).and_then(|pkg| {
                let title = if pkg.manifest.title.trim().is_empty() {
                    name.clone()
                } else {
                    pkg.manifest.title.clone()
                };
                let md = if ext == "tbook" {
                    if let Some(md) = pkg.content.get("markdown").and_then(|m| m.as_str()) {
                        md.to_string()
                    } else {
                        let mut parts: Vec<String> = Vec::new();
                        for ch in pkg
                            .content
                            .get("chapters")
                            .and_then(|c| c.as_array())
                            .into_iter()
                            .flatten()
                        {
                            let ctitle = ch.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                            let raw = ch.get("markdown").and_then(|v| v.as_str()).unwrap_or("");
                            let body = techne_core::scriptorium::strip_frontmatter(raw);
                            if body.trim().is_empty() {
                                continue;
                            }
                            if ctitle.is_empty() {
                                parts.push(body.to_string());
                            } else {
                                parts.push(format!("## {ctitle}\n\n{body}"));
                            }
                        }
                        parts.join("\n\n")
                    }
                } else {
                    pkg.content
                        .get("markdown")
                        .and_then(|m| m.as_str())
                        .unwrap_or("")
                        .to_string()
                };
                if md.trim().is_empty() {
                    return Err(format!(
                        "O pacote .{ext} não contém texto importável (nenhum capítulo ou markdown)."
                    ));
                }
                Ok((title, md))
            })
        } else {
            std::fs::read_to_string(&f)
                .map_err(|e| e.to_string())
                .map(|text| (name.clone(), text))
        };
        match loaded {
            Ok((title, md)) => {
                let safe = techne_core::scriptorium::safe_name(&title);
                let rel = self
                    .vault
                    .as_ref()
                    .map(|v| v.available_path(&format!("Livros/{safe}"), "md"));
                let Some(rel) = rel else { return };
                match self.letter_write(&rel, &md) {
                    Ok(()) => st.toast = Some(format!("Texto importado em {rel}")),
                    Err(e) => st.toast = Some(e),
                }
            }
            Err(e) => st.toast = Some(e),
        }
    }

    pub(super) fn letter_export_ui(&mut self, st: &mut Studio, ui: &mut egui::Ui) {
        let p = self.palette;
        let book_path = {
            let Some(ws) = st.literature.workspace.as_ref() else {
                return;
            };
            ws.book.clone()
        };
        let Some((b, _)) = self.letter_book(&book_path) else {
            ui.label("Livro não encontrado.");
            return;
        };
        let out_dir_rel = if b.folder.is_empty() {
            "Exportações".to_string()
        } else {
            format!("{}/Exportações", b.folder)
        };
        let root = self
            .vault
            .as_ref()
            .map(|v| v.root.clone())
            .unwrap_or_default();
        let mut files: Vec<(String, u64, Option<std::time::SystemTime>)> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(root.join(&out_dir_rel)) {
            for e in rd.flatten() {
                if let Ok(md) = e.metadata() {
                    if md.is_file() {
                        files.push((
                            e.file_name().to_string_lossy().into_owned(),
                            md.len(),
                            md.modified().ok(),
                        ));
                    }
                }
            }
        }
        files.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));

        let mut open_dialog = false;
        let mut save_ttext = false;
        let mut save_tbook = false;
        let mut import = false;
        let mut open_path: Option<std::path::PathBuf> = None;
        let mut reveal_path: Option<std::path::PathBuf> = None;

        egui::ScrollArea::vertical()
            .id_salt("letter-export")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail = ui.available_width();
                let w = avail.min(880.0);
                let pad = ((avail - w) / 2.0).max(18.0);
                ui.add_space(10.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.label(
                            RichText::new("Exportar livro")
                                .font(kit::serif(24.0))
                                .color(p.text),
                        );
                        ui.label(
                            RichText::new(format!("{} · {}", b.title, b.author))
                                .size(12.0)
                                .color(p.faint),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "Escolha os formatos numa janela do estúdio; a exportação roda em segundo plano e salva em Exportações.",
                            )
                            .size(12.5)
                            .color(p.muted),
                        );
                        ui.add_space(10.0);
                        if kit::primary_icon(ui, icons::DOWNLOAD, "Exportar formatos…", p).clicked()
                        {
                            open_dialog = true;
                        }
                        ui.add_space(16.0);
                        style::section_head(ui, "formatos do livro", "", p);
                        ui.add_space(6.0);
                        ui.columns(2, |cols| {
                            for (i, (_, name, desc, glyph)) in
                                crate::sc::export_ui::FORMATS.iter().enumerate()
                            {
                                let col = &mut cols[i % 2];
                                style::panel_frame(p)
                                    .inner_margin(egui::Margin {
                                        left: 10,
                                        right: 10,
                                        top: 8,
                                        bottom: 8,
                                    })
                                    .show(col, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(kit::icon(*glyph, 14.0).color(p.muted));
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                ui.label(
                                                    RichText::new(*name)
                                                        .font(kit::medium(12.5))
                                                        .color(p.text),
                                                );
                                                ui.label(
                                                    RichText::new(*desc)
                                                        .size(11.0)
                                                        .color(p.faint),
                                                );
                                            });
                                        });
                                    });
                                col.add_space(6.0);
                            }
                        });
                        ui.add_space(14.0);
                        style::section_head(ui, "pacotes do techne e importação", "", p);
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                ".ttext guarda o texto do livro num pacote portátil; .tbook junta o livro e todos os capítulos. Importe .ttext, .tbook, .docx, .odt, .txt, .md ou .html como uma nota em Livros/.",
                            )
                            .size(12.0)
                            .color(p.muted),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            if kit::button(ui, Some(icons::FILE_TEXT), "Salvar .ttext", p).clicked()
                            {
                                save_ttext = true;
                            }
                            if kit::button(ui, Some(icons::BOOK), "Salvar .tbook", p).clicked() {
                                save_tbook = true;
                            }
                            if kit::button(ui, Some(icons::FOLDER_OPEN), "Importar texto…", p)
                                .clicked()
                            {
                                import = true;
                            }
                        });
                        ui.add_space(18.0);
                        style::section_head(
                            ui,
                            "exportações do livro",
                            &format!("{out_dir_rel} · {} arquivos", files.len()),
                            p,
                        );
                        ui.add_space(6.0);
                        if files.is_empty() {
                            ui.label(
                                RichText::new("Nenhum arquivo exportado ainda.")
                                    .size(12.0)
                                    .color(p.faint),
                            );
                        } else {
                            for (name, len, _) in &files {
                                style::soft_frame(p)
                                    .inner_margin(egui::Margin {
                                        left: 10,
                                        right: 8,
                                        top: 6,
                                        bottom: 6,
                                    })
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                kit::icon(
                                                    if name.ends_with(".pdf") {
                                                        icons::FILE_TEXT
                                                    } else if name.ends_with(".epub") {
                                                        icons::TABLET
                                                    } else {
                                                        icons::FILE
                                                    },
                                                    13.0,
                                                )
                                                .color(p.muted),
                                            );
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(name)
                                                            .font(kit::medium(12.5))
                                                            .color(p.text),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.label(
                                                    RichText::new(fmt_size(*len))
                                                        .size(10.5)
                                                        .color(p.faint),
                                                );
                                            });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(
                                                    egui::Align::Center,
                                                ),
                                                |ui| {
                                                    if kit::icon_button_sized(
                                                        ui,
                                                        icons::EXTERNAL_LINK,
                                                        "Abrir arquivo",
                                                        false,
                                                        p,
                                                        28.0,
                                                        13.0,
                                                    )
                                                    .clicked()
                                                    {
                                                        open_path = Some(
                                                            root.join(&out_dir_rel).join(name),
                                                        );
                                                    }
                                                    if kit::icon_button_sized(
                                                        ui,
                                                        icons::FOLDER_OPEN,
                                                        "Mostrar na pasta",
                                                        false,
                                                        p,
                                                        28.0,
                                                        13.0,
                                                    )
                                                    .clicked()
                                                    {
                                                        reveal_path =
                                                            Some(root.join(&out_dir_rel));
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(4.0);
                            }
                        }
                        ui.add_space(12.0);
                        style::hints(ui, &[("esc", "estante"), ("⌘s", "salvar")], p);
                    });
                });
                ui.add_space(26.0);
            });

        if open_dialog {
            self.open_export(&book_path);
        }
        if save_ttext {
            self.letter_export_ttext(st, &book_path);
        }
        if save_tbook {
            self.letter_export_tbook(st, &book_path);
        }
        if import {
            self.letter_import_text_dialog(st);
        }
        if let Some(p) = open_path {
            if let Err(e) = open::that(p) {
                st.toast = Some(format!("Não foi possível abrir o arquivo: {e}"));
            }
        }
        if let Some(p) = reveal_path {
            if let Err(e) = open::that(p) {
                st.toast = Some(format!("Não foi possível abrir a pasta: {e}"));
            }
        }
    }
}

fn fmt_size(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    }
}
