//! anima — a porta da suíte.
//!
//! Two modes, one vault. The launcher finds the apps, remembers the last
//! choice and opens the right door. No wizard, no account, no waiting.

#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]

use anima_core::update::{self, Report, Suite};
use anima_core::{
    choose_folder, discover, expected_path, signed, vault_name, Config, Install, Mode, Theme,
};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

const INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const INTER_SEMI: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const DISPLAY: &[u8] = include_bytes!("../assets/fonts/Newsreader-Italic.ttf");

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("anima {}", anima_core::VERSION);
        return Ok(());
    }
    if args.iter().any(|a| a == "--list") {
        list();
        return Ok(());
    }
    if args
        .iter()
        .any(|a| a == "--history" || a == "--history-clear" || a == "--limpar-historico")
    {
        history_cli(&args);
        return Ok(());
    }

    let mut cfg = Config::load();
    let mut open: Option<Mode> = None;
    let mut studio: Option<String> = None;
    let mut theme_set = false;
    let mut file_arg: Option<PathBuf> = None;
    let mut continue_flag = false;
    let mut verify_update: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--open" | "--mode" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("anima: --open precisa de ateliet ou techne");
                    std::process::exit(2);
                };
                match Mode::parse(v) {
                    Some(m) => open = Some(m),
                    None => {
                        eprintln!("anima: modo desconhecido: {v}");
                        std::process::exit(2);
                    }
                }
                i += 2;
            }
            "--studio" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!(
                        "anima: --studio precisa de um nome (letter, visual, cinema, audio, dev)"
                    );
                    std::process::exit(2);
                };
                studio = Some(v.clone());
                i += 2;
            }
            "--theme" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("anima: --theme precisa de dark ou light");
                    std::process::exit(2);
                };
                cfg.theme = match v.as_str() {
                    "dark" | "escuro" => Theme::Dark,
                    "light" | "claro" => Theme::Light,
                    _ => {
                        eprintln!("anima: tema desconhecido: {v}");
                        std::process::exit(2);
                    }
                };
                theme_set = true;
                i += 2;
            }
            "--vault" | "-v" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("anima: --vault precisa de um caminho");
                    std::process::exit(2);
                };
                let path = PathBuf::from(v);
                if !path.is_dir() {
                    eprintln!("anima: vault não encontrado: {}", path.display());
                    std::process::exit(2);
                }
                // Keep the config absolute: a relative path breaks the next
                // launch from another working directory.
                let path = std::fs::canonicalize(&path).unwrap_or(path);
                cfg.remember(&path);
                i += 2;
            }
            "--file" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("anima: --file precisa de um caminho");
                    std::process::exit(2);
                };
                let path = PathBuf::from(v);
                if !path.is_file() {
                    eprintln!("anima: arquivo não encontrado: {}", path.display());
                    std::process::exit(2);
                }
                // Absolute path: the mode may be launched from another cwd.
                let path = std::fs::canonicalize(&path).unwrap_or(path);
                file_arg = Some(path);
                i += 2;
            }
            "--continue" => {
                continue_flag = true;
                i += 1;
            }
            "--verify-update" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("anima: --verify-update precisa de uma pasta");
                    std::process::exit(2);
                };
                if v.starts_with("--") {
                    eprintln!("anima: --verify-update precisa de uma pasta");
                    std::process::exit(2);
                }
                verify_update = Some(PathBuf::from(v));
                i += 2;
            }
            other => {
                eprintln!("anima: argumento desconhecido: {other} (use --help)");
                std::process::exit(2);
            }
        }
    }

    if let Some(dir) = verify_update {
        let key = cfg
            .update_key
            .clone()
            .unwrap_or_else(|| signed::PINNED_UPDATE_KEY.to_string());
        return match signed::verify_update_dir(&dir, &key, &signed::SshKeygenVerifier) {
            Ok(verified) => {
                println!(
                    "anima: atualização {} aceita · chave {} · schema {}{}",
                    verified.manifest.version,
                    verified.key_id,
                    signed::MANIFEST_SCHEMA,
                    if verified.artifact_verified {
                        " · artefato confere (sha256)"
                    } else {
                        ""
                    }
                );
                Ok(())
            }
            Err(e) => {
                eprintln!("anima: atualização recusada: {e}");
                std::process::exit(1);
            }
        };
    }

    if file_arg.is_some() && continue_flag {
        eprintln!("anima: use --file ou --continue, não os dois");
        std::process::exit(2);
    }
    if file_arg.is_some() && open.is_none() {
        // Sem --open: o modo em que o arquivo foi aberto da última vez, ou o
        // último modo, ou ateliet.
        let mode = file_arg
            .as_ref()
            .and_then(|f| cfg.mode_for_file(f))
            .or(cfg.last_mode)
            .unwrap_or(Mode::Ateliet);
        open = Some(mode);
    }
    if continue_flag {
        let mode = open.unwrap_or_else(|| cfg.last_mode.unwrap_or(Mode::Ateliet));
        open = Some(mode);
        let vault = cfg.last_vault.clone().filter(|p| p.is_dir());
        match cfg.last_file_for(mode, vault.as_deref()) {
            Some(entry) if entry.path.is_file() => file_arg = Some(entry.path.clone()),
            Some(entry) => {
                eprintln!(
                    "anima: o último arquivo de {} não existe mais: {}",
                    mode.id(),
                    entry.path.display()
                );
                std::process::exit(2);
            }
            None => {
                eprintln!(
                    "anima: nenhum arquivo recente para {}; abra um com --file <caminho>",
                    mode.id()
                );
                std::process::exit(2);
            }
        }
    }

    if studio.is_some() && open.is_none() {
        eprintln!("anima: --studio precisa de --open techne");
        std::process::exit(2);
    }
    if let Some(mode) = open {
        let install = discover(mode);
        let vault = cfg.last_vault.clone().filter(|p| p.is_dir());
        if cfg.last_vault.is_some() && vault.is_none() {
            eprintln!("anima: o último vault não existe mais; abrindo no seletor");
        }
        let mut extra = Vec::new();
        if let Some(s) = studio {
            if mode != Mode::Techne {
                eprintln!("anima: --studio é só do techne");
                std::process::exit(2);
            }
            extra.push(format!("--studio={s}"));
        }
        let file = file_arg;
        return match install.launch_with_file(vault.as_deref(), file.as_deref(), &extra) {
            Ok(()) => {
                cfg.last_mode = Some(mode);
                if let Some(f) = file.as_deref() {
                    cfg.remember_file(f, Some(mode), vault.as_deref());
                }
                if let Err(e) = cfg.save() {
                    eprintln!("anima: aviso: não gravei a config: {e}");
                }
                println!(
                    "anima: {} aberto{}{}",
                    mode.id(),
                    vault
                        .as_deref()
                        .map(|v| format!(" em {}", v.display()))
                        .unwrap_or_default(),
                    file.as_deref()
                        .map(|f| format!(" · arquivo {}", f.display()))
                        .unwrap_or_default()
                );
                Ok(())
            }
            Err(e) => {
                eprintln!("anima: não consegui abrir {}: {e}", mode.id());
                std::process::exit(1);
            }
        };
    }

    if theme_set {
        let _ = cfg.save();
    }
    let vault = cfg.last_vault.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 700.0])
            .with_min_inner_size([900.0, 660.0])
            .with_title("anima"),
        ..Default::default()
    };
    eframe::run_native(
        "anima",
        options,
        Box::new(move |cc| Ok(Box::new(Anima::new(cc, cfg, vault)))),
    )
}

fn print_help() {
    println!(
        "anima {}\n\
         \n\
         uso:\n  anima                          abre a escolha de modo\n  \
         anima --list                   lista os modos e o que está instalado\n  \
         anima --open techne            abre um modo direto\n  \
         anima --vault <caminho>        escolhe o vault\n  \
         anima --theme light            força o tema\n  \
         anima --file <caminho>         abre um arquivo no último modo (ou --open)\n  \
         anima --continue               retoma o último arquivo do modo/vault\n  \
         anima --verify-update <pasta>  confere manifesto, assinatura e artefato\n  \
         anima --open techne --studio cinema --vault ~/notas\n  \
         anima --open ateliet --file ~/notas/nota.md\n  \
         anima --open ateliet --continue\n  \
         anima --open ateliet --vault ~/notas\n  \
         anima --history [--vault <caminho>]   consulta o histórico unificado do techne\n  \
         anima --history-clear [--vault <caminho>]  limpa o histórico unificado\n\
         \n\
         atalhos: 1 ateliet · 2 techne · enter abrir · t tema · esc sair",
        anima_core::VERSION
    );
}

fn list() {
    println!("anima {}", anima_core::VERSION);
    for mode in Mode::ALL {
        let install = discover(mode);
        let state = match install.display_path() {
            Some(path) => path.display().to_string(),
            None => format!("não instalado ({})", expected_path(mode).display()),
        };
        println!("  {:<8} {state}", mode.id());
    }
    let cfg = Config::load();
    match &cfg.last_vault {
        Some(v) => println!("  vault    {}", v.display()),
        None => println!("  vault    (nenhum; o app abre o seletor)"),
    }
    for mode in Mode::ALL {
        if let Some(file) = cfg.continue_file(mode, cfg.last_vault.as_deref()) {
            println!("  continuar {:<8} {}", mode.id(), file.display());
        }
    }
}

/// `anima --history` lê o diário unificado que o techne grava no cofre;
/// `--history-clear` apaga. Não abre janela nem toca no config além de ler.
fn history_cli(args: &[String]) {
    let mut vault: Option<PathBuf> = None;
    let mut clear = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--history" => {
                clear = false;
                i += 1;
            }
            "--history-clear" | "--limpar-historico" => {
                clear = true;
                i += 1;
            }
            "--vault" | "-v" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("anima: --vault precisa de um caminho");
                    std::process::exit(2);
                };
                let path = PathBuf::from(v);
                if !path.is_dir() {
                    eprintln!("anima: vault não encontrado: {}", path.display());
                    std::process::exit(2);
                }
                vault = Some(path);
                i += 2;
            }
            other => {
                eprintln!("anima: argumento desconhecido: {other} (use --help)");
                std::process::exit(2);
            }
        }
    }
    let vault = vault.or_else(|| Config::load().last_vault.filter(|p| p.is_dir()));
    let Some(vault) = vault else {
        eprintln!("anima: nenhum vault aberto; use --vault <caminho>");
        std::process::exit(2);
    };
    if clear {
        match anima_core::history::clear(&vault) {
            Ok(()) => println!("anima: histórico unificado limpo em {}", vault.display()),
            Err(e) => {
                eprintln!("anima: não consegui limpar o histórico: {e}");
                std::process::exit(1);
            }
        }
    } else {
        let log = anima_core::history::load(&vault);
        println!("{}", anima_core::history::describe(&log));
    }
}

// ── cores e tipografia ──────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct Skin {
    dark: bool,
    bg: Color32,
    panel: Color32,
    panel_hi: Color32,
    border: Color32,
    border_strong: Color32,
    text: Color32,
    muted: Color32,
    faint: Color32,
    accent: Color32,
    accent_text: Color32,
    accent_ink: Color32,
    accent_soft: Color32,
    error: Color32,
}

impl Skin {
    fn of(theme: Theme) -> Skin {
        let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
        match theme {
            Theme::Dark => Skin {
                dark: true,
                bg: Color32::from_rgb(0x12, 0x12, 0x15),
                panel: Color32::from_rgb(0x1B, 0x1B, 0x20),
                panel_hi: Color32::from_rgb(0x24, 0x24, 0x2A),
                border: Color32::from_rgb(0x2C, 0x2C, 0x33),
                border_strong: Color32::from_rgb(0x3A, 0x3A, 0x43),
                text: rgb(anima_core::PAPER),
                muted: Color32::from_rgb(0xA7, 0xA7, 0xAD),
                faint: Color32::from_rgb(0x6F, 0x6F, 0x78),
                accent: rgb(anima_core::BLUE),
                accent_text: rgb(anima_core::BLUE),
                accent_ink: rgb(anima_core::INK),
                accent_soft: Color32::from_rgb(0x22, 0x33, 0x3A),
                error: Color32::from_rgb(0xD0, 0x7A, 0x6A),
            },
            Theme::Light => Skin {
                dark: false,
                bg: Color32::from_rgb(0xEC, 0xE9, 0xE1),
                panel: rgb(anima_core::PAPER),
                panel_hi: Color32::from_rgb(0xFA, 0xF8, 0xF2),
                border: Color32::from_rgb(0xD9, 0xD4, 0xC8),
                border_strong: Color32::from_rgb(0xC3, 0xBC, 0xAC),
                text: rgb(anima_core::INK),
                muted: Color32::from_rgb(0x5F, 0x5F, 0x66),
                faint: Color32::from_rgb(0x8A, 0x86, 0x7C),
                accent: rgb(anima_core::BLUE),
                accent_text: Color32::from_rgb(0x3F, 0x6B, 0x80),
                accent_ink: rgb(anima_core::INK),
                accent_soft: Color32::from_rgb(0xD8, 0xEC, 0xF4),
                error: Color32::from_rgb(0xA8, 0x4A, 0x3A),
            },
        }
    }

    fn hover(self, c: Color32, t: f32) -> Color32 {
        mix(
            c,
            if self.dark {
                Color32::WHITE
            } else {
                Color32::BLACK
            },
            if self.dark { t } else { t * 0.6 },
        )
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert("inter".into(), Arc::new(egui::FontData::from_static(INTER)));
    fonts.font_data.insert(
        "inter-medium".into(),
        Arc::new(egui::FontData::from_static(INTER_MEDIUM)),
    );
    fonts.font_data.insert(
        "inter-semibold".into(),
        Arc::new(egui::FontData::from_static(INTER_SEMI)),
    );
    fonts.font_data.insert(
        "display".into(),
        Arc::new(egui::FontData::from_static(DISPLAY)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".into());
    fonts.families.insert(
        FontFamily::Name("medium".into()),
        vec!["inter-medium".into(), "inter".into()],
    );
    fonts.families.insert(
        FontFamily::Name("semibold".into()),
        vec!["inter-semibold".into(), "inter".into()],
    );
    fonts.families.insert(
        FontFamily::Name("display".into()),
        vec!["display".into(), "inter".into()],
    );
    ctx.set_fonts(fonts);
}

fn install_style(ctx: &egui::Context, theme: Theme) {
    let skin = Skin::of(theme);
    let egui_theme = match theme {
        Theme::Dark => egui::Theme::Dark,
        Theme::Light => egui::Theme::Light,
    };
    let mut style = (*ctx.style_of(egui_theme)).clone();
    style.text_styles = [
        (
            egui::TextStyle::Body,
            FontId::new(13.5, FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Button,
            FontId::new(13.0, FontFamily::Name("medium".into())),
        ),
        (
            egui::TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Heading,
            FontId::new(21.0, FontFamily::Name("semibold".into())),
        ),
        (
            egui::TextStyle::Monospace,
            FontId::new(11.5, FontFamily::Monospace),
        ),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    let mut v = if skin.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = skin.bg;
    v.window_fill = skin.panel;
    v.extreme_bg_color = if skin.dark {
        Color32::from_rgb(0x0D, 0x0D, 0x10)
    } else {
        Color32::from_rgb(0xE4, 0xE0, 0xD6)
    };
    v.faint_bg_color = skin.panel_hi;
    v.override_text_color = Some(skin.text);
    v.hyperlink_color = skin.accent;
    v.selection.bg_fill = skin.accent_soft;
    v.selection.stroke = Stroke::new(1.0, skin.accent);
    v.widgets.noninteractive.bg_fill = skin.panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, skin.border);
    v.widgets.inactive.bg_fill = skin.panel_hi;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, skin.border);
    v.widgets.hovered.bg_fill = skin.panel_hi;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, skin.border_strong);
    v.widgets.active.bg_fill = skin.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.0, skin.accent);
    style.visuals = v;
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
    ctx.set_theme(egui_theme);
}

// ── desenho ─────────────────────────────────────────────────────────────────

#[cfg(test)]
fn gear_points(center: Pos2, radius: f32, teeth: usize, depth: f32) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(teeth * 4);
    let n = teeth * 4;
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let r = match i % 4 {
            0 | 3 => radius * (1.0 - depth),
            _ => radius,
        };
        pts.push(center + Vec2::new(a.cos(), a.sin()) * r);
    }
    pts
}

/// A cog: a thick ring, eight teeth and the blue hub. The house mark cuts it
/// with two 13° gutters; the small icon drops them so the shape survives 32 px.
fn cog(painter: &egui::Painter, center: Pos2, radius: f32, bg: Color32, skin: Skin, gutters: bool) {
    let ink = skin.text;
    let ring = radius * 0.66;
    painter.circle_stroke(center, ring, Stroke::new(radius * 0.24, ink));
    for i in 0..8 {
        let a = i as f32 / 8.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let d = Vec2::new(a.cos(), a.sin());
        painter.line_segment(
            [center + d * (ring + radius * 0.02), center + d * radius],
            Stroke::new(radius * 0.22, ink),
        );
    }
    if gutters {
        // Four keyways at 13°, stopping before the rim: the recess of the
        // house mark, not a cut through the part.
        for k in 0..4 {
            let a = 13.0_f32.to_radians() + k as f32 * std::f32::consts::FRAC_PI_2;
            let d = Vec2::new(a.cos(), a.sin());
            painter.line_segment(
                [center + d * (radius * 0.10), center + d * (radius * 0.58)],
                Stroke::new(radius * 0.10, bg),
            );
        }
    }
    painter.circle_filled(center, radius * 0.18, skin.accent);
}

fn draw_mark(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    bg: Color32,
    skin: Skin,
    mono: bool,
) {
    cog(painter, center, radius, bg, skin, mono);
}

fn page_icon(painter: &egui::Painter, center: Pos2, size: f32, skin: Skin) {
    let r = Rect::from_center_size(center, Vec2::new(size * 0.72, size));
    painter.rect_filled(r, 2.0, skin.panel_hi);
    painter.rect_stroke(r, 2.0, Stroke::new(1.4, skin.text), StrokeKind::Inside);
    for i in 0..3 {
        let y = r.top() + size * (0.30 + i as f32 * 0.17);
        painter.line_segment(
            [
                Pos2::new(r.left() + size * 0.16, y),
                Pos2::new(r.right() - size * (0.18 + i as f32 * 0.08), y),
            ],
            Stroke::new(1.0, skin.muted),
        );
    }
    let a = 13.0_f32.to_radians();
    let d = Vec2::new(a.cos(), a.sin()) * size * 0.34;
    painter.line_segment([center - d, center + d], Stroke::new(1.6, skin.accent));
}

fn gear_icon(painter: &egui::Painter, center: Pos2, size: f32, skin: Skin) {
    cog(painter, center, size * 0.46, skin.panel, skin, true);
}

fn tracked(p: &egui::Painter, text: &str, size: f32, color: Color32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_uppercase(),
        egui::TextFormat {
            font_id: medium(size),
            color,
            extra_letter_spacing: 1.35,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(900.0);
    p.layout_job(job)
}

fn wrapped(
    p: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Arc<egui::Galley> {
    p.layout(text.to_string(), font, color, width)
}

fn hairline(painter: &egui::Painter, a: Pos2, b: Pos2, color: Color32) {
    painter.line_segment([a, b], Stroke::new(1.0, color));
}

fn paint_button(
    ui: &egui::Ui,
    rect: Rect,
    label: &str,
    primary: bool,
    enabled: bool,
    skin: Skin,
    hover: bool,
) -> egui::Response {
    let resp = ui.interact(
        rect,
        ui.scope_id()
            .with(("btn", label, rect.min.x as i32, rect.min.y as i32)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let resp = if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    let (fill, text) = if !enabled {
        (Color32::TRANSPARENT, skin.faint)
    } else if primary {
        (
            if hover {
                skin.hover(skin.accent, 0.12)
            } else {
                skin.accent
            },
            skin.accent_ink,
        )
    } else {
        (
            if hover {
                skin.panel_hi
            } else {
                Color32::TRANSPARENT
            },
            skin.muted,
        )
    };
    let stroke = if primary || !enabled {
        Stroke::NONE
    } else {
        Stroke::new(1.0, skin.border)
    };
    ui.painter()
        .rect(rect, 2.0, fill, stroke, StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        medium(12.5),
        text,
    );
    resp
}

// ── atualização ─────────────────────────────────────────────────────────────

const UPDATE_LOG_MAX: usize = 2000;

enum UpdateMsg {
    Linha(String),
    Fim(Report),
}

#[derive(Default)]
struct UpdateState {
    open: bool,
    running: bool,
    log: Vec<String>,
    status: Option<Result<(), String>>,
    suite: Option<Suite>,
    rx: Option<Receiver<UpdateMsg>>,
}

/// De onde tentamos achar a suíte: o override, o cwd, o executável e, em
/// desenvolvimento, o caminho do crate.
fn suite_start_points() -> Vec<PathBuf> {
    let mut starts = Vec::new();
    if let Some(dir) = std::env::var_os("ANIMA_SUITE") {
        starts.push(PathBuf::from(dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        starts.push(exe);
    }
    starts.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    starts
}

fn find_suite() -> Option<Suite> {
    suite_start_points()
        .into_iter()
        .find_map(|p| update::suite_root(&p))
}

// ── app ─────────────────────────────────────────────────────────────────────

struct Anima {
    config: Config,
    ateliet: Install,
    techne: Install,
    selected: Mode,
    vault: Option<PathBuf>,
    toast: Option<(String, Instant, bool)>,
    screenshot_started: Option<Instant>,
    screenshot_taken: bool,
    update: UpdateState,
}

impl Anima {
    fn new(cc: &eframe::CreationContext<'_>, config: Config, vault: Option<PathBuf>) -> Self {
        install_fonts(&cc.egui_ctx);
        install_style(&cc.egui_ctx, config.theme);
        let selected = config.last_mode.unwrap_or(Mode::Ateliet);
        let vault = vault
            .or_else(|| config.last_vault.clone())
            .filter(|p| p.is_dir());
        Anima {
            config,
            ateliet: discover(Mode::Ateliet),
            techne: discover(Mode::Techne),
            selected,
            vault,
            toast: None,
            screenshot_started: None,
            screenshot_taken: false,
            update: UpdateState::default(),
        }
    }

    /// `ANIMA_SCREENSHOT=path` saves the window after it settles, for the
    /// evidence folder and for layout work. Costs nothing unless set.
    fn screenshot_if_requested(&mut self, ctx: &egui::Context) {
        let Ok(path) = std::env::var("ANIMA_SCREENSHOT") else {
            return;
        };
        if self.screenshot_taken {
            return;
        }
        if self.screenshot_started.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let started = *self.screenshot_started.get_or_insert_with(Instant::now);
        if started.elapsed() < Duration::from_millis(900) {
            ctx.request_repaint_after(Duration::from_millis(80));
            return;
        }
        self.screenshot_taken = true;
        let path = PathBuf::from(path);
        ctx.request_screenshot(move |image| {
            let [w, h] = image.resolution();
            let (wu, hu) = (w as u32, h as u32);
            let mut rgba = Vec::with_capacity(w * h * 4);
            for px in image.pixels() {
                rgba.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
            }
            match image::save_buffer(&path, &rgba, wu, hu, image::ColorType::Rgba8) {
                Ok(()) => eprintln!("[screenshot] saved {} ({}x{})", path.display(), w, h),
                Err(e) => eprintln!("[screenshot] failed {}: {e}", path.display()),
            }
        });
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn install(&self, mode: Mode) -> &Install {
        match mode {
            Mode::Ateliet => &self.ateliet,
            Mode::Techne => &self.techne,
        }
    }

    fn note(&mut self, text: impl Into<String>, bad: bool) {
        self.toast = Some((text.into(), Instant::now(), bad));
    }

    fn save_config(&mut self) {
        if let Err(e) = self.config.save() {
            self.note(format!("não gravei a config: {e}"), true);
        }
    }

    fn open(&mut self, mode: Mode, ctx: &egui::Context) {
        let install = self.install(mode).clone();
        if !install.found() {
            self.note(
                format!(
                    "{} não está instalado em {}",
                    mode.id(),
                    expected_path(mode).display()
                ),
                true,
            );
            return;
        }
        let vault = self.vault.clone().filter(|p| p.is_dir());
        // "continuar": se há um último arquivo deste modo neste vault e ele
        // ainda existe, ele vira o argumento do modo (abre o arquivo direto).
        let file = self
            .config
            .continue_file(mode, vault.as_deref())
            .map(Path::to_path_buf);
        match install.launch_with_file(vault.as_deref(), file.as_deref(), &[]) {
            Ok(()) => {
                self.config.last_mode = Some(mode);
                if let Some(v) = vault.as_deref() {
                    self.config.remember(v);
                    self.vault = Some(v.to_path_buf());
                }
                if let Some(f) = file.as_deref() {
                    self.config.remember_file(f, Some(mode), vault.as_deref());
                }
                self.save_config();
                if self.config.stay_open {
                    self.note(format!("{} aberto", mode.id()), false);
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => self.note(format!("não consegui abrir {}: {e}", mode.id()), true),
        }
    }

    fn pick_vault(&mut self) {
        if let Some(path) = choose_folder() {
            self.config.remember(&path);
            self.vault = Some(path);
            self.save_config();
        }
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.config.theme = self.config.theme.flipped();
        install_style(ctx, self.config.theme);
        self.save_config();
    }

    /// Abre o painel e, se ninguém estiver no meio de uma atualização, começa
    /// uma. O trabalho pesado vive numa thread; a janela só recebe linhas.
    fn start_update(&mut self, ctx: &egui::Context) {
        self.update.open = true;
        if self.update.running {
            return;
        }
        self.update.log.clear();
        self.update.status = None;
        self.update.suite = None;

        let Some(suite) = find_suite() else {
            let inicio = std::env::current_dir()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "?".into());
            self.update
                .log
                .push(format!("não encontrei a suíte a partir de {inicio}."));
            self.update
                .log
                .push("procurei uma pasta com anima/, ateliet/ e techne/ (irmãos)".into());
            self.update
                .log
                .push("ou com ateliet/, techne/ e crates/anima/ (monorepo).".into());
            self.update.status = Some(Err("suíte não encontrada no disco".into()));
            return;
        };

        self.update.log.push(format!(
            "suíte em {} ({})",
            suite.root.display(),
            suite.layout.label()
        ));
        self.update.suite = Some(suite.clone());

        // A atualização só começa depois de a assinatura do manifesto e o
        // hash do artefato (quando houver) conferirem com a chave fixada.
        let key_text = self
            .config
            .update_key
            .clone()
            .unwrap_or_else(|| signed::PINNED_UPDATE_KEY.to_string());
        let manifest_dir = signed::manifest_dir();
        self.update.log.push(format!(
            "conferindo assinatura em {}",
            manifest_dir.display()
        ));
        let prepared = match update::prepare_verified(
            &suite.root,
            &manifest_dir,
            &key_text,
            &signed::SshKeygenVerifier,
        ) {
            Ok(prepared) => prepared,
            Err(e) => {
                self.update.log.push(e.clone());
                self.update.log.push(
                    "nenhum passo rodou: atualização sem assinatura válida é recusada.".into(),
                );
                self.update.status = Some(Err(e));
                return;
            }
        };
        self.update.log.push(format!(
            "assinatura válida · chave {} · versão {}{}",
            prepared.update.key_id,
            prepared.update.manifest.version,
            if prepared.update.artifact_verified {
                " · artefato confere (sha256)"
            } else {
                ""
            }
        ));
        let passos = prepared.steps;

        let (tx, rx) = mpsc::channel();
        self.update.rx = Some(rx);
        self.update.running = true;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let report = update::run(&passos, |linha| {
                let _ = tx.send(UpdateMsg::Linha(linha.to_string()));
                ctx.request_repaint();
            });
            let _ = tx.send(UpdateMsg::Fim(report));
            ctx.request_repaint();
        });
    }

    /// Consome o canal sem bloquear. Cada linha nova pede um repaint à thread.
    fn poll_update(&mut self, ctx: &egui::Context) {
        let mut linhas = Vec::new();
        let mut fim: Option<Report> = None;
        if let Some(rx) = &self.update.rx {
            loop {
                match rx.try_recv() {
                    Ok(UpdateMsg::Linha(linha)) => linhas.push(linha),
                    Ok(UpdateMsg::Fim(report)) => {
                        fim = Some(report);
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if self.update.running {
                            fim = Some(Report {
                                ok: false,
                                steps: Vec::new(),
                                output: Vec::new(),
                                error: Some("a atualização parou inesperadamente".into()),
                            });
                        }
                        break;
                    }
                }
            }
        }

        if !linhas.is_empty() {
            self.update.log.extend(linhas);
            if self.update.log.len() > UPDATE_LOG_MAX {
                let sobra = self.update.log.len() - UPDATE_LOG_MAX;
                self.update.log.drain(0..sobra);
            }
        }

        if let Some(report) = fim {
            self.update.running = false;
            self.update.rx = None;
            let ok = report.ok;
            self.update.status = Some(if ok {
                Ok(())
            } else {
                Err(report
                    .error
                    .unwrap_or_else(|| "a atualização falhou".into()))
            });
            self.update.log.push(if ok {
                "✓ concluído".into()
            } else {
                "✗ interrompido".into()
            });
            ctx.request_repaint();
        } else if self.update.running {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    /// O painel do log. Um modal de verdade bloqueia o resto da janela sem
    /// parar a thread que está compilando.
    fn update_modal(&mut self, ctx: &egui::Context, skin: Skin) {
        if !self.update.open {
            return;
        }
        let frame = egui::Frame::new()
            .fill(skin.panel)
            .stroke(Stroke::new(1.0, skin.border_strong))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(24, 20));
        let backdrop = if skin.dark {
            Color32::from_black_alpha(120)
        } else {
            Color32::from_black_alpha(70)
        };
        let mut fechar = false;
        let modal = egui::Modal::new(egui::Id::unique("atualizar-suite"))
            .frame(frame)
            .backdrop_color(backdrop)
            .show(ctx, |ui| {
                ui.set_width(600.0);
                ui.label(
                    egui::RichText::new("atualizar a suíte")
                        .font(semibold(18.0))
                        .color(skin.text),
                );
                ui.add_space(2.0);
                match &self.update.suite {
                    Some(suite) => {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                suite.root.display(),
                                suite.layout.label()
                            ))
                            .font(FontId::monospace(9.5))
                            .color(skin.faint),
                        );
                    }
                    None => {
                        ui.label(
                            egui::RichText::new("a suíte não foi encontrada a partir desta pasta")
                                .font(FontId::monospace(9.5))
                                .color(skin.faint),
                        );
                    }
                }
                ui.add_space(12.0);

                egui::Frame::new()
                    .fill(if skin.dark {
                        Color32::from_rgb(0x0D, 0x0D, 0x10)
                    } else {
                        Color32::from_rgb(0xE4, 0xE0, 0xD6)
                    })
                    .stroke(Stroke::new(1.0, skin.border))
                    .corner_radius(3.0)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(320.0)
                            .min_scrolled_height(180.0)
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let texto = if self.update.log.is_empty() {
                                    "…".to_string()
                                } else {
                                    self.update.log.join("\n")
                                };
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(texto)
                                            .font(FontId::monospace(10.5))
                                            .color(skin.muted),
                                    )
                                    .selectable(true),
                                );
                            });
                    });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if self.update.running {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("atualizando…")
                                .font(medium(11.5))
                                .color(skin.muted),
                        );
                    } else {
                        let (texto, cor) = match &self.update.status {
                            Some(Ok(())) => ("suíte atualizada".to_string(), skin.accent_text),
                            Some(Err(erro)) => (erro.clone(), skin.error),
                            None => ("pronto".to_string(), skin.muted),
                        };
                        ui.label(egui::RichText::new(texto).font(medium(11.5)).color(cor));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(104.0, 30.0), Sense::hover());
                        let hover = rect
                            .contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO));
                        if paint_button(ui, rect, "fechar", true, !self.update.running, skin, hover)
                            .clicked()
                        {
                            fechar = true;
                        }
                    });
                });
            });

        if !self.update.running && (fechar || modal.should_close()) {
            self.update.open = false;
        }
    }

    fn header(&mut self, ui: &mut egui::Ui, rect: Rect, skin: Skin, ctx: &egui::Context) -> f32 {
        let p = ui.painter().clone();
        let top = rect.top() + 26.0;
        let left = rect.left() + 36.0;
        draw_mark(
            &p,
            Pos2::new(left + 15.0, top + 15.0),
            15.0,
            skin.bg,
            skin,
            false,
        );
        p.text(
            Pos2::new(left + 42.0, top - 2.0),
            Align2::LEFT_TOP,
            "anima",
            display(31.0),
            skin.text,
        );
        p.text(
            Pos2::new(left + 132.0, top + 15.0),
            Align2::LEFT_TOP,
            "a suíte",
            medium(10.0),
            skin.faint,
        );

        // theme and version, right aligned
        let theme_label = if skin.dark { "claro" } else { "escuro" };
        let tr = p.text(
            Pos2::new(rect.right() - 36.0, top + 9.0),
            Align2::RIGHT_TOP,
            theme_label,
            medium(11.0),
            skin.muted,
        );
        let hit = Rect::from_min_max(
            Pos2::new(tr.left() - 8.0, tr.top() - 6.0),
            Pos2::new(tr.right() + 8.0, tr.bottom() + 6.0),
        );
        let resp = ui
            .interact(hit, ui.scope_id().with("theme"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.hovered() {
            p.text(
                Pos2::new(rect.right() - 36.0, top + 9.0),
                Align2::RIGHT_TOP,
                theme_label,
                medium(11.0),
                skin.text,
            );
        }
        if resp.clicked() {
            self.toggle_theme(ctx);
        }

        // atualizar a suíte, discreto, ao lado do tema
        let update_label = "atualizar";
        let medida = p.layout_no_wrap(update_label.to_string(), medium(11.0), skin.muted);
        let update_pos = Pos2::new(tr.left() - 18.0 - medida.size().x, top + 9.0);
        let update_hit =
            Rect::from_min_size(update_pos, medida.size()).expand2(Vec2::new(8.0, 6.0));
        let update_resp = ui
            .interact(update_hit, ui.scope_id().with("update"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let update_color = if update_resp.hovered() {
            skin.text
        } else {
            skin.muted
        };
        p.galley(
            update_pos,
            p.layout_no_wrap(update_label.to_string(), medium(11.0), update_color),
            update_color,
        );
        if update_resp.clicked() {
            self.start_update(ctx);
        }

        p.text(
            Pos2::new(rect.right() - 36.0, top + 27.0),
            Align2::RIGHT_TOP,
            format!("v{}", anima_core::VERSION),
            FontId::monospace(9.5),
            skin.faint,
        );
        top + 44.0
    }

    fn card(&mut self, ui: &mut egui::Ui, rect: Rect, mode: Mode, skin: Skin) -> bool {
        let p = ui.painter().clone();
        let install = self.install(mode).clone();
        let selected = self.selected == mode;
        let id = ui.scope_id().with(("card", mode.id()));
        let resp = ui
            .interact(rect, id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            self.selected = mode;
        }
        let hover = resp.hovered();
        let fill = if selected {
            mix(skin.panel, skin.accent, if skin.dark { 0.07 } else { 0.12 })
        } else if hover {
            skin.panel_hi
        } else {
            skin.panel
        };
        let border = if selected {
            skin.accent
        } else if hover {
            skin.border_strong
        } else {
            skin.border
        };
        p.rect(
            rect,
            4.0,
            fill,
            Stroke::new(if selected { 1.6 } else { 1.0 }, border),
            StrokeKind::Inside,
        );

        let x = rect.left() + 24.0;
        let y = rect.top() + 22.0;
        let icon_center = Pos2::new(x + 17.0, y + 19.0);
        match mode {
            Mode::Ateliet => page_icon(&p, icon_center, 34.0, skin),
            Mode::Techne => gear_icon(&p, icon_center, 40.0, skin),
        }
        // status dot, top right
        let dot = Pos2::new(rect.right() - 26.0, rect.top() + 25.0);
        p.circle_filled(
            dot,
            3.2,
            if install.found() {
                skin.accent
            } else {
                skin.error
            },
        );
        let status = if install.found() {
            "instalado"
        } else {
            "não encontrado"
        };
        p.text(
            dot + Vec2::new(-10.0, 0.0),
            Align2::RIGHT_CENTER,
            status,
            medium(9.0),
            if install.found() {
                skin.faint
            } else {
                skin.error
            },
        );

        p.text(
            Pos2::new(x, y + 52.0),
            Align2::LEFT_TOP,
            mode.title(),
            display(38.0),
            skin.text,
        );
        p.text(
            Pos2::new(x, y + 101.0),
            Align2::LEFT_TOP,
            mode.craft().to_uppercase(),
            medium(9.5),
            skin.accent_text,
        );
        let desc = wrapped(
            &p,
            mode.description(),
            FontId::new(12.5, FontFamily::Proportional),
            skin.muted,
            rect.width() - 48.0,
        );
        p.galley(Pos2::new(x, y + 120.0), desc, skin.muted);

        if let Some(label) = continue_label(&self.config, mode, self.vault.as_deref()) {
            p.text(
                Pos2::new(x, rect.bottom() - 84.0),
                Align2::LEFT_TOP,
                elide(&label, 54),
                medium(10.5),
                skin.accent_text,
            );
        }

        if let Some(path) = install.display_path() {
            let text = path.to_string_lossy();
            p.text(
                Pos2::new(x, rect.bottom() - 62.0),
                Align2::LEFT_TOP,
                elide(&text, 52),
                FontId::monospace(9.0),
                skin.faint,
            );
        } else {
            let text = expected_path(mode);
            p.text(
                Pos2::new(x, rect.bottom() - 62.0),
                Align2::LEFT_TOP,
                format!("esperado em {}", elide(&text.to_string_lossy(), 44)),
                FontId::monospace(9.0),
                skin.faint,
            );
        }

        let btn = Rect::from_min_max(
            Pos2::new(x, rect.bottom() - 46.0),
            Pos2::new(rect.right() - 24.0, rect.bottom() - 18.0),
        );
        let b = paint_button(
            ui,
            btn,
            if install.found() {
                "abrir  ↵"
            } else {
                "indisponível"
            },
            selected || hover,
            install.found(),
            skin,
            hover,
        );
        if b.clicked() {
            self.open(mode, ui.ctx());
        }
        if resp.double_clicked() {
            self.open(mode, ui.ctx());
        }
        hover
    }

    fn vault_panel(&mut self, ui: &mut egui::Ui, rect: Rect, skin: Skin) {
        let p = ui.painter().clone();
        p.rect(
            rect,
            4.0,
            skin.panel,
            Stroke::new(1.0, skin.border),
            StrokeKind::Inside,
        );
        let x = rect.left() + 22.0;
        p.galley(
            Pos2::new(x, rect.top() + 14.0),
            tracked(&p, "vault", 9.0, skin.faint),
            skin.faint,
        );
        match &self.vault {
            Some(v) => {
                p.text(
                    Pos2::new(x + 64.0, rect.top() + 12.0),
                    Align2::LEFT_TOP,
                    vault_name(v),
                    semibold(13.0),
                    skin.text,
                );
                p.text(
                    Pos2::new(x + 64.0, rect.top() + 34.0),
                    Align2::LEFT_TOP,
                    elide(&v.to_string_lossy(), 78),
                    FontId::monospace(9.5),
                    skin.faint,
                );
            }
            None => {
                p.text(
                    Pos2::new(x + 64.0, rect.top() + 12.0),
                    Align2::LEFT_TOP,
                    "nenhum escolhido",
                    semibold(13.0),
                    skin.muted,
                );
                p.text(
                    Pos2::new(x + 64.0, rect.top() + 34.0),
                    Align2::LEFT_TOP,
                    "o app abre no seletor de vault",
                    FontId::monospace(9.5),
                    skin.faint,
                );
            }
        }
        let choose = Rect::from_min_max(
            Pos2::new(rect.right() - 190.0, rect.top() + 20.0),
            Pos2::new(rect.right() - 100.0, rect.top() + 50.0),
        );
        if paint_button(
            ui,
            choose,
            "escolher…",
            false,
            true,
            skin,
            choose.contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO)),
        )
        .clicked()
        {
            self.pick_vault();
        }
        if let Some(v) = self.vault.clone() {
            let reveal = Rect::from_min_max(
                Pos2::new(rect.right() - 92.0, rect.top() + 20.0),
                Pos2::new(rect.right() - 18.0, rect.top() + 50.0),
            );
            if paint_button(
                ui,
                reveal,
                "revelar",
                false,
                true,
                skin,
                reveal.contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO)),
            )
            .clicked()
            {
                let _ = anima_core::reveal(&v);
            }
        }
    }

    fn recent(&mut self, ui: &mut egui::Ui, rect: Rect, skin: Skin) {
        let p = ui.painter().clone();
        p.galley(
            Pos2::new(rect.left(), rect.top() + 2.0),
            tracked(&p, "recentes", 9.0, skin.faint),
            skin.faint,
        );
        let entries: Vec<anima_core::VaultEntry> =
            self.config.recent().iter().take(4).cloned().collect();
        if entries.is_empty() {
            p.text(
                Pos2::new(rect.left() + 78.0, rect.top() + 1.0),
                Align2::LEFT_TOP,
                "o primeiro vault vira o padrão",
                FontId::new(11.5, FontFamily::Proportional),
                skin.faint,
            );
            return;
        }
        let mut x = rect.left() + 78.0;
        for entry in entries {
            let label = entry.name.clone();
            let w = 26.0
                + p.layout_no_wrap(label.clone(), medium(11.0), skin.text)
                    .size()
                    .x;
            let chip = Rect::from_min_size(Pos2::new(x, rect.top() - 6.0), Vec2::new(w, 28.0));
            if chip.right() > rect.right() {
                break;
            }
            let resp = ui
                .interact(
                    chip,
                    ui.scope_id()
                        .with(("recent", entry.path.to_string_lossy().to_string())),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(entry.path.display().to_string());
            let on = self.vault.as_deref() == Some(entry.path.as_path());
            let hover = resp.hovered();
            p.rect(
                chip,
                2.0,
                if on {
                    skin.accent_soft
                } else if hover {
                    skin.panel_hi
                } else {
                    Color32::TRANSPARENT
                },
                Stroke::new(1.0, if on { skin.accent } else { skin.border }),
                StrokeKind::Inside,
            );
            p.text(
                chip.center(),
                Align2::CENTER_CENTER,
                label,
                medium(11.0),
                if on { skin.text } else { skin.muted },
            );
            if resp.clicked() {
                self.vault = Some(entry.path.clone());
                self.config.remember(&entry.path);
                self.save_config();
            }
            x = chip.right() + 8.0;
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui, rect: Rect, skin: Skin) {
        let p = ui.painter().clone();
        let y = rect.bottom() - 34.0;
        hairline(
            &p,
            Pos2::new(rect.left() + 36.0, y - 12.0),
            Pos2::new(rect.right() - 36.0, y - 12.0),
            skin.border,
        );
        p.text(
            Pos2::new(rect.left() + 36.0, y),
            Align2::LEFT_TOP,
            "1 ateliet   2 techne   enter abrir   t tema   esc sair",
            FontId::monospace(9.5),
            skin.faint,
        );

        // keep-open toggle
        let label = "manter aberto";
        let w = p
            .layout_no_wrap(label.to_string(), medium(10.0), skin.muted)
            .size()
            .x;
        let right = rect.right() - 36.0;
        let text_x = right - w;
        let box_rect = Rect::from_center_size(Pos2::new(text_x - 12.0, y + 5.0), Vec2::splat(11.0));
        let hit = Rect::from_min_max(
            Pos2::new(box_rect.left() - 4.0, y - 6.0),
            Pos2::new(right, y + 16.0),
        );
        let resp = ui
            .interact(hit, ui.scope_id().with("stay"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        p.rect(
            box_rect,
            2.0,
            if self.config.stay_open {
                skin.accent
            } else {
                Color32::TRANSPARENT
            },
            Stroke::new(
                1.0,
                if self.config.stay_open {
                    skin.accent
                } else {
                    skin.border_strong
                },
            ),
            StrokeKind::Inside,
        );
        if self.config.stay_open {
            p.text(
                box_rect.center(),
                Align2::CENTER_CENTER,
                "✓",
                FontId::proportional(8.0),
                skin.accent_ink,
            );
        }
        p.text(
            Pos2::new(text_x, y),
            Align2::LEFT_TOP,
            label,
            medium(10.0),
            if resp.hovered() {
                skin.text
            } else {
                skin.muted
            },
        );
        if resp.clicked() {
            self.config.stay_open = !self.config.stay_open;
            self.save_config();
        }
        p.text(
            Pos2::new(text_x - 24.0, y),
            Align2::RIGHT_TOP,
            "rust · local-first",
            FontId::monospace(9.5),
            skin.faint,
        );
    }
}

impl eframe::App for Anima {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        let ctx = &ctx;
        self.screenshot_if_requested(ctx);
        self.poll_update(ctx);
        let skin = Skin::of(self.config.theme);
        if !ctx.egui_wants_keyboard_input() && !self.update.open {
            let (n1, n2, enter, esc, t) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Num1),
                    i.key_pressed(egui::Key::Num2),
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::T),
                )
            });
            if n1 {
                self.selected = Mode::Ateliet;
            }
            if n2 {
                self.selected = Mode::Techne;
            }
            if t {
                self.toggle_theme(ctx);
            }
            if enter {
                let m = self.selected;
                self.open(m, ctx);
            }
            if esc {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(skin.bg))
            .show(root, |ui| {
                let rect = ui.max_rect();
                let p = ui.painter().clone();
                let header_bottom = self.header(ui, rect, skin, ctx);

                let mut y = header_bottom + 28.0;
                p.galley(
                    Pos2::new(rect.left() + 36.0, y),
                    tracked(&p, "o lugar de escolher", 9.0, skin.faint),
                    skin.faint,
                );
                y += 20.0;
                p.text(
                    Pos2::new(rect.left() + 36.0, y),
                    Align2::LEFT_TOP,
                    "escolha o modo.",
                    display(46.0),
                    skin.text,
                );
                y += 57.0;
                p.text(
                Pos2::new(rect.left() + 37.0, y),
                Align2::LEFT_TOP,
                "o mesmo vault, dois jeitos de trabalhar. sem janela intermediária, sem espera.",
                FontId::new(12.5, FontFamily::Proportional),
                skin.muted,
            );

                let margin = 36.0;
                let gap = 18.0;
                let total = (rect.width() - margin * 2.0 - gap).max(0.0);
                // 7/5: the selected mode takes the larger field, like the
                // asymmetric pages the library showed us.
                let (w_left, w_right) = if self.selected == Mode::Ateliet {
                    (total * 0.58, total * 0.42)
                } else {
                    (total * 0.42, total * 0.58)
                };
                let cards_w = total + gap;
                let cx = rect.left() + (rect.width() - cards_w) / 2.0;
                let cards_y = y + 28.0;
                let ch = 268.0;
                let left_card = Rect::from_min_size(Pos2::new(cx, cards_y), Vec2::new(w_left, ch));
                let right_card = Rect::from_min_size(
                    Pos2::new(cx + w_left + gap, cards_y),
                    Vec2::new(w_right, ch),
                );
                self.card(ui, left_card, Mode::Ateliet, skin);
                self.card(ui, right_card, Mode::Techne, skin);

                let vault_y = cards_y + ch + 16.0;
                let vault = Rect::from_min_size(Pos2::new(cx, vault_y), Vec2::new(cards_w, 66.0));
                self.vault_panel(ui, vault, skin);
                let recent =
                    Rect::from_min_size(Pos2::new(cx, vault_y + 78.0), Vec2::new(cards_w, 24.0));
                self.recent(ui, recent, skin);

                self.footer(ui, rect, skin);

                if let Some((text, at, bad)) = self.toast.clone() {
                    if at.elapsed() < Duration::from_secs(6) {
                        let galley = wrapped(
                            &p,
                            &text,
                            FontId::new(11.5, FontFamily::Proportional),
                            if bad { skin.error } else { skin.text },
                            (rect.width() - 160.0).max(200.0),
                        );
                        let w = galley.size().x + 28.0;
                        let toast = Rect::from_min_size(
                            Pos2::new(rect.center().x - w / 2.0, rect.bottom() - 82.0),
                            Vec2::new(w, 34.0),
                        );
                        p.rect(
                            toast,
                            4.0,
                            skin.panel_hi,
                            Stroke::new(1.0, if bad { skin.error } else { skin.border }),
                            StrokeKind::Inside,
                        );
                        p.galley(
                            Pos2::new(
                                toast.left() + 14.0,
                                toast.center().y - galley.size().y / 2.0,
                            ),
                            galley,
                            skin.text,
                        );
                        ctx.request_repaint_after(Duration::from_millis(300));
                    } else {
                        self.toast = None;
                    }
                }
            });

        self.update_modal(ctx, skin);
    }
}

fn elide(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let keep = max.saturating_sub(1);
    let mut out: String = text.chars().take(keep).collect();
    out.push('…');
    out
}

/// O texto "continuar: <arquivo>" do cartão do modo: último arquivo daquele
/// modo no vault atual, se ainda existir.
fn continue_label(config: &Config, mode: Mode, vault: Option<&Path>) -> Option<String> {
    config
        .continue_file(mode, vault)
        .map(|path| format!("continuar: {}", anima_core::file_name(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elide_respeita_o_limite() {
        assert_eq!(elide("abc", 5), "abc");
        assert_eq!(elide("abcdef", 4), "abc…");
        assert_eq!(elide("abcdef", 1), "…");
    }

    #[test]
    fn o_gear_fecha_o_poligono() {
        let pts = gear_points(Pos2::new(10.0, 10.0), 20.0, 12, 0.16);
        assert_eq!(pts.len(), 48);
        let d = pts[0].distance(pts[pts.len() - 1]);
        assert!(d > 0.0);
    }

    #[test]
    fn mix_fica_entre_as_cores() {
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.0), Color32::BLACK);
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 1.0), Color32::WHITE);
    }

    #[test]
    fn rotulo_continuar_mostra_o_arquivo_do_modo_no_vault() {
        let root = std::env::temp_dir().join(format!(
            "anima-continuar-ui-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let vault = root.join("vault");
        std::fs::create_dir_all(&vault).unwrap();
        let nota = vault.join("nota.md");
        let filme = vault.join("filme.tcinema");
        std::fs::write(&nota, "oi").unwrap();
        std::fs::write(&filme, "cena").unwrap();

        let mut cfg = Config::default();
        assert_eq!(continue_label(&cfg, Mode::Ateliet, Some(&vault)), None);
        cfg.remember_file(&nota, Some(Mode::Ateliet), Some(&vault));
        assert_eq!(
            continue_label(&cfg, Mode::Ateliet, Some(&vault)).as_deref(),
            Some("continuar: nota.md")
        );
        assert_eq!(continue_label(&cfg, Mode::Techne, Some(&vault)), None);
        // outro vault não mostra o arquivo deste
        assert_eq!(continue_label(&cfg, Mode::Ateliet, None), None);

        cfg.remember_file(&filme, Some(Mode::Techne), Some(&vault));
        assert_eq!(
            continue_label(&cfg, Mode::Techne, Some(&vault)).as_deref(),
            Some("continuar: filme.tcinema")
        );
        // some quando o arquivo deixa de existir
        std::fs::remove_file(&nota).unwrap();
        assert_eq!(continue_label(&cfg, Mode::Ateliet, Some(&vault)), None);

        let _ = std::fs::remove_dir_all(&root);
    }
}
