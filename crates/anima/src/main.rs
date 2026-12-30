//! anima — a porta da suíte.
//!
//! Two modes, one vault. The launcher finds the apps, remembers the last
//! choice and opens the right door. No wizard, no account, no waiting.

#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]

use anima_core::input::{self, InputError};
use anima_core::update::{self, Report, Suite};
use anima_core::{discover, expected_path, signed, vault_name, Config, Install, Mode, Theme};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const INTER_SEMI: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const DISPLAY: &[u8] = include_bytes!("../assets/fonts/Newsreader-Italic.ttf");

/// Versão do release: lê `anima.version` do bundle instalado; em dev/testes
/// cai para a versão do pacote `anima` (a mesma do Cargo.toml da raiz).
fn app_version() -> &'static str {
    static CACHED: OnceLock<String> = OnceLock::new();
    CACHED
        .get_or_init(|| {
            anima_core::installed_version_file()
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
        })
        .as_str()
}

/// Flags que aceitam `--flag=valor` (Postel): viram `--flag valor` antes do
/// laço de parsing. `--help` e `--version` não mudam.
fn expand_equals(args: Vec<String>) -> Vec<String> {
    const FLAGS: [&str; 7] = [
        "--open",
        "--mode",
        "--vault",
        "--file",
        "--studio",
        "--theme",
        "--verify-update",
    ];
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        if let Some((flag, value)) = arg.split_once('=') {
            if FLAGS.contains(&flag) {
                out.push(flag.to_string());
                out.push(value.to_string());
                continue;
            }
        }
        out.push(arg);
    }
    out
}

/// Os estúdios que o techne aceita em `--studio`.
const STUDIOS: [&str; 5] = ["letter", "visual", "cinema", "audio", "dev"];

fn cwd_or_dot() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Mensagem de erro do CLI para um caminho inválido: causa + dica.
fn path_error(what: &str, raw: &str, err: InputError, example: &str) -> String {
    let cause = match err {
        InputError::Vazio => "o caminho está vazio".to_string(),
        other => format!("{other}: {}", raw.trim()),
    };
    format!("anima: {what}: {cause}. dica: use um caminho existente, ex.: {example}")
}

fn main() -> eframe::Result {
    let args = expand_equals(std::env::args().skip(1).collect());
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("anima {}", app_version());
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

    let (mut cfg, config_warning) = Config::load_checked();
    let mut open: Option<Mode> = None;
    let mut studio: Option<String> = None;
    let mut theme_set = false;
    let mut file_arg: Option<PathBuf> = None;
    let mut continue_flag = false;
    let mut verify_update: Option<PathBuf> = None;
    let mut do_update = false;
    let mut update_status = false;
    let cwd = cwd_or_dot();
    let home = dirs::home_dir();
    let home = home.as_deref();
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
                        "anima: --studio precisa de um nome (letter, visual, cinema, audio ou dev)"
                    );
                    std::process::exit(2);
                };
                if !STUDIOS.contains(&v.as_str()) {
                    eprintln!(
                        "anima: estúdio desconhecido: {v}; use letter, visual, cinema, audio ou dev"
                    );
                    std::process::exit(2);
                }
                studio = Some(v.clone());
                i += 2;
            }
            "--theme" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("anima: --theme precisa de dark ou light");
                    std::process::exit(2);
                };
                match input::parse_theme_input(v) {
                    Ok(t) => cfg.theme = t,
                    Err(_) => {
                        eprintln!(
                            "anima: tema desconhecido: {v}; use dark ou light (aceita escuro/claro, sem diferenciar maiúsculas)"
                        );
                        std::process::exit(2);
                    }
                }
                theme_set = true;
                i += 2;
            }
            "--vault" | "-v" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("anima: --vault precisa de um caminho");
                    std::process::exit(2);
                };
                // Keep the config absolute: a relative path breaks the next
                // launch from another working directory.
                match input::normalize_vault_input(v, &cwd, home) {
                    Ok(path) => cfg.remember(&path),
                    Err(e) => {
                        eprintln!(
                            "{}",
                            path_error(
                                "vault não encontrado",
                                v,
                                e,
                                "anima --vault \"~/notas\" ou --vault=/caminho/da/pasta"
                            )
                        );
                        std::process::exit(2);
                    }
                }
                i += 2;
            }
            "--file" => {
                let Some(v) = args.get(i + 1) else {
                    eprintln!("anima: --file precisa de um caminho");
                    std::process::exit(2);
                };
                // Absolute path: the mode may be launched from another cwd.
                match input::normalize_file_input(v, &cwd, home) {
                    Ok(path) => file_arg = Some(path),
                    Err(e) => {
                        eprintln!(
                            "{}",
                            path_error(
                                "arquivo não encontrado",
                                v,
                                e,
                                "anima --open ateliet --file \"~/notas/nota.md\""
                            )
                        );
                        std::process::exit(2);
                    }
                }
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
                verify_update = Some(input::split_input(v, &cwd, home));
                i += 2;
            }
            "--update" => {
                do_update = true;
                i += 1;
            }
            "--update-status" => {
                update_status = true;
                i += 1;
            }
            other => {
                eprintln!("anima: argumento desconhecido: {other} (use --help)");
                std::process::exit(2);
            }
        }
    }

    // Caminhos CLI avisam no stderr; a janela mostra o aviso como toast.
    let cli_path = verify_update.is_some()
        || do_update
        || update_status
        || file_arg.is_some()
        || continue_flag
        || open.is_some()
        || studio.is_some();
    if cli_path {
        if let Some(w) = &config_warning {
            eprintln!("anima: aviso: {w}");
        }
    }

    if let Some(dir) = verify_update {
        let key = update::resolve_update_key(cfg.update_key.as_deref());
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

    if update_status {
        return update_status_cli(&cfg);
    }
    if do_update {
        return update_cli(&cfg);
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
        // `last_file_for` já pula entradas apagadas e devolve o primeiro
        // arquivo do par (modo, vault) que ainda existe.
        match cfg.last_file_for(mode, vault.as_deref()) {
            Some(entry) => file_arg = Some(entry.path.clone()),
            None => {
                let missing = cfg
                    .recent_files()
                    .iter()
                    .find(|f| f.mode == Some(mode) && f.vault.as_deref() == vault.as_deref());
                match missing {
                    Some(entry) => eprintln!(
                        "anima: o último arquivo de {} não existe mais: {}",
                        mode.id(),
                        entry.path.display()
                    ),
                    None => eprintln!(
                        "anima: nenhum arquivo recente para {}; abra um com --file <caminho>",
                        mode.id()
                    ),
                }
                std::process::exit(2);
            }
        }
    }

    // Tesler: pedir um estúdio já diz o modo; só techne tem estúdios.
    if studio.is_some() && open.is_none() {
        open = Some(Mode::Techne);
    }
    if let Some(mode) = open {
        let install = discover(mode);
        let file = file_arg;
        // `--file` deriva o cofre do próprio arquivo (`.anima` acima, ou a
        // pasta dele): um arquivo de outro cofre não é lembrado no cofre errado.
        let derived_vault = file.as_deref().and_then(anima_core::vault_of);
        let vault = derived_vault.or_else(|| cfg.last_vault.clone().filter(|p| p.is_dir()));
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
        return match install.launch_with_file(vault.as_deref(), file.as_deref(), &extra) {
            Ok(()) => {
                cfg.last_mode = Some(mode);
                if let Some(f) = file.as_deref() {
                    if let Some(v) = vault.as_deref() {
                        cfg.remember(v);
                    }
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
            .with_title("anima")
            .with_app_id("anima"),
        ..Default::default()
    };
    eframe::run_native(
        "anima",
        options,
        Box::new(move |cc| Ok(Box::new(Anima::new(cc, cfg, vault, config_warning)))),
    )
}

/// `anima --update`: aplica a atualização verificada da suíte inteira (o que o
/// botão do lançador, o Ateliet e o Techne usam). Os mesmos passos do modal,
/// linha a linha em stdout para quem chamou acompanhar.
fn update_cli(cfg: &Config) -> eframe::Result {
    use std::io::Write;
    let key = update::resolve_update_key(cfg.update_key.as_deref());
    let manifest_dir = signed::manifest_dir();
    if std::env::var("ANIMA_UPDATE_FETCH").as_deref() == Ok("1")
        && std::env::var("ANIMA_UPDATE_OFFLINE").as_deref() != Ok("1")
    {
        match update::sync_remote_manifest(&manifest_dir, &key, &signed::SshKeygenVerifier) {
            Ok(Some(v)) => eprintln!("anima: manifesto remoto verificado · versão {v}"),
            Ok(None) => {}
            Err(e) => eprintln!("anima: aviso: {e}"),
        }
    }
    let suite = find_suite();
    let prepared = match update::prepare_verified(
        suite.as_ref().map(|s| s.root.as_path()),
        &manifest_dir,
        &key,
        &signed::SshKeygenVerifier,
    ) {
        Ok(prepared) => prepared,
        Err(e) => {
            eprintln!("anima: {e}");
            std::process::exit(1);
        }
    };
    let versao = prepared.update.manifest.version.clone();
    let metodo = match &prepared.method {
        update::UpdateMethod::Artifact(install) => {
            let pacote = install
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("artefato");
            format!(
                "pacote assinado {pacote} · anima, ateliet e techne · destino {}",
                install.target.display()
            )
        }
        update::UpdateMethod::Source(steps) => format!(
            "código-fonte · {} passos · anima, ateliet e techne · bundle --skip-build",
            steps.len()
        ),
    };
    println!("anima: atualização {versao} · {metodo}");
    let _ = std::io::stdout().flush();
    let report = update::execute(&prepared, |line| {
        println!("{line}");
        let _ = std::io::stdout().flush();
    });
    if report.ok {
        println!("✓ suíte atualizada · versão {versao} · anima, ateliet e techne");
        let _ = std::io::stdout().flush();
        Ok(())
    } else {
        let erro = report
            .error
            .unwrap_or_else(|| "a atualização da suíte falhou".into());
        eprintln!("anima: {erro}");
        std::process::exit(1);
    }
}

/// `anima --update-status`: diz se o manifesto assinado em
/// `signed::manifest_dir()` é mais novo que esta versão, em JSON de uma linha.
/// Sem manifesto, responde `available: false` (não é erro); assinatura
/// inválida é recusada com exit 1.
fn update_status_cli(cfg: &Config) -> eframe::Result {
    let key = update::resolve_update_key(cfg.update_key.as_deref());
    let dir = signed::manifest_dir();
    if std::env::var("ANIMA_UPDATE_FETCH").as_deref() == Ok("1")
        && std::env::var("ANIMA_UPDATE_OFFLINE").as_deref() != Ok("1")
    {
        if let Err(e) = update::sync_remote_manifest(&dir, &key, &signed::SshKeygenVerifier) {
            eprintln!("anima: aviso: {e}");
        }
    }
    let check = if dir.join(signed::MANIFEST_FILE).is_file() {
        match update::check_signed_update(
            &dir,
            &key,
            &signed::SshKeygenVerifier,
            app_version(),
        ) {
            Ok(check) => check,
            Err(e) => {
                eprintln!("anima: {e}");
                std::process::exit(1);
            }
        }
    } else {
        update::UpdateCheck {
            available: false,
            current: app_version().to_string(),
            latest: app_version().to_string(),
            notes: None,
            artifact: None,
            source: "sem manifesto assinado".into(),
            key_id: String::new(),
        }
    };
    match serde_json::to_string(&check) {
        Ok(json) => println!("{json}"),
        Err(e) => {
            eprintln!("anima: não consegui serializar o estado da atualização: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn print_help() {
    println!(
        "anima {}\n\
         \n\
         uso:\n  anima                          abre a escolha de modo\n  \
         anima --list                   lista os modos e o que está instalado\n  \
         anima --open techne            abre um modo direto\n  \
         anima --studio cinema          abre o techne direto no estúdio (implica techne)\n  \
         anima --vault <caminho>        escolhe o vault\n  \
         anima --theme light            força o tema\n  \
         anima --file <caminho>         abre um arquivo no último modo (ou --open)\n  \
         anima --continue               retoma o último arquivo do modo/vault\n  \
         anima --verify-update <pasta>  confere manifesto, assinatura e artefato\n  \
         anima --update                 atualiza a suíte inteira (anima, ateliet e techne)\n  \
         anima --update-status          estado do manifesto assinado em JSON\n  \
         anima --open techne --studio cinema --vault ~/notas\n  \
         anima --studio cinema --vault ~/notas\n  \
         anima --open ateliet --file ~/notas/nota.md\n  \
         anima --open ateliet --continue\n  \
         anima --open ateliet --vault ~/notas\n  \
         anima --history [--vault <caminho>]   consulta o histórico unificado do techne\n  \
         anima --history-clear [--vault <caminho>]  limpa o histórico unificado\n\
         \n\
         atalhos: 1 ateliet · 2 techne · enter abrir · t tema · esc sair",
        app_version()
    );
}

fn list() {
    println!("anima {}", app_version());
    for mode in Mode::ALL {
        let install = discover(mode);
        let state = match install.display_path() {
            Some(path) => path.display().to_string(),
            None => format!("não instalado ({})", expected_path(mode).display()),
        };
        println!("  {:<8} {state}", mode.id());
    }
    let (cfg, warning) = Config::load_checked();
    if let Some(w) = warning {
        eprintln!("anima: aviso: {w}");
    }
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
                let cwd = cwd_or_dot();
                let home = dirs::home_dir();
                match input::normalize_vault_input(v, &cwd, home.as_deref()) {
                    Ok(path) => vault = Some(path),
                    Err(e) => {
                        eprintln!(
                            "{}",
                            path_error(
                                "vault não encontrado",
                                v,
                                e,
                                "anima --history --vault \"~/notas\""
                            )
                        );
                        std::process::exit(2);
                    }
                }
                i += 2;
            }
            other => {
                eprintln!("anima: argumento desconhecido: {other} (use --help)");
                std::process::exit(2);
            }
        }
    }
    let (cfg, warning) = Config::load_checked();
    if let Some(w) = warning {
        eprintln!("anima: aviso: {w}");
    }
    let vault = vault.or_else(|| cfg.last_vault.filter(|p| p.is_dir()));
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
    // O log técnico usa a família monoespaçada; símbolos como "✗" não vêm na
    // fonte padrão de código, então a Inter entra como fallback no fim.
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("inter".into());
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
    // Fitts: nenhum alvo clicável do lançador fica abaixo de ~30 px.
    style.spacing.interact_size = Vec2::new(36.0, 30.0);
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

/// Quanto uma cor sob o ponteiro pressionado é escurecida (Doherty: o
/// pressionado aparece no primeiro frame, não no clique).
fn press_mix(active: bool, down: bool) -> f32 {
    if active && down {
        0.20
    } else {
        0.0
    }
}

/// Cor de repouso misturada para baixo (~20% mais escura) enquanto pressionada.
fn pressed_color(base: Color32, active: bool, down: bool) -> Color32 {
    mix(base, Color32::BLACK, press_mix(active, down))
}

/// Cor de um clique desenhado à mão (link, chip, caixa): repouso → realce no
/// hover → ~20% mais escura quando pressionado.
fn link_press_color(rest: Color32, hover: Color32, hovered: bool, down: bool) -> Color32 {
    if down {
        pressed_color(hover, true, true)
    } else if hovered {
        hover
    } else {
        rest
    }
}

fn paint_button(
    ui: &egui::Ui,
    rect: Rect,
    label: &str,
    primary: bool,
    enabled: bool,
    skin: Skin,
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
    let down = enabled && resp.is_pointer_button_down_on();
    let hover = enabled && resp.hovered();
    let (fill, text) = if !enabled {
        (Color32::TRANSPARENT, skin.faint)
    } else if primary {
        let base = if down {
            pressed_color(skin.accent, true, true)
        } else if hover {
            skin.hover(skin.accent, 0.12)
        } else {
            skin.accent
        };
        (base, skin.accent_ink)
    } else {
        let base = if hover || down {
            skin.panel_hi
        } else {
            Color32::TRANSPARENT
        };
        (
            if down {
                pressed_color(base, true, true)
            } else {
                base
            },
            pressed_color(skin.muted, true, down),
        )
    };
    let stroke = if primary || !enabled {
        Stroke::NONE
    } else {
        Stroke::new(
            1.0,
            if down {
                skin.border_strong
            } else {
                skin.border
            },
        )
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
    /// Suíte localizada no disco: aparece no cabeçalho do modal mesmo se a
    /// assinatura for recusada antes de montar o plano.
    Suite(Suite),
    /// Suíte encontrada (se houver) e plano conferido (assinatura + artefato):
    /// preenche `suite`, `total`, `version` e o caminho escolhido no estado
    /// antes das linhas dos passos.
    Plano {
        suite: Option<Suite>,
        total: usize,
        version: Option<String>,
        artifact: bool,
    },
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
    /// Nº de passos do plano em execução (0 = nem chegou a montar o plano).
    total: usize,
    /// Versão do manifesto verificado.
    version: Option<String>,
    /// O plano usa um pacote assinado (não precisa do repositório local).
    artifact: bool,
    /// O log técnico começa fechado (carga cognitiva).
    details_open: bool,
    /// Relatório final da última tentativa (passos e erro).
    last: Option<Report>,
}

/// Quantos passos o log mostra iniciados: `update::run` ecoa `$ comando`
/// antes de rodar cada passo.
fn update_started(log: &[String]) -> usize {
    log.iter().filter(|l| l.starts_with("$ ")).count()
}

/// Progresso derivado do log: `(done, total)`.
/// `done` = iniciados - 1 enquanto roda (o passo atual ainda não acabou) e
/// `total` no sucesso; no erro, só os passos anteriores ao que falhou contam.
fn step_progress(log: &[String], total: usize, running: bool, ok: bool) -> (usize, usize) {
    if total == 0 {
        return (0, 0);
    }
    if !running && ok {
        return (total, total);
    }
    let started = update_started(log);
    (started.saturating_sub(1).min(total), total)
}

/// Fração preenchida da barra de progresso, sempre em 0.0..=1.0.
fn progress_fraction(done: usize, total: usize) -> f32 {
    if total == 0 {
        0.0
    } else {
        (done as f32 / total as f32).clamp(0.0, 1.0)
    }
}

/// Rótulo curto acima da barra: "passo 2 de 7 · faltam 5", "concluída · 7 de 7".
fn progress_label(log: &[String], total: usize, running: bool, ok: bool) -> String {
    if total == 0 {
        return if running {
            "preparando…".into()
        } else {
            "nenhum passo rodou".into()
        };
    }
    let (done, total) = step_progress(log, total, running, ok);
    if !running && ok {
        return format!("concluída · {total} de {total}");
    }
    let started = update_started(log).max(1).min(total);
    if !running {
        format!("interrompida no passo {started} de {total}")
    } else {
        let faltam = total.saturating_sub(done);
        format!("passo {started} de {total} · faltam {faltam}")
    }
}

/// Linha de status curta no lugar do log monolítico.
fn short_status(log: &[String], running: bool, ok: bool) -> String {
    if running {
        match log.iter().rev().find(|l| !l.trim().is_empty()) {
            Some(line) => elide(line, 88),
            None => "conferindo assinatura…".into(),
        }
    } else if ok {
        "suíte atualizada".into()
    } else {
        "a atualização parou".into()
    }
}

/// Rótulo do passo + barra fina de 4 px com largura proporcional ao progresso.
fn progress_bar(
    ui: &mut egui::Ui,
    log: &[String],
    total: usize,
    running: bool,
    ok: bool,
    skin: Skin,
) {
    ui.label(
        egui::RichText::new(progress_label(log, total, running, ok))
            .font(medium(11.5))
            .color(skin.muted),
    );
    ui.add_space(6.0);
    let (done, total) = step_progress(log, total, running, ok);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 4.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, skin.border);
    let frac = progress_fraction(done, total);
    if frac > 0.0 {
        let w = (rect.width() * frac).max(4.0);
        let fill = Rect::from_min_size(rect.min, Vec2::new(w, rect.height()));
        p.rect_filled(fill, 2.0, skin.accent);
    }
}

/// O log técnico sob demanda: só aparece com "detalhes técnicos" aberto.
fn log_area(ui: &mut egui::Ui, log: &[String], skin: Skin, max_height: f32) {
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
                .max_height(max_height)
                .min_scrolled_height(max_height.min(160.0))
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let texto = if log.is_empty() {
                        "…".to_string()
                    } else {
                        log.join("\n")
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
}

/// Toggle discreto do log técnico, com alvo de 32 px de altura e pressionado
/// imediato.
fn details_toggle(ui: &mut egui::Ui, open: bool, skin: Skin) -> bool {
    let label = if open {
        "▾ ocultar detalhes técnicos"
    } else {
        "▸ detalhes técnicos"
    };
    let measure = ui
        .painter()
        .layout_no_wrap(label.to_string(), medium(10.5), skin.muted);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(measure.size().x + 12.0, 32.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let down = resp.is_pointer_button_down_on();
    let color = link_press_color(skin.muted, skin.text, resp.hovered(), down);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), medium(10.5), color);
    let pos = Pos2::new(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, color);
    resp.clicked()
}

/// Botão do modal com 32 px de altura (Fitts).
fn modal_button(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    primary: bool,
    enabled: bool,
    skin: Skin,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
    paint_button(ui, rect, label, primary, enabled, skin)
}

// ── geometria do lançador ───────────────────────────────────────────────────

const CARD_H: f32 = 268.0;
const VAULT_PANEL_H: f32 = 104.0;

/// (rótulo continuar, caminho do app, botão): mesma coluna, dentro do cartão
/// de 268 px, sem sobreposição — rótulo → 8 px → botão → 7 px → caminho.
fn card_footer_rects(card: Rect, has_continue: bool) -> (Option<Rect>, Rect, Rect) {
    let left = card.left() + 24.0;
    let right = card.right() - 24.0;
    let button = Rect::from_min_max(
        Pos2::new(left, card.bottom() - 26.0 - 32.0),
        Pos2::new(right, card.bottom() - 26.0),
    );
    let path = Rect::from_min_size(
        Pos2::new(left, card.bottom() - 19.0),
        Vec2::new(right - left, 12.0),
    );
    let cont = has_continue.then(|| {
        Rect::from_min_size(
            Pos2::new(left, button.top() - 8.0 - 13.0),
            Vec2::new(right - left, 13.0),
        )
    });
    (cont, path, button)
}

/// (escolher, revelar) na linha de cima do painel do vault: 96×32 e 80×32.
fn vault_button_rects(panel: Rect) -> (Rect, Rect) {
    let y = panel.top() + 14.0;
    let reveal = Rect::from_min_size(
        Pos2::new(panel.right() - 18.0 - 80.0, y),
        Vec2::new(80.0, 32.0),
    );
    let choose = Rect::from_min_size(
        Pos2::new(reveal.left() - 8.0 - 96.0, y),
        Vec2::new(96.0, 32.0),
    );
    (choose, reveal)
}

/// Faixa dos chips de recentes na linha de baixo do painel do vault (32 px).
fn vault_recent_rect(panel: Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(panel.left() + 22.0, panel.top() + 64.0),
        Vec2::new(panel.width() - 40.0, 32.0),
    )
}

/// Teclado do lançador: 1/2 e setas só trocam o destaque; enter abre (em `ui`).
fn next_selection(current: Mode, n1: bool, n2: bool, left: bool, right: bool) -> Mode {
    if n1 || left {
        Mode::Ateliet
    } else if n2 || right {
        Mode::Techne
    } else {
        current
    }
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
    update::find_suite_in(&suite_start_points())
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
    /// Escolha de pasta em andamento (o `osascript` roda fora da UI).
    vault_pick: Option<Receiver<Option<PathBuf>>>,
    /// Aviso de config não entendida (preservada em `.bak`): vira toast de
    /// erro no primeiro quadro da janela.
    config_warning: Option<String>,
}

impl Anima {
    fn new(
        cc: &eframe::CreationContext<'_>,
        config: Config,
        vault: Option<PathBuf>,
        config_warning: Option<String>,
    ) -> Self {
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
            vault_pick: None,
            config_warning,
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
        // Tesler/Parkinson: sem arquivo recente, o techne ainda retoma o último
        // estúdio ou obra (o hub é o fallback dentro do próprio techne).
        let mut extra: Vec<String> = Vec::new();
        if mode == Mode::Techne && file.is_none() {
            extra.push("--continue".into());
        }
        match install.launch_with_file(vault.as_deref(), file.as_deref(), &extra) {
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

    /// Dispara o seletor nativo numa thread: a janela continua respondendo
    /// (e mostra "escolhendo…") enquanto o `osascript` espera a pessoa.
    fn pick_vault(&mut self, ctx: &egui::Context) {
        if self.vault_pick.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.vault_pick = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let picked = anima_core::choose_folder();
            let _ = tx.send(picked);
            ctx.request_repaint();
        });
    }

    /// Drena a escolha de pasta sem bloquear; pede repaint curto enquanto
    /// o seletor está aberto.
    fn poll_vault_pick(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.vault_pick.as_ref() else {
            return;
        };
        let finished = match rx.try_recv() {
            Ok(picked) => Some(picked),
            Err(mpsc::TryRecvError::Disconnected) => Some(None),
            Err(mpsc::TryRecvError::Empty) => None,
        };
        match finished {
            Some(Some(path)) => {
                self.vault_pick = None;
                self.config.remember(&path);
                self.vault = Some(path);
                self.save_config();
            }
            Some(None) => self.vault_pick = None,
            None => ctx.request_repaint_after(Duration::from_millis(80)),
        }
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.config.theme = self.config.theme.flipped();
        install_style(ctx, self.config.theme);
        self.save_config();
    }

    /// Abre o painel e, se ninguém estiver no meio de uma atualização, começa
    /// uma. Otimista (Doherty): o modal abre no mesmo frame do clique, com
    /// `running = true` e "conferindo assinatura…"; achar a suíte, conferir a
    /// assinatura e o sha256 (ssh-keygen) e rodar os passos vive tudo numa
    /// thread. A janela só recebe mensagens pelo canal.
    fn start_update(&mut self, ctx: &egui::Context) {
        self.update.open = true;
        if self.update.running {
            return;
        }
        self.update.log.clear();
        self.update.status = None;
        self.update.suite = None;
        self.update.total = 0;
        self.update.version = None;
        self.update.artifact = false;
        self.update.details_open = false;
        self.update.last = None;

        let (tx, rx) = mpsc::channel();
        self.update.rx = Some(rx);
        self.update.running = true;
        self.update.log.push("conferindo assinatura…".into());

        // A atualização só começa depois de a assinatura do manifesto e o
        // hash do artefato (quando houver) conferirem com a chave fixada.
        let key_text = update::resolve_update_key(self.config.update_key.as_deref());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let fail = |tx: &mpsc::Sender<UpdateMsg>, e: String| {
                let _ = tx.send(UpdateMsg::Fim(Report {
                    ok: false,
                    steps: Vec::new(),
                    output: Vec::new(),
                    error: Some(e),
                }));
                ctx.request_repaint();
            };
            // O pacote assinado não precisa do repositório; só o fallback por
            // código-fonte precisa. Por isso a ausência da suíte não impede
            // conferir/applicar um artefato.
            let suite = find_suite();
            if let Some(suite) = &suite {
                let _ = tx.send(UpdateMsg::Suite(suite.clone()));
                let _ = tx.send(UpdateMsg::Linha(format!(
                    "suíte em {} ({})",
                    suite.root.display(),
                    suite.layout.label()
                )));
            } else {
                let inicio = std::env::current_dir()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| "?".into());
                let _ = tx.send(UpdateMsg::Linha(format!(
                    "suíte não encontrada a partir de {inicio}; tentando pacote assinado."
                )));
            }
            let manifest_dir = signed::manifest_dir();
            if std::env::var("ANIMA_UPDATE_OFFLINE").as_deref() != Ok("1") {
                let _ = tx.send(UpdateMsg::Linha(
                    "buscando o manifesto assinado mais recente…".into(),
                ));
                match update::sync_remote_manifest(
                    &manifest_dir,
                    &key_text,
                    &signed::SshKeygenVerifier,
                ) {
                    Ok(Some(v)) => {
                        let _ = tx.send(UpdateMsg::Linha(format!(
                            "manifesto remoto verificado · versão {v}"
                        )));
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let _ = tx.send(UpdateMsg::Linha(format!(
                            "aviso: {e} (seguindo com o manifesto local, se houver)"
                        )));
                    }
                }
            }
            let _ = tx.send(UpdateMsg::Linha(format!(
                "conferindo assinatura em {}",
                manifest_dir.display()
            )));
            let prepared = match update::prepare_verified(
                suite.as_ref().map(|s| s.root.as_path()),
                &manifest_dir,
                &key_text,
                &signed::SshKeygenVerifier,
            ) {
                Ok(prepared) => prepared,
                Err(e) => {
                    let _ = tx.send(UpdateMsg::Linha(e.clone()));
                    let _ = tx.send(UpdateMsg::Linha(
                        "nenhum passo rodou: o preparo da atualização falhou.".into(),
                    ));
                    fail(&tx, e);
                    return;
                }
            };
            let detalhe = match &prepared.method {
                update::UpdateMethod::Artifact(install) if prepared.update.artifact_verified => {
                    format!(
                        " · artefato confere (sha256) · suíte inteira (anima, ateliet e techne) em {}",
                        install.target.display()
                    )
                }
                update::UpdateMethod::Artifact(install) => format!(
                    " · artefato será baixado (https) e conferido · suíte inteira (anima, ateliet e techne) em {}",
                    install.target.display()
                ),
                update::UpdateMethod::Source(_) => {
                    " · sem artefato no manifesto: fallback por código (git pull + build de anima, ateliet e techne + bundle --skip-build)"
                        .into()
                }
            };
            let _ = tx.send(UpdateMsg::Linha(format!(
                "assinatura válida · chave {} · versão {}{}",
                prepared.update.key_id, prepared.update.manifest.version, detalhe
            )));
            let version = Some(prepared.update.manifest.version.clone());
            let total = prepared.step_count();
            let artifact = prepared.is_artifact();
            let _ = tx.send(UpdateMsg::Plano {
                suite,
                total,
                version,
                artifact,
            });
            ctx.request_repaint();
            let report = update::execute(&prepared, |linha| {
                let _ = tx.send(UpdateMsg::Linha(linha.to_string()));
                ctx.request_repaint();
            });
            let _ = tx.send(UpdateMsg::Fim(report));
            ctx.request_repaint();
        });
    }

    /// Consome o canal sem bloquear. Cada linha nova pede um repaint à thread.
    fn poll_update(&mut self, ctx: &egui::Context) {
        let mut suite_encontrada: Option<Suite> = None;
        let mut plano: Option<(Option<Suite>, usize, Option<String>, bool)> = None;
        let mut linhas = Vec::new();
        let mut fim: Option<Report> = None;
        if let Some(rx) = &self.update.rx {
            loop {
                match rx.try_recv() {
                    Ok(UpdateMsg::Suite(suite)) => suite_encontrada = Some(suite),
                    Ok(UpdateMsg::Plano {
                        suite,
                        total,
                        version,
                        artifact,
                    }) => plano = Some((suite, total, version, artifact)),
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

        if let Some(suite) = suite_encontrada {
            self.update.suite = Some(suite);
        }
        if let Some((suite, total, version, artifact)) = plano {
            if suite.is_some() {
                self.update.suite = suite;
            }
            self.update.total = total;
            self.update.version = version;
            self.update.artifact = artifact;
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
                    .clone()
                    .unwrap_or_else(|| "a atualização falhou".into()))
            });
            self.update.log.push(if ok {
                "✓ concluído".into()
            } else {
                "✗ interrompido".into()
            });
            self.update.last = Some(report);
            if ok {
                self.ateliet = discover(Mode::Ateliet);
                self.techne = discover(Mode::Techne);
            }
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
        let running = self.update.running;
        let ok = matches!(self.update.status, Some(Ok(())));
        let failed = matches!(self.update.status, Some(Err(_)));
        let error_text = match &self.update.status {
            Some(Err(e)) => Some(e.clone()),
            _ => None,
        };
        let mut fechar = false;
        let mut retry = false;
        let mut copiar = false;
        let mut abrir: Option<Mode> = None;
        let mut toggle_detalhes = false;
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
                ui.label(
                    egui::RichText::new(
                        "anima · ateliet · techne — os três são atualizados juntos",
                    )
                    .font(FontId::new(11.5, FontFamily::Proportional))
                    .color(skin.muted),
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
                    None if self.update.artifact => {
                        ui.label(
                            egui::RichText::new("pacote assinado · sem repositório local")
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

                if running {
                    progress_bar(ui, &self.update.log, self.update.total, true, false, skin);
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(short_status(&self.update.log, true, false))
                            .font(FontId::new(11.5, FontFamily::Proportional))
                            .color(skin.muted),
                    );
                    ui.add_space(6.0);
                    toggle_detalhes = details_toggle(ui, self.update.details_open, skin);
                    if self.update.details_open {
                        ui.add_space(6.0);
                        log_area(ui, &self.update.log, skin, 220.0);
                    }
                } else if ok {
                    // Barra cheia + "concluída · N de N" antes do bloco de fecho.
                    progress_bar(ui, &self.update.log, self.update.total, false, true, skin);
                    ui.add_space(8.0);
                    // Pico-Fim: check, versão, o que foi reinstalado e o próximo passo.
                    egui::Frame::new()
                        .fill(skin.accent_soft)
                        .stroke(Stroke::new(1.0, skin.accent))
                        .corner_radius(4.0)
                        .inner_margin(egui::Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("✓")
                                        .font(semibold(22.0))
                                        .color(skin.accent_text),
                                );
                                ui.add_space(6.0);
                                ui.vertical(|ui| {
                                    let title = match &self.update.version {
                                        Some(v) => format!("suíte atualizada · versão {v}"),
                                        None => "suíte atualizada".to_string(),
                                    };
                                    ui.label(
                                        egui::RichText::new(title)
                                            .font(semibold(14.5))
                                            .color(skin.text),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "reinstalados: anima, ateliet e techne (suíte inteira)",
                                        )
                                        .font(FontId::new(11.5, FontFamily::Proportional))
                                        .color(skin.muted),
                                    );
                                });
                            });
                        });
                    ui.add_space(8.0);
                    toggle_detalhes = details_toggle(ui, self.update.details_open, skin);
                    if self.update.details_open {
                        ui.add_space(6.0);
                        log_area(ui, &self.update.log, skin, 180.0);
                    }
                } else if failed {
                    if self.update.total > 0 {
                        progress_bar(ui, &self.update.log, self.update.total, false, false, skin);
                        ui.add_space(8.0);
                    }
                    let texto = error_text
                        .clone()
                        .unwrap_or_else(|| "a atualização falhou".into());
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(texto)
                                .font(medium(12.5))
                                .color(skin.error),
                        )
                        .selectable(true),
                    );
                    if let Some(step) = self.update.last.as_ref().and_then(|r| r.steps.last()) {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "parou em: {step} · o que já tinha rodado foi mantido"
                            ))
                            .font(FontId::new(11.0, FontFamily::Proportional))
                            .color(skin.muted),
                        );
                    }
                    ui.add_space(6.0);
                    toggle_detalhes = details_toggle(ui, self.update.details_open, skin);
                    if self.update.details_open {
                        ui.add_space(6.0);
                        log_area(ui, &self.update.log, skin, 180.0);
                    }
                } else {
                    ui.label(
                        egui::RichText::new("pronto")
                            .font(medium(11.5))
                            .color(skin.muted),
                    );
                    ui.add_space(6.0);
                    toggle_detalhes = details_toggle(ui, self.update.details_open, skin);
                    if self.update.details_open {
                        ui.add_space(6.0);
                        log_area(ui, &self.update.log, skin, 180.0);
                    }
                }

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if running {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("atualizando…")
                                .font(medium(11.5))
                                .color(skin.muted),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if running {
                            // Enquanto roda, fechar fica desabilitado (e esc não fecha).
                            modal_button(ui, "fechar", 104.0, false, false, skin);
                        } else if ok {
                            // Único preenchido do estado de sucesso.
                            if modal_button(ui, "fechar", 104.0, true, true, skin).clicked() {
                                fechar = true;
                            }
                            for mode in [Mode::Techne, Mode::Ateliet] {
                                let found = self.install(mode).found();
                                let label = format!("abrir {}", mode.id());
                                let r = modal_button(ui, &label, 128.0, false, found, skin);
                                if !found {
                                    r.on_hover_text(format!(
                                        "{} não está instalado em {}",
                                        mode.id(),
                                        expected_path(mode).display()
                                    ));
                                } else if r.clicked() {
                                    abrir = Some(mode);
                                }
                            }
                        } else if failed {
                            // Único preenchido do estado de erro.
                            if modal_button(ui, "tentar de novo", 132.0, true, true, skin).clicked()
                            {
                                retry = true;
                            }
                            if modal_button(ui, "copiar log", 112.0, false, true, skin).clicked() {
                                copiar = true;
                            }
                            if modal_button(ui, "fechar", 92.0, false, true, skin).clicked() {
                                fechar = true;
                            }
                        } else if modal_button(ui, "fechar", 104.0, true, true, skin).clicked() {
                            fechar = true;
                        }
                    });
                });
            });

        if toggle_detalhes {
            self.update.details_open = !self.update.details_open;
        }
        if !running && (fechar || modal.should_close()) {
            self.update.open = false;
        }
        if copiar {
            ctx.copy_text(self.update.log.join("\n"));
            self.note("log copiado", false);
        }
        if retry {
            // Zera o estado e tenta de novo sem fechar o modal.
            self.update.running = false;
            self.update.status = None;
            self.update.log.clear();
            self.update.rx = None;
            self.update.last = None;
            self.update.total = 0;
            self.update.version = None;
            self.update.artifact = false;
            self.start_update(ctx);
        }
        if let Some(mode) = abrir {
            self.update.open = false;
            self.open(mode, ctx);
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

        // Tema e atualizar: links com alvo ≥ 30 px (Fitts) e pressionado imediato.
        let theme_label = if skin.dark { "claro" } else { "escuro" };
        let theme_w = p
            .layout_no_wrap(theme_label.to_string(), medium(11.0), skin.muted)
            .size();
        let theme_pos = Pos2::new(rect.right() - 36.0 - theme_w.x, top + 9.0);
        let theme_rect = Rect::from_min_size(theme_pos, theme_w);
        let theme_resp = ui
            .interact(
                theme_rect.expand2(Vec2::new(10.0, 10.0)),
                ui.scope_id().with("theme"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let theme_down = theme_resp.is_pointer_button_down_on();
        let theme_color = link_press_color(skin.muted, skin.text, theme_resp.hovered(), theme_down);
        let theme_galley = p.layout_no_wrap(theme_label.to_string(), medium(11.0), theme_color);
        p.galley(theme_pos, theme_galley, theme_color);
        if theme_resp.clicked() {
            self.toggle_theme(ctx);
        }

        // Atualizar a suíte, discreto, ao lado do tema.
        let update_label = "atualizar";
        let update_w = p
            .layout_no_wrap(update_label.to_string(), medium(11.0), skin.muted)
            .size();
        let update_pos = Pos2::new(theme_rect.left() - 24.0 - update_w.x, top + 9.0);
        let update_rect = Rect::from_min_size(update_pos, update_w);
        let update_resp = ui
            .interact(
                update_rect.expand2(Vec2::new(10.0, 10.0)),
                ui.scope_id().with("update"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let update_down = update_resp.is_pointer_button_down_on();
        let update_color =
            link_press_color(skin.muted, skin.text, update_resp.hovered(), update_down);
        let update_galley = p.layout_no_wrap(update_label.to_string(), medium(11.0), update_color);
        p.galley(update_pos, update_galley, update_color);
        if update_resp.clicked() {
            self.start_update(ctx);
        }

        p.text(
            Pos2::new(rect.right() - 36.0, top + 27.0),
            Align2::RIGHT_TOP,
            format!("v{} · rust · local-first", app_version()),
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
        p.galley(Pos2::new(x, y + 116.0), desc, skin.muted);

        // Conectividade: continuar fica colado no botão (8 px), na mesma coluna;
        // o caminho do app desce para o rodapé do cartão.
        let continue_label = continue_label(&self.config, mode, self.vault.as_deref());
        let (cont_rect, path_rect, btn) = card_footer_rects(rect, continue_label.is_some());
        if let (Some(label), Some(cont_rect)) = (continue_label.as_deref(), cont_rect) {
            p.text(
                cont_rect.min,
                Align2::LEFT_TOP,
                elide(label, 54),
                medium(10.5),
                skin.accent_text,
            );
        }

        if let Some(path) = install.display_path() {
            let text = path.to_string_lossy();
            p.text(
                path_rect.min,
                Align2::LEFT_TOP,
                elide(&text, 52),
                FontId::monospace(9.0),
                skin.faint,
            );
        } else {
            let text = expected_path(mode);
            p.text(
                path_rect.min,
                Align2::LEFT_TOP,
                format!("esperado em {}", elide(&text.to_string_lossy(), 44)),
                FontId::monospace(9.0),
                skin.faint,
            );
        }

        let button_label = if !install.found() {
            "indisponível"
        } else if continue_label.is_some() {
            "continuar  ↵"
        } else {
            "abrir  ↵"
        };
        // Von Restorff: preenchido só no cartão selecionado; hover já aparece
        // no fundo e na borda do cartão.
        let b = paint_button(ui, btn, button_label, selected, install.found(), skin);
        if b.clicked() {
            self.open(mode, ui.ctx());
        }
        if resp.double_clicked() {
            self.open(mode, ui.ctx());
        }
        hover
    }

    /// Cofre + recentes num só bloco (Conectividade + Proximidade): linha de
    /// cima com nome, caminho e botões; hairline interna; linha de baixo com
    /// os chips de recentes (ou o texto de vazio).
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
        let eyebrow = tracked(&p, "vault", 9.0, skin.faint);
        let value_x = x + eyebrow.size().x + 12.0;
        p.galley(Pos2::new(x, rect.top() + 14.0), eyebrow, skin.faint);
        match &self.vault {
            Some(v) => {
                p.text(
                    Pos2::new(value_x, rect.top() + 12.0),
                    Align2::LEFT_TOP,
                    vault_name(v),
                    semibold(13.0),
                    skin.text,
                );
                p.text(
                    Pos2::new(value_x, rect.top() + 33.0),
                    Align2::LEFT_TOP,
                    elide(&v.to_string_lossy(), 78),
                    FontId::monospace(9.5),
                    skin.faint,
                );
            }
            None => {
                p.text(
                    Pos2::new(value_x, rect.top() + 12.0),
                    Align2::LEFT_TOP,
                    "nenhum escolhido",
                    semibold(13.0),
                    skin.muted,
                );
                p.text(
                    Pos2::new(value_x, rect.top() + 33.0),
                    Align2::LEFT_TOP,
                    "o app abre no seletor de vault",
                    FontId::monospace(9.5),
                    skin.faint,
                );
            }
        }
        hairline(
            &p,
            Pos2::new(x, rect.top() + 56.0),
            Pos2::new(rect.right() - 18.0, rect.top() + 56.0),
            skin.border,
        );

        let (choose, reveal) = vault_button_rects(rect);
        let pending = self.vault_pick.is_some();
        let choose_label = if pending {
            "escolhendo…"
        } else {
            "escolher…"
        };
        if paint_button(ui, choose, choose_label, false, !pending, skin).clicked() {
            let ctx = ui.ctx().clone();
            self.pick_vault(&ctx);
        }
        if let Some(v) = self.vault.clone() {
            if paint_button(ui, reveal, "revelar", false, true, skin).clicked() {
                let _ = anima_core::reveal(&v);
            }
        }

        let row = vault_recent_rect(rect);
        self.recent(ui, row, skin);
    }

    /// Chips dos vaults recentes (até 4), dentro do painel do cofre: 32 px de
    /// altura, pressionado imediato e tooltip com o caminho.
    fn recent(&mut self, ui: &mut egui::Ui, rect: Rect, skin: Skin) {
        let p = ui.painter().clone();
        let eyebrow = tracked(&p, "recentes", 9.0, skin.faint);
        let label_pos = Pos2::new(rect.left(), rect.center().y - eyebrow.size().y / 2.0);
        let start_x = rect.left() + eyebrow.size().x + 12.0;
        p.galley(label_pos, eyebrow, skin.faint);
        let entries: Vec<anima_core::VaultEntry> =
            self.config.recent().iter().take(4).cloned().collect();
        if entries.is_empty() {
            p.text(
                Pos2::new(start_x, rect.center().y),
                Align2::LEFT_CENTER,
                "o primeiro vault vira o padrão",
                FontId::new(11.5, FontFamily::Proportional),
                skin.faint,
            );
            return;
        }
        let mut x = start_x;
        for entry in entries {
            let label = entry.name.clone();
            let w = 26.0
                + p.layout_no_wrap(label.clone(), medium(11.0), skin.text)
                    .size()
                    .x;
            let chip = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w, 32.0));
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
            let down = resp.is_pointer_button_down_on();
            let base = if on {
                skin.accent_soft
            } else if hover || down {
                skin.panel_hi
            } else {
                Color32::TRANSPARENT
            };
            p.rect(
                chip,
                2.0,
                if down {
                    pressed_color(base, true, true)
                } else {
                    base
                },
                Stroke::new(1.0, if on { skin.accent } else { skin.border }),
                StrokeKind::Inside,
            );
            let text_color = link_press_color(
                if on { skin.text } else { skin.muted },
                skin.text,
                hover,
                down,
            );
            p.text(
                chip.center(),
                Align2::CENTER_CENTER,
                label,
                medium(11.0),
                text_color,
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
        // Miller: dois blocos de atalhos com ~18 px de folga (modos × ações).
        let shortcuts_modes = "1 ateliet · 2 techne";
        let shortcuts_actions = "enter abrir · t tema · esc sair";
        let g1 = p.layout_no_wrap(
            shortcuts_modes.to_string(),
            FontId::monospace(9.5),
            skin.faint,
        );
        let x2 = rect.left() + 36.0 + g1.size().x + 18.0;
        p.galley(Pos2::new(rect.left() + 36.0, y), g1, skin.faint);
        p.text(
            Pos2::new(x2, y),
            Align2::LEFT_TOP,
            shortcuts_actions,
            FontId::monospace(9.5),
            skin.faint,
        );

        // "manter aberto": alvo de 32 px de altura, da caixa ao fim do rótulo.
        let label = "manter aberto";
        let w = p
            .layout_no_wrap(label.to_string(), medium(10.0), skin.muted)
            .size()
            .x;
        let right = rect.right() - 36.0;
        let text_x = right - w;
        let box_rect = Rect::from_center_size(Pos2::new(text_x - 12.0, y + 5.0), Vec2::splat(11.0));
        let hit = Rect::from_min_max(
            Pos2::new(box_rect.left() - 4.0, y - 12.0),
            Pos2::new(right, y + 20.0),
        );
        let resp = ui
            .interact(hit, ui.scope_id().with("stay"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let hover = resp.hovered();
        let down = resp.is_pointer_button_down_on();
        let box_fill = if self.config.stay_open {
            pressed_color(skin.accent, true, down)
        } else if down {
            pressed_color(skin.panel_hi, true, true)
        } else {
            Color32::TRANSPARENT
        };
        p.rect(
            box_rect,
            2.0,
            box_fill,
            Stroke::new(
                1.0,
                if self.config.stay_open || hover || down {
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
            link_press_color(skin.muted, skin.text, hover, down),
        );
        if resp.clicked() {
            self.config.stay_open = !self.config.stay_open;
            self.save_config();
        }
    }
}

impl eframe::App for Anima {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        let ctx = &ctx;
        // Config não entendida: o original está em `.bak`; avisa como toast
        // de erro ao abrir a janela (os caminhos CLI avisam no stderr).
        if let Some(warning) = self.config_warning.take() {
            self.note(warning, true);
        }
        self.screenshot_if_requested(ctx);
        self.poll_vault_pick(ctx);
        self.poll_update(ctx);
        let skin = Skin::of(self.config.theme);
        if !ctx.egui_wants_keyboard_input() && !self.update.open {
            let (n1, n2, left, right, enter, esc, t) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Num1),
                    i.key_pressed(egui::Key::Num2),
                    i.key_pressed(egui::Key::ArrowLeft),
                    i.key_pressed(egui::Key::ArrowRight),
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::T),
                )
            });
            // 1/2 e setas selecionam (sem abrir); enter abre o selecionado.
            self.selected = next_selection(self.selected, n1, n2, left, right);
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

                // Occam: só o título display e os cartões, sem eyebrow nem
                // parágrafo de moldura; os cartões sobem.
                let title_y = header_bottom + 14.0;
                p.text(
                    Pos2::new(rect.left() + 36.0, title_y),
                    Align2::LEFT_TOP,
                    "escolha o modo.",
                    display(46.0),
                    skin.text,
                );
                let cards_y = title_y + 52.0 + 24.0;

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
                let ch = CARD_H;
                let left_card = Rect::from_min_size(Pos2::new(cx, cards_y), Vec2::new(w_left, ch));
                let right_card = Rect::from_min_size(
                    Pos2::new(cx + w_left + gap, cards_y),
                    Vec2::new(w_right, ch),
                );
                self.card(ui, left_card, Mode::Ateliet, skin);
                self.card(ui, right_card, Mode::Techne, skin);

                // Cofre + recentes num só bloco.
                let vault_y = cards_y + ch + 16.0;
                let vault =
                    Rect::from_min_size(Pos2::new(cx, vault_y), Vec2::new(cards_w, VAULT_PANEL_H));
                self.vault_panel(ui, vault, skin);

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

    #[test]
    fn press_mix_escurece_so_quando_pressionado() {
        assert_eq!(press_mix(true, false), 0.0);
        assert_eq!(press_mix(false, true), 0.0);
        assert_eq!(press_mix(false, false), 0.0);
        let t = press_mix(true, true);
        assert!((0.18..=0.22).contains(&t), "{t}");
        let base = Color32::from_rgb(0x9B, 0xD3, 0xEA);
        let down = pressed_color(base, true, true);
        assert!(down.r() < base.r() && down.g() < base.g() && down.b() < base.b());
        assert_eq!(pressed_color(base, true, false), base);
        // links/chips desenhados à mão: hover → pressionado mais escuro
        let hover = Color32::from_rgb(0xF4, 0xF2, 0xEC);
        let press = link_press_color(Color32::MAGENTA, hover, true, true);
        assert!(press.r() < hover.r() && press.g() < hover.g() && press.b() < hover.b());
        assert_eq!(
            link_press_color(Color32::MAGENTA, hover, true, false),
            hover
        );
        assert_eq!(
            link_press_color(Color32::MAGENTA, hover, false, false),
            Color32::MAGENTA
        );
    }

    fn log_with_steps(n: usize) -> Vec<String> {
        let mut log = vec!["suíte em /tmp (monorepo)".to_string()];
        for i in 0..n {
            log.push(format!("$ cargo build --passo {i}  ·  /tmp"));
            log.push(format!("saída do passo {i}"));
        }
        log
    }

    #[test]
    fn step_progress_tabela() {
        // vazio: nada iniciado
        assert_eq!(step_progress(&[], 5, true, false), (0, 5));
        assert_eq!(step_progress(&log_with_steps(0), 5, true, false), (0, 5));
        assert_eq!(progress_fraction(0, 5), 0.0);
        // meio: 3 iniciados, o terceiro ainda não acabou → 2 concluídos
        let meio = log_with_steps(3);
        assert_eq!(step_progress(&meio, 5, true, false), (2, 5));
        assert!((progress_fraction(2, 5) - 0.4).abs() < 1e-6);
        assert_eq!(
            progress_label(&meio, 5, true, false),
            "passo 3 de 5 · faltam 3"
        );
        // fim ok: total cheio, mesmo que o log tenha sido podado
        assert_eq!(step_progress(&log_with_steps(5), 5, false, true), (5, 5));
        assert_eq!(step_progress(&[], 5, false, true), (5, 5));
        assert_eq!(progress_fraction(5, 5), 1.0);
        assert_eq!(
            progress_label(&log_with_steps(5), 5, false, true),
            "concluída · 5 de 5"
        );
        // erro no 2º passo: só o 1º conta
        let erro = log_with_steps(2);
        assert_eq!(step_progress(&erro, 5, false, false), (1, 5));
        assert_eq!(
            progress_label(&erro, 5, false, false),
            "interrompida no passo 2 de 5"
        );
        // sem plano (suíte não encontrada / assinatura recusada)
        assert_eq!(step_progress(&[], 0, false, false), (0, 0));
        assert_eq!(progress_fraction(3, 0), 0.0);
        assert_eq!(progress_fraction(9, 5), 1.0);
        assert_eq!(progress_label(&[], 0, false, false), "nenhum passo rodou");
        // nunca passa do total
        assert_eq!(step_progress(&log_with_steps(9), 5, true, false), (5, 5));
    }

    #[test]
    fn status_curto_nao_e_o_log() {
        assert_eq!(short_status(&[], true, false), "conferindo assinatura…");
        let log = log_with_steps(2);
        let line = short_status(&log, true, false);
        assert!(line.starts_with("saída do passo 1"), "{line}");
        assert_eq!(short_status(&log, false, true), "suíte atualizada");
        assert_eq!(short_status(&log, false, false), "a atualização parou");
    }

    #[test]
    fn rodape_do_cartao_cabe_em_268_sem_sobreposicao() {
        let card = Rect::from_min_size(Pos2::new(100.0, 200.0), Vec2::new(420.0, CARD_H));
        let (cont, path, button) = card_footer_rects(card, true);
        let cont = cont.expect("continuar presente");
        for r in [cont, path, button] {
            assert!(card.contains_rect(r), "{r:?} fora de {card:?}");
        }
        assert!(cont.bottom() <= button.top());
        assert!((button.top() - cont.bottom() - 8.0).abs() < 0.01);
        assert!(button.bottom() <= path.top());
        assert_eq!(button.height(), 32.0);
        assert_eq!(cont.left(), button.left());
        assert_eq!(path.left(), button.left());
        // sem continuar, caminho e botão continuam iguais e dentro do cartão
        let (none, path2, button2) = card_footer_rects(card, false);
        assert!(none.is_none());
        assert_eq!(path, path2);
        assert_eq!(button, button2);
        // na altura mínima da janela (660) o cofre ainda cabe acima do rodapé
        let cards_y = 26.0 + 44.0 + 14.0 + 52.0 + 24.0;
        let vault_bottom = cards_y + CARD_H + 16.0 + VAULT_PANEL_H;
        let footer_hairline = 660.0 - 34.0 - 12.0;
        assert!(
            vault_bottom < footer_hairline,
            "{vault_bottom} vs {footer_hairline}"
        );
    }

    #[test]
    fn cofre_e_recentes_no_mesmo_painel() {
        let panel = Rect::from_min_size(Pos2::new(40.0, 100.0), Vec2::new(800.0, VAULT_PANEL_H));
        let (choose, reveal) = vault_button_rects(panel);
        let row = vault_recent_rect(panel);
        for r in [choose, reveal, row] {
            assert!(panel.contains_rect(r), "{r:?} fora de {panel:?}");
        }
        assert_eq!(choose.size(), Vec2::new(96.0, 32.0));
        assert_eq!(reveal.size(), Vec2::new(80.0, 32.0));
        assert_eq!(row.height(), 32.0);
        assert!(choose.right() < reveal.left());
        assert!(row.top() > choose.bottom());
        assert_eq!(VAULT_PANEL_H, 104.0);
    }

    #[test]
    fn setas_e_numeros_selecionam_sem_abrir() {
        assert_eq!(
            next_selection(Mode::Ateliet, false, false, false, true),
            Mode::Techne
        );
        assert_eq!(
            next_selection(Mode::Techne, false, false, true, false),
            Mode::Ateliet
        );
        assert_eq!(
            next_selection(Mode::Techne, true, false, false, false),
            Mode::Ateliet
        );
        assert_eq!(
            next_selection(Mode::Ateliet, false, true, false, false),
            Mode::Techne
        );
        assert_eq!(
            next_selection(Mode::Techne, false, false, false, false),
            Mode::Techne
        );
    }

    #[test]
    fn argumentos_aceitam_flag_igual_valor() {
        let args = |v: &[&str]| expand_equals(v.iter().map(|s| s.to_string()).collect());
        assert_eq!(
            args(&["--vault=/tmp/Meu Vault", "--theme=ESCURO"]),
            vec!["--vault", "/tmp/Meu Vault", "--theme", "ESCURO"]
        );
        assert_eq!(
            args(&["--open=techne", "--studio=cinema"]),
            vec!["--open", "techne", "--studio", "cinema"]
        );
        assert_eq!(args(&["--vault=a=b"]), vec!["--vault", "a=b"]);
        assert_eq!(args(&["--help"]), vec!["--help"]);
        assert_eq!(args(&["--desconhecido=x"]), vec!["--desconhecido=x"]);
        assert_eq!(args(&["--vault"]), vec!["--vault"]);
    }

    fn anima_de_teste() -> Anima {
        Anima {
            config: Config::default(),
            ateliet: Install::default(),
            techne: Install::default(),
            selected: Mode::Ateliet,
            vault: None,
            toast: None,
            screenshot_started: None,
            screenshot_taken: false,
            update: UpdateState::default(),
            vault_pick: None,
            config_warning: None,
        }
    }

    #[test]
    fn poll_update_aplica_plano_e_fecha_no_fim() {
        let ctx = egui::Context::default();
        let mut app = anima_de_teste();
        let (tx, rx) = mpsc::channel();
        app.update.rx = Some(rx);
        app.update.running = true;
        app.update.open = true;
        app.update.log.push("conferindo assinatura…".into());

        // enquanto só há o placeholder: otimista, total 0, "preparando…"
        app.poll_update(&ctx);
        assert!(app.update.running);
        assert_eq!(app.update.total, 0);
        assert!(app.update.status.is_none());
        assert_eq!(app.update.log, vec!["conferindo assinatura…".to_string()]);
        assert_eq!(
            progress_label(&app.update.log, app.update.total, true, false),
            "preparando…"
        );

        let suite = Suite {
            layout: anima_core::update::Layout::Monorepo,
            root: PathBuf::from("/tmp/suite"),
        };
        tx.send(UpdateMsg::Plano {
            suite: Some(suite.clone()),
            total: 3,
            version: Some("0.9.0".into()),
            artifact: false,
        })
        .unwrap();
        tx.send(UpdateMsg::Linha("$ cargo build".into())).unwrap();
        app.poll_update(&ctx);
        assert_eq!(app.update.suite.as_ref(), Some(&suite));
        assert_eq!(app.update.total, 3);
        assert_eq!(app.update.version.as_deref(), Some("0.9.0"));
        assert!(app.update.running);
        assert!(app.update.log.iter().any(|l| l == "$ cargo build"));

        // Fim com erro de preparo (assinatura ausente): para e guarda o report
        tx.send(UpdateMsg::Fim(Report {
            ok: false,
            steps: Vec::new(),
            output: Vec::new(),
            error: Some("atualização recusada: assinatura ausente".into()),
        }))
        .unwrap();
        app.poll_update(&ctx);
        assert!(!app.update.running);
        assert!(app.update.rx.is_none());
        assert!(matches!(&app.update.status, Some(Err(e)) if e.contains("recusada")));
        assert!(app.update.last.is_some());
    }

    #[test]
    fn poll_update_mostra_suite_encontrada_mesmo_sem_plano() {
        let ctx = egui::Context::default();
        let mut app = anima_de_teste();
        let (tx, rx) = mpsc::channel();
        app.update.rx = Some(rx);
        app.update.running = true;
        app.update.open = true;

        let suite = Suite {
            layout: anima_core::update::Layout::Monorepo,
            root: PathBuf::from("/tmp/suite-sem-assinatura"),
        };
        tx.send(UpdateMsg::Suite(suite.clone())).unwrap();
        tx.send(UpdateMsg::Fim(Report {
            ok: false,
            steps: Vec::new(),
            output: Vec::new(),
            error: Some("atualização recusada: manifesto assinado ausente".into()),
        }))
        .unwrap();

        app.poll_update(&ctx);
        assert_eq!(app.update.suite.as_ref(), Some(&suite));
        assert_eq!(app.update.total, 0);
        assert!(!app.update.running);
        assert!(
            matches!(&app.update.status, Some(Err(e)) if e.contains("manifesto assinado ausente"))
        );
    }
}
