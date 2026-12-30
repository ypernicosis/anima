//! Techne: the same vault, notes and built-in tools as Anima, drawn with
//! egui, with a separate native video companion on macOS (no GTK).

// A GUI app, not a console one: without this Windows opens a terminal window
// behind Techne. Debug builds keep the console for `cargo run` and panics.
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]

// The bundled runtime and the system one cannot both be selected.
#[cfg(all(feature = "vision", feature = "vision-dynamic"))]
compile_error!("Use `vision` (ONNX Runtime embutido) ou `vision-dynamic` (ONNX Runtime do sistema), não as duas.");

mod align;
mod app;
mod find;
mod board_ui;
mod commands;
mod color_ui;
mod daily;
mod dv;
mod editor;
mod form;
mod host;
mod images_ui;
mod journal_mode;
mod journal_ui;
mod heights;
mod live;
mod markdown;
mod media_ui;
mod music;
mod panels;
mod panes;
mod quadro_ui;
mod reader_mode;
mod reader_ui;
mod sc;
mod studios;
mod settings_pages;
mod templater;
#[cfg(test)]
pub(crate) use techne_gui::testutil;
pub(crate) use techne_gui::{config, fonts, icons, kit, theme, typo, vault};
mod tracker_mode;
mod tracker_ui;
mod update;
mod video_tools;
#[cfg(any(feature = "vision", feature = "vision-dynamic"))]
mod vision;
mod wallpaper;
mod windows;
mod writing;
mod work_video;

use std::path::PathBuf;

/// `techne <vault>` opens that vault, `techne <note>` opens the vault that
/// contains the note (the nearest folder with `.anima` or the legacy config
/// folder, or the note's own folder), and no argument reopens the last vault.
/// This is what a desktop entry or a file manager passes when the app is
/// chosen for a note.
fn vault_and_note(arg: Option<PathBuf>) -> (Option<PathBuf>, Option<String>) {
    let Some(path) = arg else { return (config::last_vault(), None) };
    let path = dunce::canonicalize(&path).unwrap_or(path);
    if path.is_dir() {
        return (Some(path), None);
    }
    if !path.is_file() {
        return (config::last_vault(), None);
    }
    let mut root = path.parent();
    while let Some(dir) = root {
        if techne_core::vault::has_config_dir(dir) {
            return (Some(dir.to_path_buf()), Some(techne_core::vault::rel_path(dir, &path)));
        }
        root = dir.parent();
    }
    // A loose note: its folder becomes the vault.
    let dir = path.parent().map(std::path::Path::to_path_buf);
    let note = path.file_name().map(|n| n.to_string_lossy().into_owned());
    (dir, note)
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The positional argument is the vault or note; `--continue` and
    // `--studio=…` are flags and may come before or after it.
    let positional = args.iter().find(|a| !a.starts_with("--")).map(|a| PathBuf::from(a.as_str()));
    let (vault, open_note) = vault_and_note(positional);
    let vault = vault.or_else(config::last_vault);
    // techne is the suite of studios; there is no notes mode here.
    let studio = true;
    let start = args.iter().find_map(|a| a.strip_prefix("--studio=").map(str::to_string))
        .or_else(|| std::env::var("TECHNE_STUDIO_KIND").ok());
    // `--continue` reopens the last work or studio touched (the launcher passes
    // it when techne is opened without a file). `--studio=` still wins.
    let resume = args.iter().any(|a| a == "--continue");
    // A fixed starting size is useful for screenshots and for testing the
    // narrow layouts without touching the saved window state.
    let size = std::env::var("ATELIET_WINDOW").ok().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some([w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?])
    });
    let mut viewport = eframe::egui::ViewportBuilder::default()
        // macOS hides the title bar under the traffic lights; the other
        // window managers keep a normal title bar, so give it a name.
        .with_title(if cfg!(target_os = "macos") { "" } else { "Techne" })
        .with_inner_size(size.unwrap_or([1280.0, 820.0]))
        .with_min_inner_size([640.0, 400.0])
        .with_app_id("techne");
    #[cfg(target_os = "macos")]
    {
        viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false);
    }
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icons/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native("Techne", options, Box::new(move |cc| {
        let mut app = app::App::new(cc, vault);
        if let Some(note) = open_note.as_deref() {
            // The session restore already ran inside `App::new`.
            app.open(note, true);
        }
        if studio {
            let kind = match start.as_deref() {
                Some("letter") | Some("literature") | Some("literatura") | Some("letras") => Some(crate::studios::Kind::Literature),
                Some("visual") => Some(crate::studios::Kind::Visual),
                Some("cinema") => Some(crate::studios::Kind::Cinema),
                Some("audio") | Some("áudio") => Some(crate::studios::Kind::Audio),
                Some("dev") | Some("developer") | Some("desenvolvimento") => Some(crate::studios::Kind::Dev),
                _ => None,
            };
            if let Some(k) = kind {
                // `enter_studio_kind` creates the Studio (already refreshed)
                // and opens `k` directly: no home pass first.
                app.enter_studio_kind(k);
            } else if resume && start.is_none() && open_note.is_none() {
                // Straight to what `Recent::last()` says was touched last, as
                // the hub's continuation would; without a history, or with a
                // work that no longer exists, it opens the hub as usual.
                let last = app.vault.as_ref().and_then(|v| {
                    let recent = crate::studios::Recent::load(&v.root);
                    recent.last().map(|touch| (touch, recent.work.clone()))
                });
                match last {
                    Some((crate::studios::LastTouched::Studio(k), _)) => app.enter_studio_kind(k),
                    Some((crate::studios::LastTouched::Work, Some(id))) => {
                        app.enter_studio();
                        if app.studio.as_ref().is_some_and(|st| st.works.find(&id).is_some()) {
                            if let Some(st) = app.studio.as_mut() {
                                st.open_work(&id);
                            }
                        }
                    }
                    _ => app.enter_studio(),
                }
            } else {
                app.enter_studio();
            }
        }
        Ok(Box::new(app))
    }))
}
