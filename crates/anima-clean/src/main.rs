//! CLI do anima-clean. Toda a lógica mora em `anima_clean`; aqui só se lê a
//! linha de comando e se escolhe o modo.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anima_clean::{
    default_log_path, run, Error, Options, Platform, RunMode, DEFAULT_THRESHOLD_MB, WORK_AGE_DAYS,
};

const USAGE: &str = "\
anima-clean — libera espaço com segurança no macOS e no Linux

uso:
  anima-clean [--dry-run | --now] [opções]
  anima-clean --dev [--dry-run | --now] [opções]
  anima-clean --targets [--dry-run | --now] [opções]

modos:
  --dry-run            lista o que apagaria e não apaga nada (padrão)
  --now                executa a limpeza

opções:
  --dev                inclui lixo de desenvolvimento (dist antigo, temporários
                       de build, .DS_Store, .work antigo com worktree limpo) e
                       ignora o limiar de espaço livre
  --targets            apaga as pastas target/ do Cargo nos projetos
                       (Documents/Developer; no Linux também Projects, projects
                       e dev; só targets Cargo com >= 120 s de quietude; adia
                       se houver build ativo ou pausa manual — macOS:
                       Library/Application Support/anima/clean-targets.hold,
                       Linux: .config/anima/clean-targets.hold; ignora o
                       limiar de espaço livre)
  --work-age-days <n>  idade mínima em dias para entradas de .work (padrão: 5)
  --threshold-mb <n>   limiar de espaço livre em MiB (padrão: 2048 = 2 GB)
  --root <dir>         raiz alternativa (testes); padrão: $HOME
  --log <path>         arquivo de log; padrão: <root>/Library/Logs/anima-clean.log
                       (macOS) ou <root>/.local/state/anima/anima-clean.log (Linux)
  --downloads          inclui Downloads com mais de 90 dias (opt-in)
  -h, --help           esta ajuda
  -V, --version        versão

segurança:
  nunca toca fora do HOME (nem em /System, /Library, /Applications no macOS);
  nunca segue symlinks; nunca apaga dotfiles da raiz;
  só age quando o volume livre está no limiar ou abaixo (exceto --dev e --targets);
  em --dev, worktree git com alterações não commitadas é poupado;
  em --targets, build ativo ou pausa manual adia tudo e só target Cargo é apagado.
";

fn main() -> ExitCode {
    match real_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(CliError::Locked(path)) => {
            eprintln!(
                "anima-clean: já existe uma execução em curso (lock {}); nada foi feito",
                path.display()
            );
            ExitCode::SUCCESS
        }
        Err(CliError::Message(message)) => {
            eprintln!("anima-clean: {message}");
            ExitCode::FAILURE
        }
    }
}

enum CliError {
    Message(String),
    Locked(PathBuf),
}

fn real_main() -> Result<(), CliError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return Ok(());
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("anima-clean {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let mut mode = RunMode::DryRun;
    let mut threshold_mb = DEFAULT_THRESHOLD_MB;
    let mut root_arg: Option<PathBuf> = None;
    let mut log_arg: Option<PathBuf> = None;
    let mut downloads = false;
    let mut dev = false;
    let mut targets = false;
    let mut work_age_days = WORK_AGE_DAYS;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--dry-run" => {
                if mode == RunMode::Now {
                    return Err(CliError::Message(
                        "--dry-run e --now não podem ser usados juntos".into(),
                    ));
                }
                mode = RunMode::DryRun;
            }
            "--now" => {
                if mode == RunMode::DryRun && args.iter().any(|a| a == "--dry-run") {
                    return Err(CliError::Message(
                        "--dry-run e --now não podem ser usados juntos".into(),
                    ));
                }
                mode = RunMode::Now;
            }
            "--downloads" => downloads = true,
            "--dev" => dev = true,
            "--targets" => targets = true,
            "--threshold-mb" | "--root" | "--log" | "--work-age-days" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| CliError::Message(format!("{arg} precisa de um valor")))?;
                match arg.as_str() {
                    "--threshold-mb" => {
                        threshold_mb = value.parse::<u64>().map_err(|_| {
                            CliError::Message(format!(
                                "--threshold-mb inválido: {value:?} (use um inteiro)"
                            ))
                        })?;
                    }
                    "--work-age-days" => {
                        work_age_days = value.parse::<u64>().map_err(|_| {
                            CliError::Message(format!(
                                "--work-age-days inválido: {value:?} (use um inteiro)"
                            ))
                        })?;
                    }
                    "--root" => root_arg = Some(PathBuf::from(value)),
                    "--log" => log_arg = Some(PathBuf::from(value)),
                    _ => unreachable!(),
                }
            }
            other => {
                return Err(CliError::Message(format!(
                    "argumento desconhecido: {other:?}\n\n{USAGE}"
                )));
            }
        }
        index += 1;
    }

    let root = match root_arg {
        Some(path) => path,
        None => std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| CliError::Message("HOME não definido; use --root".into()))?,
    };
    let platform = Platform::current();
    let log = log_arg.unwrap_or_else(|| default_log_path(&root, platform));
    let threshold_bytes = threshold_mb
        .checked_mul(1024 * 1024)
        .ok_or_else(|| CliError::Message("--threshold-mb grande demais".into()))?;

    let options = Options {
        root,
        log,
        threshold_bytes,
        mode,
        downloads,
        dev,
        targets,
        work_age_days,
        free_override: None,
        force_build_active: None,
        platform,
    };

    let stdout = io::stdout();
    let mut out = stdout.lock();
    let result = run(&options, &mut out);
    let _ = out.flush();

    match result {
        Ok(_) => Ok(()),
        Err(Error::Locked(path)) => Err(CliError::Locked(path)),
        Err(error) => Err(CliError::Message(error.to_string())),
    }
}
