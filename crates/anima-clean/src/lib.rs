//! anima-clean — limpeza segura de disco no macOS e no Linux.
//!
//! O contrato: só age quando o volume livre cai ao limiar (2 GB por padrão),
//! lista tudo antes de apagar, nunca sai do HOME do usuário e registra cada
//! decisão no log. O modo padrão é `dry-run`: nada é apagado sem `--now`.
//!
//! O modo `--dev` (opt-in) estende o scan ao lixo de desenvolvimento
//! (dist antigo, temporários de build, `.DS_Store` e entradas antigas de
//! `.work`, poupando worktrees com alterações não commitadas) e ignora o
//! limiar de espaço, porque é uma ação explícita no workspace.
//!
//! O modo `--targets` (opt-in) apaga as pastas `target/` do Cargo em
//! `Documents` e `Developer`, também ignorando o limiar de espaço. Para não
//! atrapalhar builds, só considera targets Cargo (marcadores `CACHEDIR.TAG`
//! com "cargo" ou `.rustc_info.json`) com pelo menos `TARGET_QUIET_SECS` de
//! quietude (mtime mais novo da árvore), adia tudo se houver processo de
//! build ativo (`cargo`, `rustc`, `clippy-driver`, `rust-analyzer`) e respeita
//! a pausa manual em `Library/Application Support/anima/clean-targets.hold`.
//!
//! Regras que este módulo garante, e que os testes provam:
//!
//! - symlinks nunca são seguidos nem apagados; um link para fora do HOME é
//!   ignorado;
//! - só entram candidatos dentro da raiz (HOME, ou `--root` em testes);
//! - `remove_dir_all` só roda em diretórios validados por `symlink_metadata`
//!   e canonicalização;
//! - um lock file impede duas execuções simultâneas;
//! - caminhos inexistentes são ignorados, não são erro.

use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Limiar padrão: 2 GB (em MiB, como o `--threshold-mb`).
pub const DEFAULT_THRESHOLD_MB: u64 = 2048;
/// Cache de `~/Library/Caches` só é candidato depois de 14 dias.
pub const CACHE_AGE_DAYS: u64 = 14;
/// Logs, CrashReporter, DerivedData e incrementais: 30 dias.
pub const OLD_AGE_DAYS: u64 = 30;
/// Downloads só saem depois de 90 dias e só com `--downloads`.
pub const DOWNLOAD_AGE_DAYS: u64 = 90;
/// Temporários de build (`*.tmp`, `*.rs.bk`, …) e `dist/` gerado: 7 dias.
pub const TEMP_AGE_DAYS: u64 = 7;
/// `dist/` gerado só sai depois de 7 dias sem atividade na árvore.
pub const DIST_AGE_DAYS: u64 = 7;
/// Entradas antigas de `.work` (worktrees/scratch): 5 dias por padrão,
/// configurável com `--work-age-days`.
pub const WORK_AGE_DAYS: u64 = 5;
/// Quietude mínima de uma pasta `target/` do Cargo antes de virar candidata
/// no modo `--targets`: 120 s sem atividade (mtime mais novo da árvore).
pub const TARGET_QUIET_SECS: u64 = 120;
/// Arquivo de pausa manual do modo `--targets`, relativo à raiz (macOS).
pub const TARGETS_HOLD_REL: &str = "Library/Application Support/anima/clean-targets.hold";
/// O mesmo, no Linux (XDG config sob a raiz).
pub const TARGETS_HOLD_REL_LINUX: &str = ".config/anima/clean-targets.hold";

/// Layout de diretórios da plataforma: onde moram caches, logs, lock e pausa.
/// No Linux segue o XDG (relativo à raiz/HOME): `.cache`, `.config/anima`,
/// `.local/state/anima`. Testes fixam a plataforma para não depender do host.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    Macos,
    Linux,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(target_os = "linux") {
            Platform::Linux
        } else {
            Platform::Macos
        }
    }

    fn cache_dir(self, root: &Path) -> PathBuf {
        match self {
            Platform::Macos => root.join("Library").join("Caches"),
            Platform::Linux => root.join(".cache"),
        }
    }

    fn state_dir(self, root: &Path) -> PathBuf {
        match self {
            Platform::Macos => root
                .join("Library")
                .join("Application Support")
                .join("anima"),
            Platform::Linux => root.join(".local").join("state").join("anima"),
        }
    }

    fn hold_path(self, root: &Path) -> PathBuf {
        match self {
            Platform::Macos => root.join(TARGETS_HOLD_REL),
            Platform::Linux => root.join(TARGETS_HOLD_REL_LINUX),
        }
    }

    /// Pastas onde projetos (e seus `target/`) costumam morar.
    fn project_bases(self) -> &'static [&'static str] {
        match self {
            Platform::Macos => &["Documents", "Developer"],
            Platform::Linux => &["Documents", "Developer", "Projects", "projects", "dev"],
        }
    }
}
/// Nomes de processos que indicam build Rust em andamento.
const BUILD_PROCESSES: [&str; 4] = ["cargo", "rustc", "clippy-driver", "rust-analyzer"];

const DAY_SECS: u64 = 86_400;
const LOCK_STALE_HOURS: u64 = 12;

/// Caches que a suíte usa: apagar quebraria build ou preferências.
const CACHE_WHITELIST: [&str; 4] = ["anima", "techne", "ateliet", "cargo"];
/// Nunca apagar; aparecem no relatório para o usuário saber que foram vistos.
const CACHE_PROTECTED: [&str; 1] = ["rustup"];
/// Entradas de `.work` que nunca saem automaticamente, mesmo antigas:
/// `l2` guarda os worktrees da onda atual (remoção é decisão do orquestrador)
/// e `venv` é usado pelo `scripts/bundle-macos.sh` para gerar o ícone.
const WORK_WHITELIST: [&str; 2] = ["l2", "venv"];

/// Erros do agente. Nenhum deles apaga nada por si só.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// Outra execução está em curso (ou o lock não pôde ser obtido).
    Locked(PathBuf),
    /// `df` falhou ou devolveu algo ilegível.
    Df(String),
    /// A raiz pedida não existe ou não é um diretório.
    NoRoot(PathBuf),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Locked(p) => write!(
                f,
                "já existe uma execução em curso (lock {}); nada foi feito",
                p.display()
            ),
            Error::Df(m) => write!(f, "não consegui medir o volume: {m}"),
            Error::NoRoot(p) => write!(f, "raiz inválida: {} não é um diretório", p.display()),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// O que fazer com os candidatos.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunMode {
    DryRun,
    Now,
}

impl RunMode {
    fn id(self) -> &'static str {
        match self {
            RunMode::DryRun => "dry-run",
            RunMode::Now => "now",
        }
    }
}

/// Entrada do agente. `free_override` existe para os testes decidirem o
/// gatilho sem depender do disco da máquina.
#[derive(Clone, Debug)]
pub struct Options {
    pub root: PathBuf,
    pub log: PathBuf,
    pub threshold_bytes: u64,
    pub mode: RunMode,
    pub downloads: bool,
    /// Inclui lixo do workspace de desenvolvimento e ignora o limiar.
    pub dev: bool,
    /// Apaga as pastas `target/` do Cargo (quietude, hold e build ativo) e
    /// ignora o limiar de espaço.
    pub targets: bool,
    /// Idade mínima (em dias) para entradas antigas de `.work`.
    pub work_age_days: u64,
    pub free_override: Option<u64>,
    /// Só para teste: força o resultado de `build_process_active()` no modo
    /// `--targets` (o mesmo que `ScanConfig::force_build_active`).
    pub force_build_active: Option<bool>,
    /// Layout de diretórios (macOS ou Linux/XDG).
    pub platform: Platform,
}

/// De onde veio o candidato. O rótulo é o que aparece no relatório.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Cache,
    AnimaCache,
    DerivedData,
    Log,
    CrashReporter,
    Incremental,
    Download,
    Dist,
    TempFile,
    DsStore,
    Work,
    Target,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Cache => "cache",
            Kind::AnimaCache => "anima-cache",
            Kind::DerivedData => "deriveddata",
            Kind::Log => "log",
            Kind::CrashReporter => "crash",
            Kind::Incremental => "incremental",
            Kind::Download => "download",
            Kind::Dist => "dist",
            Kind::TempFile => "temp",
            Kind::DsStore => "ds-store",
            Kind::Work => "worktree",
            Kind::Target => "target do cargo",
        }
    }
}

/// Parâmetros do scan. `ScanConfig::default()` é o agente de disco normal.
#[derive(Clone, Debug)]
pub struct ScanConfig {
    pub downloads: bool,
    pub dev: bool,
    pub targets: bool,
    pub work_age_days: u64,
    /// Quietude mínima (em segundos) para um `target/` do Cargo ser candidato.
    pub target_quiet_secs: u64,
    /// Só para teste: força o resultado da checagem de build ativo.
    pub force_build_active: Option<bool>,
    pub protected: Vec<PathBuf>,
    pub platform: Platform,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            downloads: false,
            dev: false,
            targets: false,
            work_age_days: WORK_AGE_DAYS,
            target_quiet_secs: TARGET_QUIET_SECS,
            force_build_active: None,
            protected: Vec::new(),
            platform: Platform::current(),
        }
    }
}

impl ScanConfig {
    fn build_active(&self) -> bool {
        self.force_build_active.unwrap_or_else(build_process_active)
    }
}

/// Como o candidato é removido. Diretório usa `remove_dir_all`; arquivo usa
/// `remove_file`. Nunca há um terceiro caso.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Dir,
    File,
}

/// Um item que o scan considera removível.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub path: PathBuf,
    pub kind: Kind,
    pub target: Target,
    pub bytes: u64,
    pub files: u64,
    pub age_days: u64,
}

/// Um item visto mas deliberadamente poupado (lista branca, symlink seguro).
#[derive(Clone, Debug)]
pub struct Ignored {
    pub path: PathBuf,
    pub reason: String,
    pub bytes: u64,
}

/// Resultado do scan, antes de qualquer remoção.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub candidates: Vec<Candidate>,
    pub ignored: Vec<Ignored>,
}

impl Scan {
    pub fn total_bytes(&self) -> u64 {
        self.candidates.iter().map(|c| c.bytes).sum()
    }

    pub fn total_files(&self) -> u64 {
        self.candidates.iter().map(|c| c.files).sum()
    }
}

/// O que aconteceu numa execução. `deleted` guarda os candidatos que sumiram.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub free_before: u64,
    pub did_nothing: bool,
    pub scan: Scan,
    pub deleted: Vec<Candidate>,
    pub failed: Vec<(PathBuf, String)>,
}

impl Outcome {
    pub fn freed_bytes(&self) -> u64 {
        self.deleted.iter().map(|c| c.bytes).sum()
    }
}

/// Mede o espaço livre do volume que contém `path` com `df -kP`.
///
/// Uma chamada de processo por execução; o resto é Rust puro.
pub fn free_bytes(path: &Path) -> Result<u64, Error> {
    let output = Command::new("df").arg("-kP").arg(path).output()?;
    if !output.status.success() {
        return Err(Error::Df(format!(
            "df saiu com {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text
        .lines()
        .rfind(|line| !line.trim().is_empty())
        .ok_or_else(|| Error::Df("df não devolveu linhas".into()))?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    // -P: filesystem blocos usados livres capacidade ... ponto-de-montagem
    let avail: u64 = fields
        .get(3)
        .ok_or_else(|| Error::Df(format!("linha inesperada: {line}")))?
        .parse()
        .map_err(|_| Error::Df(format!("blocos livres ilegíveis: {line}")))?;
    Ok(avail.saturating_mul(1024))
}

/// Lista candidatos sob `root`. Não apaga nada.
pub fn scan(root: &Path, config: &ScanConfig) -> Scan {
    let mut scan = Scan::default();
    scan_caches(root, config.platform, &mut scan);
    if config.platform == Platform::Macos {
        scan_derived_data(root, &mut scan);
        scan_crash_reporter(root, &mut scan);
    }
    scan_logs(root, config.platform, &mut scan, &config.protected);
    scan_incrementals(root, config.platform, &mut scan);
    if config.downloads {
        scan_downloads(root, &mut scan);
    }
    if config.dev {
        scan_dev(root, config.platform, &mut scan, config.work_age_days);
    }
    if config.targets {
        scan_targets(root, config.platform, &mut scan, config.target_quiet_secs);
    }
    scan.candidates
        .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    scan.ignored.sort_by(|a, b| a.path.cmp(&b.path));
    scan
}

/// Executa o agente: mede o volume, decide, lista e (só em `Now`) apaga.
///
/// Escreve o relatório em `out`; o log é anexado ao arquivo de `opts.log`.
pub fn run(opts: &Options, out: &mut impl Write) -> Result<Outcome, Error> {
    let root = opts.root.canonicalize().map_err(|e| {
        Error::Io(io::Error::new(
            e.kind(),
            format!("raiz {}: {e}", opts.root.display()),
        ))
    })?;
    if !root.is_dir() {
        return Err(Error::NoRoot(root));
    }

    // O log é normalizado antes do scan para poder ser protegido: nunca
    // apagamos o arquivo em que estamos escrevendo.
    let log = absolutize(&root, &opts.log);
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)?;
    }
    let lock_path = opts.platform.state_dir(&root).join("clean.lock");
    let _lock = Lock::acquire(&lock_path)?;

    let free = match opts.free_override {
        Some(bytes) => bytes,
        None => free_bytes(&root)?,
    };

    let mut outcome = Outcome {
        free_before: free,
        ..Outcome::default()
    };

    // Em `--dev` e `--targets` o limiar de disco não se aplica: o modo é uma
    // limpeza explícita do workspace, sempre com dry-run como padrão.
    if !opts.dev && !opts.targets && free > opts.threshold_bytes {
        writeln!(
            out,
            "nada a fazer: {} livres (limiar {}).",
            format_bytes(free),
            format_bytes(opts.threshold_bytes)
        )?;
        outcome.did_nothing = true;
        return Ok(outcome);
    }

    let scan_config = ScanConfig {
        downloads: opts.downloads,
        dev: opts.dev,
        targets: opts.targets,
        work_age_days: opts.work_age_days,
        target_quiet_secs: TARGET_QUIET_SECS,
        force_build_active: opts.force_build_active,
        protected: vec![log.clone()],
        platform: opts.platform,
    };

    // Pausa manual ou build ativo: antes de qualquer scan do modo targets,
    // nada é apagado e o motivo fica registrado no log.
    if opts.targets {
        if let Some(reason) = targets_deferred_reason(&root, &scan_config) {
            writeln!(out, "adiado: {reason}")?;
            log_deferred(&log, opts, &root, free, &reason)
                .unwrap_or_else(|e| warn_log(out, &log, e));
            outcome.did_nothing = true;
            return Ok(outcome);
        }
    }

    let scan = scan(&root, &scan_config);
    outcome.scan = scan.clone();
    let is_home = real_home().as_deref() == Some(root.as_path());
    let show = |p: &Path| display_path(&root, is_home, p);

    writeln!(out, "anima-clean — {}", opts.mode.id())?;
    writeln!(out, "raiz: {}", root.display())?;
    if opts.dev {
        writeln!(
            out,
            "escopo: dev (dist/tmp/.DS_Store/.work antigos; limiar de disco ignorado, .work > {} dias)",
            opts.work_age_days
        )?;
    }
    if opts.targets {
        writeln!(
            out,
            "escopo: targets (target/ do Cargo em Documents/Developer; limiar de disco ignorado, quietude {} s)",
            TARGET_QUIET_SECS
        )?;
    }
    writeln!(
        out,
        "volume livre: {} (limiar {})",
        format_bytes(free),
        format_bytes(opts.threshold_bytes)
    )?;
    writeln!(
        out,
        "candidatos: {} itens, {}",
        scan.candidates.len(),
        format_bytes(scan.total_bytes())
    )?;

    if !scan.candidates.is_empty() {
        writeln!(out)?;
        let verb = match opts.mode {
            RunMode::DryRun => "apagaria",
            RunMode::Now => "apagar",
        };
        for c in &scan.candidates {
            writeln!(
                out,
                "  {verb:<9} {:<12} {:>10}  {}  ({} dias, {} arquivos)",
                c.kind.label(),
                format_bytes(c.bytes),
                show(&c.path),
                c.age_days,
                c.files
            )?;
        }
    }

    if !scan.ignored.is_empty() {
        writeln!(out)?;
        for i in &scan.ignored {
            let size = if i.bytes > 0 {
                format!(" {:>10}", format_bytes(i.bytes))
            } else {
                String::new()
            };
            writeln!(out, "  ignorado ({}){size}  {}", i.reason, show(&i.path))?;
        }
    }

    if scan.candidates.is_empty() {
        writeln!(out, "\nnada para limpar.")?;
    }

    match opts.mode {
        RunMode::DryRun => {
            writeln!(
                out,
                "\nnada foi apagado (dry-run). use --now para executar."
            )?;
            log_run(&log, opts, &root, free, &scan, &outcome, false)
                .unwrap_or_else(|e| warn_log(out, &log, e));
        }
        RunMode::Now => {
            // Reconfere logo antes de apagar: um build pode ter começado (ou
            // o hold pode ter sido criado) durante o scan.
            if opts.targets && scan.candidates.iter().any(|c| c.kind == Kind::Target) {
                if let Some(reason) = targets_deferred_reason(&root, &scan_config) {
                    writeln!(out, "\nadiado: {reason}")?;
                    log_deferred(&log, opts, &root, free, &reason)
                        .unwrap_or_else(|e| warn_log(out, &log, e));
                    return Ok(outcome);
                }
            }
            if !scan.candidates.is_empty() {
                writeln!(out, "\napagando…")?;
            }
            for candidate in &scan.candidates {
                match remove_candidate(&root, candidate) {
                    Ok(Removed::Gone) => {
                        writeln!(out, "  sumiu   {}", show(&candidate.path))?;
                    }
                    Ok(Removed::Deleted) => {
                        writeln!(
                            out,
                            "  apagado {:<12} {:>10}  {}",
                            candidate.kind.label(),
                            format_bytes(candidate.bytes),
                            show(&candidate.path)
                        )?;
                        outcome.deleted.push(candidate.clone());
                    }
                    Err(reason) => {
                        writeln!(
                            out,
                            "  falhou  {:<12}  {}: {reason}",
                            candidate.kind.label(),
                            show(&candidate.path)
                        )?;
                        outcome
                            .failed
                            .push((candidate.path.clone(), reason.to_string()));
                    }
                }
            }
            writeln!(
                out,
                "\napagados: {} itens, {}",
                outcome.deleted.len(),
                format_bytes(outcome.freed_bytes())
            )?;
            if !outcome.failed.is_empty() {
                writeln!(out, "falhas: {}", outcome.failed.len())?;
            }
            writeln!(out, "log: {}", log.display())?;
            log_run(&log, opts, &root, free, &scan, &outcome, true)
                .unwrap_or_else(|e| warn_log(out, &log, e));
        }
    }

    Ok(outcome)
}

/// Remove um candidato validado. Qualquer dúvida vira erro e o item fica.
fn remove_candidate(root: &Path, candidate: &Candidate) -> Result<Removed, String> {
    let meta = match fs::symlink_metadata(&candidate.path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Removed::Gone),
        Err(e) => return Err(e.to_string()),
    };
    if meta.file_type().is_symlink() {
        return Err("symlink recusado".into());
    }
    let real = candidate
        .path
        .canonicalize()
        .map_err(|e| format!("canonicalizar: {e}"))?;
    if real == root || !real.starts_with(root) {
        return Err("fora da raiz".into());
    }
    if candidate.path.parent() == Some(root) {
        if let Some(name) = candidate.path.file_name() {
            if name.to_string_lossy().starts_with('.') {
                return Err("dotfile da raiz".into());
            }
        }
    }
    match candidate.target {
        Target::Dir => {
            if !meta.is_dir() {
                return Err("não é diretório".into());
            }
            // Um `target` só sai no modo targets se ainda for de Cargo (pode
            // ter sido trocado por outra pasta entre o scan e a remoção).
            if candidate.kind == Kind::Target && !is_cargo_target(&real) {
                return Err("não é um target do Cargo".into());
            }
            // Worktree git só sai via `git worktree remove`, depois de
            // reconferir que não há alterações não commitadas.
            if candidate.kind == Kind::Work && is_git_worktree(&real) {
                match worktree_clean(&real) {
                    Ok(true) => {}
                    Ok(false) => return Err("worktree com alterações não commitadas".into()),
                    Err(reason) => return Err(format!("git status falhou: {reason}")),
                }
                let output = Command::new("git")
                    .arg("-C")
                    .arg(&real)
                    .args(["worktree", "remove"])
                    .arg(&real)
                    .output()
                    .map_err(|e| format!("git worktree remove: {e}"))?;
                if !output.status.success() {
                    return Err(format!(
                        "git worktree remove: {}",
                        String::from_utf8_lossy(&output.stderr).trim()
                    ));
                }
                return Ok(Removed::Deleted);
            }
            // Removemos o caminho canonicalizado, o mesmo que foi validado.
            fs::remove_dir_all(&real).map_err(|e| e.to_string())?;
        }
        Target::File => {
            if !meta.is_file() {
                return Err("não é arquivo".into());
            }
            fs::remove_file(&real).map_err(|e| e.to_string())?;
        }
    }
    Ok(Removed::Deleted)
}

enum Removed {
    Deleted,
    Gone,
}

fn scan_caches(root: &Path, platform: Platform, scan: &mut Scan) {
    let dir = platform.cache_dir(root);
    for entry in sorted_entries(&dir) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            if age_days(&meta).is_some_and(|age| age > CACHE_AGE_DAYS) {
                scan.ignored.push(Ignored {
                    path,
                    reason: "symlink, não seguido".into(),
                    bytes: 0,
                });
            }
            continue;
        }
        if !meta.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        // O diretório `anima` nunca sai inteiro (é lista branca), mas os
        // subcaches antigos que a suíte deixou dentro dele podem sair.
        if name == "anima" {
            scan_anima_cache(&path, scan);
        }
        let Some(age) = age_days(&meta) else {
            continue;
        };
        if age <= CACHE_AGE_DAYS {
            continue;
        }
        let protected = CACHE_PROTECTED.contains(&name.as_str());
        let whitelisted = CACHE_WHITELIST.contains(&name.as_str());
        let (bytes, files) = measure(&path);
        // Diretório vazio (ou ilegível, ex.: caches protegidos pelo macOS)
        // não libera espaço; pular evita falhas de permissão repetidas no log.
        if files == 0 && bytes == 0 {
            continue;
        }
        if protected || whitelisted {
            scan.ignored.push(Ignored {
                path,
                reason: if protected {
                    "protegido, nunca apagar".into()
                } else {
                    "lista branca".into()
                },
                bytes,
            });
            continue;
        }
        scan.candidates.push(Candidate {
            path,
            kind: Kind::Cache,
            target: Target::Dir,
            bytes,
            files,
            age_days: age,
        });
    }
}

/// Dentro de `~/Library/Caches/anima`, só subdiretórios antigos são
/// candidatos; o diretório pai e arquivos soltos ficam. Usa o mtime mais novo
/// da árvore para nunca apagar um target em uso.
fn scan_anima_cache(dir: &Path, scan: &mut Scan) {
    for entry in sorted_entries(dir) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let Some(newest) = newest_mtime(&path) else {
            continue;
        };
        let age = age_of(newest);
        if age <= CACHE_AGE_DAYS {
            continue;
        }
        let (bytes, files) = measure(&path);
        scan.candidates.push(Candidate {
            path,
            kind: Kind::AnimaCache,
            target: Target::Dir,
            bytes,
            files,
            age_days: age,
        });
    }
}

fn scan_derived_data(root: &Path, scan: &mut Scan) {
    let dir = root
        .join("Library")
        .join("Developer")
        .join("Xcode")
        .join("DerivedData");
    for entry in sorted_entries(&dir) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let Some(age) = age_days(&meta) else {
            continue;
        };
        if age <= OLD_AGE_DAYS {
            continue;
        }
        let (bytes, files) = measure(&path);
        scan.candidates.push(Candidate {
            path,
            kind: Kind::DerivedData,
            target: Target::Dir,
            bytes,
            files,
            age_days: age,
        });
    }
}

fn scan_logs(root: &Path, platform: Platform, scan: &mut Scan, protected: &[PathBuf]) {
    // macOS: ~/Library/Logs inteiro. Linux: só os logs da própria suíte em
    // ~/.local/state/anima — o estado de outros apps não é nosso para apagar.
    let dir = match platform {
        Platform::Macos => root.join("Library").join("Logs"),
        Platform::Linux => platform.state_dir(root),
    };
    let mut files = Vec::new();
    collect_files(&dir, &mut files, 0);
    for path in files {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(age) = age_days(&meta) else {
            continue;
        };
        if age <= OLD_AGE_DAYS {
            continue;
        }
        if protected.iter().any(|p| same_path(p, &path)) {
            continue;
        }
        scan.candidates.push(Candidate {
            path,
            kind: Kind::Log,
            target: Target::File,
            bytes: meta.len(),
            files: 1,
            age_days: age,
        });
    }
}

fn scan_crash_reporter(root: &Path, scan: &mut Scan) {
    let dir = root
        .join("Library")
        .join("Application Support")
        .join("CrashReporter");
    for entry in sorted_entries(&dir) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if entry.file_name().to_string_lossy() == ".DS_Store" {
            continue;
        }
        let Some(age) = age_days(&meta) else {
            continue;
        };
        if age <= OLD_AGE_DAYS {
            continue;
        }
        let (bytes, files, target) = if meta.is_dir() {
            let (b, f) = measure(&path);
            (b, f, Target::Dir)
        } else if meta.is_file() {
            (meta.len(), 1, Target::File)
        } else {
            continue;
        };
        scan.candidates.push(Candidate {
            path,
            kind: Kind::CrashReporter,
            target,
            bytes,
            files,
            age_days: age,
        });
    }
}

fn scan_incrementals(root: &Path, platform: Platform, scan: &mut Scan) {
    for base in platform.project_bases() {
        let dir = root.join(base);
        if dir.is_dir() {
            walk_for_targets(&dir, scan, 0);
        }
    }
}

/// Anda até achar um diretório `target`; só `<profile>/incremental` é
/// candidato (inclusive alvos cruzados `target/<triple>/<profile>/incremental`).
/// O `target` inteiro nunca é apagado, nem com flag.
fn walk_for_targets(dir: &Path, scan: &mut Scan, depth: u32) {
    if depth > 6 {
        return;
    }
    if dir
        .file_name()
        .is_some_and(|name| name.to_string_lossy() == "target")
    {
        scan_target_incrementals(dir, scan);
        return;
    }
    for entry in sorted_entries(dir) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        walk_for_targets(&path, scan, depth + 1);
    }
}

fn scan_target_incrementals(target: &Path, scan: &mut Scan) {
    for profile in sorted_entries(target) {
        let profile_path = profile.path();
        let Ok(meta) = fs::symlink_metadata(&profile_path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        consider_incremental(&profile_path.join("incremental"), scan);
        // Alvos cruzados: target/<triple>/<profile>/incremental.
        for sub in sorted_entries(&profile_path) {
            let sub_path = sub.path();
            let Ok(sub_meta) = fs::symlink_metadata(&sub_path) else {
                continue;
            };
            if sub_meta.file_type().is_symlink() || !sub_meta.is_dir() {
                continue;
            }
            consider_incremental(&sub_path.join("incremental"), scan);
        }
    }
}

fn consider_incremental(path: &Path, scan: &mut Scan) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return;
    }
    let Some(newest) = newest_mtime(path) else {
        return;
    };
    let age = age_of(newest);
    if age <= OLD_AGE_DAYS {
        return;
    }
    let (bytes, files) = measure(path);
    scan.candidates.push(Candidate {
        path: path.to_path_buf(),
        kind: Kind::Incremental,
        target: Target::Dir,
        bytes,
        files,
        age_days: age,
    });
}

/// Caminho do arquivo de pausa manual do modo `--targets`.
fn targets_hold_path(root: &Path, platform: Platform) -> PathBuf {
    platform.hold_path(root)
}

/// Log padrão sob a raiz: `~/Library/Logs` no macOS,
/// `~/.local/state/anima` no Linux.
pub fn default_log_path(root: &Path, platform: Platform) -> PathBuf {
    match platform {
        Platform::Macos => root.join("Library").join("Logs").join("anima-clean.log"),
        Platform::Linux => platform.state_dir(root).join("anima-clean.log"),
    }
}

/// `true` se há processo de build Rust do usuário em andamento.
///
/// Conservador: se `ps` não puder ser consultado, devolve `true` (adia a
/// limpeza em vez de arriscar apagar um target em uso).
pub fn build_process_active() -> bool {
    let Ok(output) = Command::new("/bin/ps").args(["-axo", "comm="]).output() else {
        return true;
    };
    if !output.status.success() {
        return true;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(comm_is_build_process)
}

fn comm_is_build_process(line: &str) -> bool {
    let line = line.trim();
    if line.is_empty() {
        return false;
    }
    let name = Path::new(line)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(line);
    BUILD_PROCESSES.contains(&name)
}

/// Motivo para adiar o modo `--targets` (pausa manual ou build ativo), ou
/// `None` quando pode seguir.
fn targets_deferred_reason(root: &Path, config: &ScanConfig) -> Option<String> {
    let hold = targets_hold_path(root, config.platform);
    if fs::symlink_metadata(&hold).is_ok() {
        return Some(format!("pausa manual ativa ({})", hold.display()));
    }
    if config.build_active() {
        return Some("build em andamento; adiado".into());
    }
    None
}

/// Pastas `target/` do Cargo em `Documents` e `Developer`. Só roda com
/// `--targets`.
fn scan_targets(root: &Path, platform: Platform, scan: &mut Scan, quiet_secs: u64) {
    for base in platform.project_bases() {
        let dir = root.join(base);
        if dir.is_dir() {
            walk_target_dirs(&dir, scan, quiet_secs, 0);
        }
    }
}

fn walk_target_dirs(dir: &Path, scan: &mut Scan, quiet_secs: u64, depth: u32) {
    if depth > 6 {
        return;
    }
    for entry in sorted_entries(dir) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == "target" {
            consider_cargo_target(&path, scan, quiet_secs);
            continue;
        }
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        walk_target_dirs(&path, scan, quiet_secs, depth + 1);
    }
}

/// Um diretório `target` só é de Cargo se tiver `CACHEDIR.TAG` com "cargo"
/// (arquivo criado pelo Cargo), `.rustc_info.json`, ou um subdiretório
/// `debug`/`release` com um desses marcadores.
fn is_cargo_target(dir: &Path) -> bool {
    if cargo_cachedir_tag(&dir.join("CACHEDIR.TAG"))
        || is_file_nofollow(&dir.join(".rustc_info.json"))
    {
        return true;
    }
    for profile in ["debug", "release"] {
        let p = dir.join(profile);
        if is_file_nofollow(&p.join("CACHEDIR.TAG"))
            || is_file_nofollow(&p.join(".rustc_info.json"))
        {
            return true;
        }
    }
    false
}

fn cargo_cachedir_tag(path: &Path) -> bool {
    if !is_file_nofollow(path) {
        return false;
    }
    fs::read_to_string(path)
        .map(|text| text.to_ascii_lowercase().contains("cargo"))
        .unwrap_or(false)
}

fn is_file_nofollow(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
}

fn consider_cargo_target(path: &Path, scan: &mut Scan, quiet_secs: u64) {
    if !is_cargo_target(path) {
        return;
    }
    let Some(newest) = newest_mtime(path) else {
        return;
    };
    // Atividade recente em qualquer arquivo da árvore adia o candidato.
    let age_secs = SystemTime::now()
        .duration_since(newest)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if age_secs < quiet_secs {
        return;
    }
    let (bytes, files) = measure(path);
    scan.candidates.push(Candidate {
        path: path.to_path_buf(),
        kind: Kind::Target,
        target: Target::Dir,
        bytes,
        files,
        age_days: age_secs / DAY_SECS,
    });
}

/// Lixo do workspace de desenvolvimento: `dist/` gerado, temporários de
/// build, `.DS_Store` e entradas antigas de `.work`. Só roda com `--dev`.
fn scan_dev(root: &Path, platform: Platform, scan: &mut Scan, work_age_days: u64) {
    for base in platform.project_bases() {
        let dir = root.join(base);
        if dir.is_dir() {
            walk_dev(&dir, scan, work_age_days, 0);
        }
    }
}

fn walk_dev(dir: &Path, scan: &mut Scan, work_age_days: u64, depth: u32) {
    if depth > 8 {
        return;
    }
    for entry in sorted_entries(dir) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if meta.is_dir() {
            if name == ".work" {
                if depth <= 4 {
                    scan_work_dir(&path, scan, work_age_days);
                }
                continue;
            }
            if name.ends_with(".tmp") {
                consider_temp_dir(&path, scan);
                continue;
            }
            if name == "dist" {
                consider_dist(&path, scan);
                continue;
            }
            if name == "target" || name == ".git" || name == "node_modules" || name.starts_with('.')
            {
                continue;
            }
            walk_dev(&path, scan, work_age_days, depth + 1);
        } else if meta.is_file() {
            if name == ".DS_Store" {
                scan.candidates.push(Candidate {
                    path,
                    kind: Kind::DsStore,
                    target: Target::File,
                    bytes: meta.len(),
                    files: 1,
                    age_days: age_days(&meta).unwrap_or(0),
                });
                continue;
            }
            if !is_temp_name(&name) {
                continue;
            }
            let Some(age) = age_days(&meta) else {
                continue;
            };
            if age <= TEMP_AGE_DAYS {
                continue;
            }
            scan.candidates.push(Candidate {
                path,
                kind: Kind::TempFile,
                target: Target::File,
                bytes: meta.len(),
                files: 1,
                age_days: age,
            });
        }
    }
}

fn is_temp_name(name: &str) -> bool {
    name.ends_with(".tmp")
        || name.ends_with(".rs.bk")
        || name.ends_with(".orig")
        || name.ends_with(".rej")
        || name.ends_with(".swp")
        || name.ends_with(".swo")
        || (name.ends_with('~') && name.len() > 1)
}

fn consider_temp_dir(path: &Path, scan: &mut Scan) {
    let Some(newest) = newest_mtime(path) else {
        return;
    };
    let age = age_of(newest);
    if age <= TEMP_AGE_DAYS {
        return;
    }
    let (bytes, files) = measure(path);
    scan.candidates.push(Candidate {
        path: path.to_path_buf(),
        kind: Kind::TempFile,
        target: Target::Dir,
        bytes,
        files,
        age_days: age,
    });
}

fn consider_dist(path: &Path, scan: &mut Scan) {
    let Some(newest) = newest_mtime(path) else {
        return;
    };
    let age = age_of(newest);
    if age <= DIST_AGE_DAYS {
        return;
    }
    let (bytes, files) = measure(path);
    scan.candidates.push(Candidate {
        path: path.to_path_buf(),
        kind: Kind::Dist,
        target: Target::Dir,
        bytes,
        files,
        age_days: age,
    });
}

/// Entradas antigas de `.work`: worktrees git só são candidatas quando
/// `git status --porcelain` está vazio; scratch sem `.git` sai pela idade.
/// O `.work` em si nunca é apagado.
fn scan_work_dir(work: &Path, scan: &mut Scan, work_age_days: u64) {
    for entry in sorted_entries(work) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if meta.is_dir() && WORK_WHITELIST.contains(&name.to_lowercase().as_str()) {
            scan.ignored.push(Ignored {
                path,
                reason: "protegido, nunca apagar".into(),
                bytes: 0,
            });
            continue;
        }
        if meta.is_file() && name == ".DS_Store" {
            scan.candidates.push(Candidate {
                path,
                kind: Kind::DsStore,
                target: Target::File,
                bytes: meta.len(),
                files: 1,
                age_days: age_days(&meta).unwrap_or(0),
            });
            continue;
        }
        if !meta.is_dir() {
            continue;
        }
        let Some(newest) = newest_mtime(&path) else {
            continue;
        };
        let age = age_of(newest);
        if age <= work_age_days {
            continue;
        }
        if is_git_worktree(&path) {
            match worktree_clean(&path) {
                Ok(true) => {}
                Ok(false) => {
                    let (bytes, _) = measure(&path);
                    scan.ignored.push(Ignored {
                        path,
                        reason: "worktree com alterações não commitadas".into(),
                        bytes,
                    });
                    continue;
                }
                Err(reason) => {
                    let (bytes, _) = measure(&path);
                    scan.ignored.push(Ignored {
                        path,
                        reason: format!("worktree não verificado: {reason}"),
                        bytes,
                    });
                    continue;
                }
            }
        }
        let (bytes, files) = measure(&path);
        scan.candidates.push(Candidate {
            path,
            kind: Kind::Work,
            target: Target::Dir,
            bytes,
            files,
            age_days: age,
        });
    }
}

fn is_git_worktree(path: &Path) -> bool {
    fs::symlink_metadata(path.join(".git")).is_ok()
}

/// `true` só quando o worktree existe e não tem alterações nem arquivos
/// não rastreados (ignorados não contam). `Err` quando o git não respondeu.
fn worktree_clean(path: &Path) -> Result<bool, String> {
    let output = Command::new("git")
        .current_dir(path)
        .args(["--no-optional-locks", "status", "--porcelain"])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr.trim().to_string());
    }
    Ok(output.stdout.iter().all(|b| b.is_ascii_whitespace()))
}

fn scan_downloads(root: &Path, scan: &mut Scan) {
    let dir = root.join("Downloads");
    for entry in sorted_entries(&dir) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Some(age) = age_days(&meta) else {
            continue;
        };
        if age <= DOWNLOAD_AGE_DAYS {
            continue;
        }
        let (bytes, files, target) = if meta.is_dir() {
            let (b, f) = measure(&path);
            (b, f, Target::Dir)
        } else if meta.is_file() {
            (meta.len(), 1, Target::File)
        } else {
            continue;
        };
        scan.candidates.push(Candidate {
            path,
            kind: Kind::Download,
            target,
            bytes,
            files,
            age_days: age,
        });
    }
}

fn sorted_entries(dir: &Path) -> Vec<fs::DirEntry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    entries
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 16 {
        return;
    }
    for entry in sorted_entries(dir) {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files(&path, out, depth + 1);
        } else if meta.is_file() && entry.file_name().to_string_lossy() != ".DS_Store" {
            out.push(path);
        }
    }
}

/// Soma bytes e arquivos de uma árvore sem seguir symlinks.
fn measure(path: &Path) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if meta.file_type().is_symlink() {
        return (0, 0);
    }
    if meta.is_file() {
        return (meta.len(), 1);
    }
    if !meta.is_dir() {
        return (0, 0);
    }
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let child = entry.path();
            let Ok(child_meta) = fs::symlink_metadata(&child) else {
                continue;
            };
            if child_meta.file_type().is_symlink() {
                continue;
            }
            if child_meta.is_dir() {
                stack.push(child);
            } else if child_meta.is_file() {
                bytes = bytes.saturating_add(child_meta.len());
                files += 1;
            }
        }
    }
    (bytes, files)
}

fn newest_mtime(path: &Path) -> Option<SystemTime> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }
    let mut newest = meta.modified().ok()?;
    if !meta.is_dir() {
        return Some(newest);
    }
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let child = entry.path();
            let Ok(child_meta) = fs::symlink_metadata(&child) else {
                continue;
            };
            if child_meta.file_type().is_symlink() {
                continue;
            }
            if let Ok(modified) = child_meta.modified() {
                if modified > newest {
                    newest = modified;
                }
            }
            if child_meta.is_dir() {
                stack.push(child);
            }
        }
    }
    Some(newest)
}

fn age_days(meta: &Metadata) -> Option<u64> {
    let modified = meta.modified().ok()?;
    let elapsed = SystemTime::now().duration_since(modified).ok()?;
    Some(elapsed.as_secs() / DAY_SECS)
}

fn age_of(time: SystemTime) -> u64 {
    SystemTime::now()
        .duration_since(time)
        .map(|d| d.as_secs() / DAY_SECS)
        .unwrap_or(0)
}

fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn absolutize(root: &Path, path: &Path) -> PathBuf {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if parent.exists() => parent
            .canonicalize()
            .unwrap_or_else(|_| parent.to_path_buf())
            .join(name),
        _ => path,
    }
}

fn real_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|home| home.canonicalize().ok())
}

fn display_path(root: &Path, is_home: bool, path: &Path) -> String {
    if is_home {
        if let Ok(rest) = path.strip_prefix(root) {
            if rest.as_os_str().is_empty() {
                return "~".into();
            }
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

fn warn_log(out: &mut impl Write, log: &Path, error: io::Error) {
    let _ = writeln!(
        out,
        "aviso: não consegui escrever o log {}: {error}",
        log.display()
    );
}

/// Registra uma execução adiada do modo `--targets` (pausa manual ou build).
fn log_deferred(
    path: &Path,
    opts: &Options,
    root: &Path,
    free: u64,
    reason: &str,
) -> io::Result<()> {
    let now = timestamp(SystemTime::now());
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(
        file,
        "{now} anima-clean mode={} dev={} targets={} root={} free={} threshold={} adiado: {reason}",
        opts.mode.id(),
        opts.dev,
        opts.targets,
        root.display(),
        free,
        opts.threshold_bytes
    )?;
    writeln!(
        file,
        "{now} anima-clean end mode={} deleted=0 freed=0 failed=0",
        opts.mode.id()
    )?;
    Ok(())
}

fn log_run(
    path: &Path,
    opts: &Options,
    root: &Path,
    free: u64,
    scan: &Scan,
    outcome: &Outcome,
    executed: bool,
) -> io::Result<()> {
    let started = timestamp(SystemTime::now());
    let mut lines = Vec::new();
    lines.push(format!(
        "{started} anima-clean mode={} dev={} targets={} root={} free={} threshold={} candidates={} bytes={}",
        opts.mode.id(),
        opts.dev,
        opts.targets,
        root.display(),
        free,
        opts.threshold_bytes,
        scan.candidates.len(),
        scan.total_bytes()
    ));
    for candidate in &scan.candidates {
        lines.push(format!(
            "{started}   {} {:>10} {:>9}d {} {}",
            if executed { "remove" } else { "skip" },
            format_bytes(candidate.bytes),
            candidate.age_days,
            candidate.kind.label(),
            candidate.path.display()
        ));
    }
    for ignored in &scan.ignored {
        lines.push(format!(
            "{started}   keep {:>10} {} ({})",
            format_bytes(ignored.bytes),
            ignored.path.display(),
            ignored.reason
        ));
    }
    let ended = timestamp(SystemTime::now());
    lines.push(format!(
        "{ended} anima-clean end mode={} deleted={} freed={} failed={}",
        opts.mode.id(),
        outcome.deleted.len(),
        outcome.freed_bytes(),
        outcome.failed.len()
    ));

    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    for line in lines {
        writeln!(file, "{line}")?;
    }
    Ok(())
}

fn timestamp(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let days = seconds.div_euclid(DAY_SECS as i64);
    let rest = seconds.rem_euclid(DAY_SECS as i64);
    let (year, month, day) = civil_from_days(days);
    let hour = rest / 3600;
    let minute = (rest % 3600) / 60;
    let second = rest % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Dias desde 1970-01-01 para data civil (algoritmo de Howard Hinnant).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { y + 1 } else { y }, month, day)
}

/// Formata bytes em unidades de 1024, como o macOS.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

struct Lock {
    path: PathBuf,
}

impl Lock {
    fn acquire(path: &Path) -> Result<Lock, Error> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        for attempt in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut file) => {
                    let _ = writeln!(file, "{}", std::process::id());
                    return Ok(Lock {
                        path: path.to_path_buf(),
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    if attempt == 0 && lock_is_stale(path) {
                        let _ = fs::remove_file(path);
                        continue;
                    }
                    return Err(Error::Locked(path.to_path_buf()));
                }
                Err(e) => return Err(Error::Io(e)),
            }
        }
        Err(Error::Locked(path.to_path_buf()))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn lock_is_stale(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .map(|modified| {
            modified.elapsed().unwrap_or(Duration::ZERO)
                > Duration::from_secs(LOCK_STALE_HOURS * 3600)
        })
        .unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    struct Fixture {
        tmp: TempDir,
        root: PathBuf,
        outside: TempDir,
    }

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; bytes]).unwrap();
    }

    fn age(path: &Path, days: u64) {
        let when = SystemTime::now() - Duration::from_secs(days * DAY_SECS + 3600);
        let file = File::open(path).unwrap();
        file.set_times(fs::FileTimes::new().set_modified(when).set_accessed(when))
            .unwrap();
    }

    /// Envelhece a árvore inteira (filhos antes dos pais), sem seguir symlinks.
    fn age_tree(path: &Path, days: u64) {
        fn walk(path: &Path, days: u64) {
            let Ok(meta) = fs::symlink_metadata(path) else {
                return;
            };
            if meta.file_type().is_symlink() {
                return;
            }
            if meta.is_dir() {
                if let Ok(read) = fs::read_dir(path) {
                    for entry in read.flatten() {
                        walk(&entry.path(), days);
                    }
                }
            }
            age(path, days);
        }
        walk(path, days);
    }

    fn age_secs(path: &Path, secs: u64) {
        let when = SystemTime::now() - Duration::from_secs(secs);
        let file = File::open(path).unwrap();
        file.set_times(fs::FileTimes::new().set_modified(when).set_accessed(when))
            .unwrap();
    }

    /// Envelhece a árvore inteira em segundos (filhos antes dos pais).
    fn age_tree_secs(path: &Path, secs: u64) {
        fn walk(path: &Path, secs: u64) {
            let Ok(meta) = fs::symlink_metadata(path) else {
                return;
            };
            if meta.file_type().is_symlink() {
                return;
            }
            if meta.is_dir() {
                if let Ok(read) = fs::read_dir(path) {
                    for entry in read.flatten() {
                        walk(&entry.path(), secs);
                    }
                }
            }
            age_secs(path, secs);
        }
        walk(path, secs);
    }

    fn write_text(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    const CARGO_TAG: &str =
        "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n";

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();
        let outside = tempfile::tempdir().unwrap();

        // Caches: um velho (candidato), um novo, os da suíte e um symlink.
        write(&root.join("Library/Caches/velho/grande.bin"), 8192);
        age(&root.join("Library/Caches/velho/grande.bin"), 20);
        age(&root.join("Library/Caches/velho"), 20);
        write(&root.join("Library/Caches/novo/pequeno.bin"), 1024);
        for name in ["anima", "techne", "ateliet", "Cargo"] {
            write(&root.join(format!("Library/Caches/{name}/obra.bin")), 4096);
            age(&root.join(format!("Library/Caches/{name}/obra.bin")), 90);
            age(&root.join(format!("Library/Caches/{name}")), 90);
        }
        write(&root.join("Library/Caches/rustup/toolchain.bin"), 2048);
        age(&root.join("Library/Caches/rustup/toolchain.bin"), 90);
        age(&root.join("Library/Caches/rustup"), 90);
        write(&outside.path().join("precioso.txt"), 32);
        symlink(outside.path(), root.join("Library/Caches/fora")).unwrap();

        // DerivedData: um velho, um novo.
        write(
            &root.join("Library/Developer/Xcode/DerivedData/Velho/build.o"),
            4096,
        );
        age(
            &root.join("Library/Developer/Xcode/DerivedData/Velho/build.o"),
            45,
        );
        age(&root.join("Library/Developer/Xcode/DerivedData/Velho"), 45);
        write(
            &root.join("Library/Developer/Xcode/DerivedData/Novo/build.o"),
            512,
        );

        // Logs: um velho, um novo.
        write(&root.join("Library/Logs/antigo.log"), 700);
        age(&root.join("Library/Logs/antigo.log"), 40);
        write(&root.join("Library/Logs/recente.log"), 100);

        // CrashReporter: um velho, um novo.
        write(
            &root.join("Library/Application Support/CrashReporter/velho.ips"),
            300,
        );
        age(
            &root.join("Library/Application Support/CrashReporter/velho.ips"),
            40,
        );
        write(
            &root.join("Library/Application Support/CrashReporter/novo.ips"),
            200,
        );

        // Cargo: incremental antigo num projeto, recente noutro.
        write(
            &root.join("Documents/projeto/target/debug/incremental/app-1/chunk.o"),
            2048,
        );
        age(
            &root.join("Documents/projeto/target/debug/incremental/app-1/chunk.o"),
            40,
        );
        age(
            &root.join("Documents/projeto/target/debug/incremental/app-1"),
            40,
        );
        age(&root.join("Documents/projeto/target/debug/incremental"), 40);
        write(
            &root.join("Developer/novo/target/debug/incremental/app-2/chunk.o"),
            256,
        );

        // Downloads: um velho, um novo (só entram com --downloads).
        write(&root.join("Downloads/antigo.dmg"), 1500);
        age(&root.join("Downloads/antigo.dmg"), 120);
        write(&root.join("Downloads/recente.zip"), 400);

        Fixture { tmp, root, outside }
    }

    fn options(root: &Path, mode: RunMode, free: u64) -> Options {
        Options {
            root: root.to_path_buf(),
            log: root.join("Library/Logs/anima-clean.log"),
            threshold_bytes: DEFAULT_THRESHOLD_MB * 1024 * 1024,
            mode,
            downloads: false,
            dev: false,
            targets: false,
            work_age_days: WORK_AGE_DAYS,
            free_override: Some(free),
            force_build_active: None,
            platform: Platform::Macos,
        }
    }

    /// Fixtures usam o layout do macOS; o layout Linux tem teste próprio.
    fn macos_config() -> ScanConfig {
        ScanConfig {
            platform: Platform::Macos,
            ..ScanConfig::default()
        }
    }

    fn relative<'a>(root: &Path, candidate: &'a Candidate) -> &'a Path {
        candidate.path.strip_prefix(root).unwrap()
    }

    #[test]
    fn scan_respects_ages_whitelist_and_symlinks() {
        let fx = fixture();
        let scan = scan(
            &fx.root,
            &ScanConfig {
                platform: Platform::Macos,
                ..macos_config()
            },
        );
        let found: Vec<&Path> = scan
            .candidates
            .iter()
            .map(|c| relative(&fx.root, c))
            .collect();

        assert!(found.contains(&Path::new("Library/Caches/velho")));
        assert!(found.contains(&Path::new("Library/Developer/Xcode/DerivedData/Velho")));
        assert!(found.contains(&Path::new("Library/Logs/antigo.log")));
        assert!(found.contains(&Path::new(
            "Library/Application Support/CrashReporter/velho.ips"
        )));
        assert!(found.contains(&Path::new("Documents/projeto/target/debug/incremental")));

        assert!(!found.contains(&Path::new("Library/Caches/novo")));
        assert!(!found.contains(&Path::new("Library/Caches/anima")));
        assert!(!found.contains(&Path::new("Library/Caches/techne")));
        assert!(!found.contains(&Path::new("Library/Caches/ateliet")));
        assert!(!found.contains(&Path::new("Library/Caches/Cargo")));
        assert!(!found.contains(&Path::new("Library/Caches/rustup")));
        assert!(!found.contains(&Path::new("Library/Caches/fora")));
        assert!(!found.contains(&Path::new("Library/Logs/recente.log")));
        assert!(!found.contains(&Path::new("Downloads/antigo.dmg")));
        assert!(!found.contains(&Path::new("Developer/novo/target/debug/incremental")));

        for name in ["anima", "techne", "ateliet", "Cargo"] {
            assert!(
                scan.ignored
                    .iter()
                    .any(|i| i.path == fx.root.join(format!("Library/Caches/{name}"))
                        && i.reason == "lista branca"),
                "a lista branca deveria poupar {name}"
            );
        }
        assert!(scan
            .ignored
            .iter()
            .any(|i| i.path.ends_with("Library/Caches/rustup") && i.reason.contains("protegido")));
    }

    #[test]
    fn dry_run_deletes_nothing() {
        let fx = fixture();
        let mut out = Vec::new();
        let outcome = run(&options(&fx.root, RunMode::DryRun, 0), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();

        assert!(!outcome.did_nothing);
        assert!(outcome.deleted.is_empty());
        assert!(text.contains("dry-run"));
        assert!(text.contains("nada foi apagado"));
        assert!(outcome.scan.total_bytes() > 0);

        for path in [
            "Library/Caches/velho",
            "Library/Developer/Xcode/DerivedData/Velho",
            "Library/Logs/antigo.log",
            "Library/Application Support/CrashReporter/velho.ips",
            "Documents/projeto/target/debug/incremental",
        ] {
            assert!(fx.root.join(path).exists(), "{path} sumiu no dry-run");
        }
        let log = fs::read_to_string(fx.root.join("Library/Logs/anima-clean.log")).unwrap();
        assert!(log.contains("anima-clean mode=dry-run"));
        assert!(log.contains("skip"));
    }

    #[test]
    fn now_deletes_only_candidates_and_keeps_the_rest() {
        let fx = fixture();
        let mut out = Vec::new();
        let outcome = run(&options(&fx.root, RunMode::Now, 0), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();

        assert!(text.contains("apagados:"));
        assert!(outcome.failed.is_empty());
        assert_eq!(outcome.deleted.len(), 5);
        assert!(outcome.freed_bytes() >= 8192 + 4096 + 700 + 300 + 2048);

        assert!(!fx.root.join("Library/Caches/velho").exists());
        assert!(!fx.root.join("Library/Logs/antigo.log").exists());
        assert!(!fx
            .root
            .join("Library/Application Support/CrashReporter/velho.ips")
            .exists());
        assert!(!fx
            .root
            .join("Documents/projeto/target/debug/incremental")
            .exists());

        // O que não é candidato continua no lugar.
        assert!(fx.root.join("Library/Caches/novo").exists());
        for name in ["anima", "techne", "ateliet", "Cargo"] {
            assert!(
                fx.root.join(format!("Library/Caches/{name}")).exists(),
                "a lista branca perdeu {name}"
            );
        }
        assert!(fx.root.join("Library/Caches/rustup").exists());
        assert!(fx.root.join("Library/Logs/recente.log").exists());
        assert!(fx.root.join("Downloads/antigo.dmg").exists());
        assert!(fx.root.join("Downloads/recente.zip").exists());
        assert!(fx.root.join("Documents/projeto/target/debug").exists());
        assert!(fx
            .root
            .join("Developer/novo/target/debug/incremental")
            .exists());

        // O symlink não foi seguido e o alvo fora do HOME está intacto.
        assert!(fx.root.join("Library/Caches/fora").is_symlink());
        assert!(fx.outside.path().join("precioso.txt").exists());

        let log = fs::read_to_string(fx.root.join("Library/Logs/anima-clean.log")).unwrap();
        assert!(log.contains("anima-clean mode=now"));
        assert!(log.contains("remove"));
        assert!(log.contains("anima-clean end"));
    }

    #[test]
    fn symlink_inside_a_candidate_is_not_followed() {
        let fx = fixture();
        // Um link dentro de um diretório que será apagado, apontando para fora.
        symlink(
            fx.outside.path().join("precioso.txt"),
            fx.root.join("Library/Caches/velho/link-externo"),
        )
        .unwrap();
        // Criar o link atualizou o mtime do diretório: reenvelhecemos.
        age(&fx.root.join("Library/Caches/velho"), 20);
        let mut out = Vec::new();
        let outcome = run(&options(&fx.root, RunMode::Now, 0), &mut out).unwrap();
        assert!(outcome
            .deleted
            .iter()
            .any(|c| c.path.ends_with("Library/Caches/velho")));
        assert!(!fx.root.join("Library/Caches/velho").exists());
        assert!(fx.outside.path().join("precioso.txt").exists());
    }

    #[test]
    fn above_threshold_does_nothing() {
        let fx = fixture();
        let mut out = Vec::new();
        let outcome = run(
            &options(&fx.root, RunMode::Now, 10 * 1024 * 1024 * 1024),
            &mut out,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(outcome.did_nothing);
        assert!(outcome.deleted.is_empty());
        assert!(text.contains("nada a fazer"));
        assert!(fx.root.join("Library/Caches/velho").exists());
    }

    #[test]
    fn downloads_need_the_flag() {
        let fx = fixture();

        let mut out = Vec::new();
        run(&options(&fx.root, RunMode::Now, 0), &mut out).unwrap();
        assert!(fx.root.join("Downloads/antigo.dmg").exists());

        let mut out = Vec::new();
        let mut opts = options(&fx.root, RunMode::Now, 0);
        opts.downloads = true;
        opts.log = fx.tmp.path().join("clean-downloads.log");
        let outcome = run(&opts, &mut out).unwrap();
        assert!(outcome
            .deleted
            .iter()
            .any(|c| c.path.ends_with("Downloads/antigo.dmg")));
        assert!(!fx.root.join("Downloads/antigo.dmg").exists());
        assert!(fx.root.join("Downloads/recente.zip").exists());
    }

    #[test]
    fn missing_paths_are_ignored_and_second_run_is_clean() {
        let fx = fixture();
        let mut out = Vec::new();
        let first = run(&options(&fx.root, RunMode::Now, 0), &mut out).unwrap();
        assert!(!first.deleted.is_empty());

        let mut out = Vec::new();
        let second = run(&options(&fx.root, RunMode::Now, 0), &mut out).unwrap();
        assert!(second.deleted.is_empty());
        assert!(second.failed.is_empty());
        assert!(String::from_utf8(out).unwrap().contains("nada para limpar"));
    }

    #[test]
    fn lock_blocks_a_second_writer() {
        let fx = fixture();
        let path = fx.root.join("lock-test");
        let first = Lock::acquire(&path).unwrap();
        assert!(matches!(Lock::acquire(&path), Err(Error::Locked(_))));
        drop(first);
        assert!(Lock::acquire(&path).is_ok());
    }

    #[test]
    fn stale_lock_is_broken_and_the_run_proceeds() {
        let fx = fixture();
        let path = fx.root.join("Library/Application Support/anima/clean.lock");
        write(&path, 8);
        age(&path, 13); // LOCK_STALE_HOURS é 12

        let mut out = Vec::new();
        let outcome = run(&options(&fx.root, RunMode::DryRun, 0), &mut out).unwrap();
        assert!(!outcome.did_nothing);
        assert!(String::from_utf8(out).unwrap().contains("dry-run"));
        assert!(!path.exists(), "o lock preso deveria ter sido removido");
    }

    #[test]
    fn fresh_lock_makes_run_refuse_without_deleting() {
        let fx = fixture();
        let path = fx.root.join("Library/Application Support/anima/clean.lock");
        write(&path, 8);
        let mut out = Vec::new();
        let error = run(&options(&fx.root, RunMode::Now, 0), &mut out).unwrap_err();
        assert!(matches!(error, Error::Locked(_)), "{error}");
        assert!(fx.root.join("Library/Caches/velho").exists());
        assert!(path.exists(), "o lock vivo não pode ser removido");
    }

    #[test]
    fn timestamp_and_bytes_are_readable() {
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        assert_eq!(
            timestamp(UNIX_EPOCH + Duration::from_secs(1_735_689_600)),
            "2025-01-01T00:00:00Z"
        );
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn empty_cache_dir_is_not_a_candidate() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();
        let empty = root.join("Library/Caches/vazio");
        fs::create_dir_all(&empty).unwrap();
        age_tree(&empty, 60);

        let scan = scan(&root, &macos_config());
        assert!(
            scan.candidates.is_empty(),
            "cache vazio não deveria ser candidato: {:?}",
            scan.candidates
        );
    }

    #[test]
    fn anima_cache_old_subdir_is_cleaned_but_parent_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();

        write(
            &root.join("Library/Caches/anima/target-velho/chunk.o"),
            4096,
        );
        age_tree(&root.join("Library/Caches/anima/target-velho"), 20);
        write(&root.join("Library/Caches/anima/target-novo/chunk.o"), 1024);
        write(&root.join("Library/Caches/anima/solto.bin"), 512);
        age(&root.join("Library/Caches/anima/solto.bin"), 90);
        age(&root.join("Library/Caches/anima"), 90);

        let scan = scan(&root, &macos_config());
        let found: Vec<&Path> = scan.candidates.iter().map(|c| relative(&root, c)).collect();
        assert_eq!(found, vec![Path::new("Library/Caches/anima/target-velho")]);
        assert!(scan.candidates[0].kind == Kind::AnimaCache);
        assert!(scan
            .ignored
            .iter()
            .any(|i| i.path == root.join("Library/Caches/anima") && i.reason == "lista branca"));

        let mut opts = options(&root, RunMode::Now, 0);
        opts.log = tmp.path().join("clean.log");
        let mut out = Vec::new();
        let outcome = run(&opts, &mut out).unwrap();
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert!(!root.join("Library/Caches/anima/target-velho").exists());
        assert!(root.join("Library/Caches/anima/target-novo").exists());
        assert!(root.join("Library/Caches/anima/solto.bin").exists());
        assert!(root.join("Library/Caches/anima").is_dir());
    }

    #[test]
    fn incremental_profiles_are_cleaned_and_target_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();

        write(
            &root.join("Documents/proj/target/release/incremental/app-1/chunk.o"),
            2048,
        );
        age_tree(&root.join("Documents/proj/target/release/incremental"), 40);
        write(
            &root.join("Documents/proj/target/debug/incremental/recente/chunk.o"),
            256,
        );
        write(&root.join("Documents/proj/target/deps/velho.bin"), 512);

        let scan = scan(&root, &macos_config());
        let found: Vec<&Path> = scan.candidates.iter().map(|c| relative(&root, c)).collect();
        assert_eq!(
            found,
            vec![Path::new("Documents/proj/target/release/incremental")]
        );

        let mut opts = options(&root, RunMode::Now, 0);
        opts.log = tmp.path().join("clean.log");
        let mut out = Vec::new();
        let outcome = run(&opts, &mut out).unwrap();
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert!(!root
            .join("Documents/proj/target/release/incremental")
            .exists());
        assert!(root.join("Documents/proj/target/release").is_dir());
        assert!(root
            .join("Documents/proj/target/debug/incremental/recente/chunk.o")
            .exists());
        assert!(root.join("Documents/proj/target/deps/velho.bin").exists());
    }

    #[test]
    fn dev_scan_finds_junk_respects_ages_and_dry_run_deletes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(&outside.path().join("precioso.txt"), 32);

        write(&root.join("Documents/proj/src/main.rs"), 100);
        write(&root.join("Documents/proj/dist/velho/app.bin"), 8192);
        age_tree(&root.join("Documents/proj/dist"), 12);
        write(&root.join("Documents/outro/dist/novo/app.bin"), 1024);
        write(&root.join("Documents/proj/velho.tmp"), 600);
        age(&root.join("Documents/proj/velho.tmp"), 10);
        write(&root.join("Documents/proj/cache.tmp/parte.bin"), 700);
        age_tree(&root.join("Documents/proj/cache.tmp"), 10);
        write(&root.join("Documents/proj/notas.rs.bk"), 300);
        age(&root.join("Documents/proj/notas.rs.bk"), 10);
        write(&root.join("Documents/proj/recente.tmp"), 200);
        write(&root.join("Documents/proj/.DS_Store"), 100);
        write(&root.join("Documents/proj/src/.DS_Store"), 50);
        write(
            &root.join("Documents/proj/.work/velho-scratch/dados.bin"),
            4096,
        );
        age_tree(&root.join("Documents/proj/.work/velho-scratch"), 10);
        write(
            &root.join("Documents/proj/.work/recente-scratch/dados.bin"),
            2048,
        );
        write(&root.join("Documents/proj/.work/.DS_Store"), 40);
        write(&root.join("Documents/proj/.work/venv/bin/python"), 1024);
        age_tree(&root.join("Documents/proj/.work/venv"), 10);
        write(
            &root.join("Documents/proj/.work/l2/agente-antigo/dados.bin"),
            2048,
        );
        age_tree(&root.join("Documents/proj/.work/l2/agente-antigo"), 10);
        write(&root.join("Developer/app/antigo.orig"), 350);
        age(&root.join("Developer/app/antigo.orig"), 10);

        // Symlinks (inclusive com nome de alvo dev) nunca entram.
        symlink(outside.path(), root.join("Documents/fora")).unwrap();
        symlink(
            outside.path().join("precioso.txt"),
            root.join("Documents/outro/.DS_Store"),
        )
        .unwrap();

        // Sem --dev, nada disso é candidato.
        let base = scan(&root, &macos_config());
        assert!(
            base.candidates.is_empty(),
            "scan base achou lixo dev: {:?}",
            base.candidates
        );

        let dev_config = ScanConfig {
            dev: true,
            ..macos_config()
        };
        let dev = scan(&root, &dev_config);
        let found: Vec<&Path> = dev.candidates.iter().map(|c| relative(&root, c)).collect();
        for expected in [
            "Documents/proj/dist",
            "Documents/proj/velho.tmp",
            "Documents/proj/cache.tmp",
            "Documents/proj/notas.rs.bk",
            "Documents/proj/.DS_Store",
            "Documents/proj/src/.DS_Store",
            "Documents/proj/.work/velho-scratch",
            "Documents/proj/.work/.DS_Store",
            "Developer/app/antigo.orig",
        ] {
            assert!(
                found.contains(&Path::new(expected)),
                "faltou candidato {expected}: {found:?}"
            );
        }
        assert_eq!(found.len(), 9, "{found:?}");
        assert!(!found.contains(&Path::new("Documents/outro/dist/novo")));
        assert!(!found.contains(&Path::new("Documents/proj/recente.tmp")));
        assert!(!found.contains(&Path::new("Documents/proj/.work/recente-scratch")));
        assert!(!found.contains(&Path::new("Documents/proj/src/main.rs")));
        assert!(!found.contains(&Path::new("Documents/proj/.work/venv")));
        assert!(!found.contains(&Path::new("Documents/proj/.work/l2")));
        for protected in ["Documents/proj/.work/venv", "Documents/proj/.work/l2"] {
            assert!(
                dev.ignored
                    .iter()
                    .any(|i| { i.path == root.join(protected) && i.reason.contains("protegido") }),
                "a lista branca deveria poupar {protected}"
            );
        }

        // Dry-run em modo dev lista e não apaga; limiar alto é ignorado.
        let mut dry_opts = options(&root, RunMode::DryRun, 10 * 1024 * 1024 * 1024);
        dry_opts.dev = true;
        dry_opts.log = tmp.path().join("clean.log");
        let mut out = Vec::new();
        let dry = run(&dry_opts, &mut out).unwrap();
        assert!(!dry.did_nothing);
        assert!(dry.deleted.is_empty());
        assert_eq!(dry.scan.candidates.len(), 9);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("escopo: dev"), "{text}");
        assert!(text.contains("nada foi apagado"), "{text}");
        assert!(root.join("Documents/proj/velho.tmp").exists());
        assert!(root.join("Documents/proj/dist/velho/app.bin").exists());
        assert!(root
            .join("Documents/proj/.work/velho-scratch/dados.bin")
            .exists());
        let log = fs::read_to_string(tmp.path().join("clean.log")).unwrap();
        assert!(log.contains("mode=dry-run dev=true"), "{log}");

        // --now com o mesmo limiar alto age mesmo assim (modo dev explícito).
        let mut now_opts = dry_opts.clone();
        now_opts.mode = RunMode::Now;
        now_opts.log = tmp.path().join("clean-now.log");
        let mut out = Vec::new();
        let now = run(&now_opts, &mut out).unwrap();
        assert!(now.failed.is_empty(), "{:?}", now.failed);
        assert_eq!(now.deleted.len(), 9);
        assert!(now.freed_bytes() >= 8192 + 600 + 700 + 300 + 100 + 50 + 4096 + 40 + 350);
        for gone in [
            "Documents/proj/dist",
            "Documents/proj/velho.tmp",
            "Documents/proj/cache.tmp",
            "Documents/proj/notas.rs.bk",
            "Documents/proj/.DS_Store",
            "Documents/proj/src/.DS_Store",
            "Documents/proj/.work/velho-scratch",
            "Documents/proj/.work/.DS_Store",
            "Developer/app/antigo.orig",
        ] {
            assert!(!root.join(gone).exists(), "{gone} ficou para trás");
        }
        assert!(root.join("Documents/proj/src/main.rs").exists());
        assert!(root.join("Documents/outro/dist/novo/app.bin").exists());
        assert!(root.join("Documents/proj/recente.tmp").exists());
        assert!(root
            .join("Documents/proj/.work/recente-scratch/dados.bin")
            .exists());
        assert!(root.join("Documents/proj/.work/venv/bin/python").exists());
        assert!(root
            .join("Documents/proj/.work/l2/agente-antigo/dados.bin")
            .exists());
        assert!(root.join("Documents/proj/.work").is_dir());
        assert!(root.join("Documents/fora").is_symlink());
        assert!(outside.path().join("precioso.txt").exists());
    }

    #[test]
    fn old_git_worktree_is_removed_only_when_clean() {
        assert!(Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success()));
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(root.join("Documents/proj/.work")).unwrap();
        let repo = root.join("Documents/proj/repo");
        fs::create_dir_all(&repo).unwrap();
        let git = |dir: &Path, args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(dir)
                .args([
                    "-c",
                    "user.name=teste",
                    "-c",
                    "user.email=teste@example.invalid",
                    "-c",
                    "init.defaultBranch=main",
                ])
                .args(args)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .unwrap()
        };
        assert!(git(&repo, &["init", "-q"]).status.success());
        write(&repo.join("a.txt"), 10);
        assert!(git(&repo, &["add", "a.txt"]).status.success());
        assert!(git(&repo, &["commit", "-qm", "init"]).status.success());

        let clean = root.join("Documents/proj/.work/limpo");
        let dirty = root.join("Documents/proj/.work/sujo");
        let clean_s = clean.to_str().unwrap().to_string();
        let dirty_s = dirty.to_str().unwrap().to_string();
        assert!(
            git(&repo, &["worktree", "add", "-q", &clean_s, "-b", "limpo"])
                .status
                .success()
        );
        assert!(
            git(&repo, &["worktree", "add", "-q", &dirty_s, "-b", "sujo"])
                .status
                .success()
        );
        write(&dirty.join("a.txt"), 20);
        write(&dirty.join("novo.txt"), 5);
        age_tree(&clean, 10);
        age_tree(&dirty, 10);

        let dev_config = ScanConfig {
            dev: true,
            ..macos_config()
        };
        let scan = scan(&root, &dev_config);
        let found: Vec<&Path> = scan.candidates.iter().map(|c| relative(&root, c)).collect();
        assert_eq!(found, vec![Path::new("Documents/proj/.work/limpo")]);
        assert!(scan
            .ignored
            .iter()
            .any(|i| i.path.ends_with(".work/sujo") && i.reason.contains("alterações")));

        let mut opts = options(&root, RunMode::Now, 0);
        opts.dev = true;
        opts.log = tmp.path().join("clean.log");
        let mut out = Vec::new();
        let outcome = run(&opts, &mut out).unwrap();
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert!(outcome
            .deleted
            .iter()
            .any(|c| c.path.ends_with(".work/limpo")));
        assert!(!clean.exists());
        assert!(dirty.exists());
        assert!(dirty.join("novo.txt").exists());
        assert!(repo.join("a.txt").exists());
        let list = git(&repo, &["worktree", "list", "--porcelain"]);
        let text = String::from_utf8_lossy(&list.stdout);
        assert!(!text.contains("limpo"), "{text}");
        assert!(text.contains("sujo"), "{text}");
    }

    #[test]
    fn work_age_days_is_configurable() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();
        write(&root.join("Documents/proj/.work/meio/dados.bin"), 1024);
        age_tree(&root.join("Documents/proj/.work/meio"), 6);

        let strict = scan(
            &root,
            &ScanConfig {
                dev: true,
                work_age_days: 10,
                ..macos_config()
            },
        );
        assert!(strict.candidates.is_empty());
        let loose = scan(
            &root,
            &ScanConfig {
                dev: true,
                work_age_days: 3,
                ..macos_config()
            },
        );
        assert_eq!(loose.candidates.len(), 1);
        assert_eq!(loose.candidates[0].kind, Kind::Work);
    }

    #[test]
    fn targets_scan_finds_only_cargo_targets() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();

        // Cargo com CACHEDIR.TAG no topo.
        write(&root.join("Documents/proj-a/target/debug/app.o"), 4096);
        write_text(
            &root.join("Documents/proj-a/target/CACHEDIR.TAG"),
            CARGO_TAG,
        );
        // Cargo só com .rustc_info.json em Developer.
        write(&root.join("Developer/app-b/target/release/app"), 2048);
        write_text(&root.join("Developer/app-b/target/.rustc_info.json"), "{}");
        // Cargo detectado por subdiretório debug com CACHEDIR.TAG.
        write(&root.join("Documents/proj-c/target/debug/app.o"), 1024);
        write_text(
            &root.join("Documents/proj-c/target/debug/CACHEDIR.TAG"),
            CARGO_TAG,
        );
        // target que NÃO é Cargo (dados) — ignorado.
        write(&root.join("Documents/dados/target/relatorio.csv"), 512);
        // CACHEDIR.TAG de outra ferramenta (sem "cargo") — ignorado.
        write(&root.join("Documents/outro/target/coisa.bin"), 256);
        write_text(
            &root.join("Documents/outro/target/CACHEDIR.TAG"),
            "Signature: x\n# not a rust cache\n",
        );
        // Dotdir e node_modules não são varridos.
        write(
            &root.join("Documents/.escondido/proj/target/debug/app.o"),
            64,
        );
        write_text(
            &root.join("Documents/.escondido/proj/target/CACHEDIR.TAG"),
            CARGO_TAG,
        );
        write(
            &root.join("Documents/node_modules/pkg/target/debug/app.o"),
            64,
        );
        write_text(
            &root.join("Documents/node_modules/pkg/target/CACHEDIR.TAG"),
            CARGO_TAG,
        );
        // Todos já passaram da quietude mínima (inclusive os que devem ser
        // ignorados por não serem Cargo ou estarem em pasta pulada).
        for target in [
            "Documents/proj-a/target",
            "Developer/app-b/target",
            "Documents/proj-c/target",
            "Documents/dados/target",
            "Documents/outro/target",
            "Documents/.escondido/proj/target",
            "Documents/node_modules/pkg/target",
        ] {
            age_tree(&root.join(target), 1);
        }

        // Sem --targets nada disso é candidato.
        let base = scan(&root, &macos_config());
        assert!(
            base.candidates.is_empty(),
            "scan base achou targets: {:?}",
            base.candidates
        );

        let config = ScanConfig {
            targets: true,
            ..macos_config()
        };
        let scan = scan(&root, &config);
        let mut found: Vec<&Path> = scan.candidates.iter().map(|c| relative(&root, c)).collect();
        found.sort();
        assert_eq!(
            found,
            vec![
                Path::new("Developer/app-b/target"),
                Path::new("Documents/proj-a/target"),
                Path::new("Documents/proj-c/target"),
            ]
        );
        for c in &scan.candidates {
            assert_eq!(c.kind, Kind::Target);
            assert_eq!(c.kind.label(), "target do cargo");
            assert_eq!(c.target, Target::Dir);
        }
    }

    #[test]
    fn targets_dry_run_lists_and_deletes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();
        write(&root.join("Documents/proj/src/main.rs"), 100);
        write(&root.join("Documents/proj/target/debug/app.o"), 4096);
        write_text(&root.join("Documents/proj/target/CACHEDIR.TAG"), CARGO_TAG);
        age_tree(&root.join("Documents/proj/target"), 1);

        let mut opts = options(&root, RunMode::DryRun, 10 * 1024 * 1024 * 1024);
        opts.targets = true;
        opts.force_build_active = Some(false);
        opts.log = tmp.path().join("clean-targets.log");
        let mut out = Vec::new();
        let outcome = run(&opts, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();

        assert!(!outcome.did_nothing);
        assert!(outcome.deleted.is_empty());
        assert_eq!(outcome.scan.candidates.len(), 1);
        assert_eq!(outcome.scan.candidates[0].kind, Kind::Target);
        assert!(text.contains("escopo: targets"), "{text}");
        assert!(text.contains("target do cargo"), "{text}");
        assert!(text.contains("nada foi apagado"), "{text}");
        assert!(root.join("Documents/proj/target/debug/app.o").exists());

        let log = fs::read_to_string(&opts.log).unwrap();
        assert!(log.contains("mode=dry-run dev=false targets=true"), "{log}");
        assert!(log.contains("skip"), "{log}");
        assert!(!log.contains(" remove "), "{log}");
    }

    #[test]
    fn targets_now_deletes_cargo_target_and_keeps_non_cargo() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(&outside.path().join("precioso.txt"), 32);

        write(&root.join("Documents/proj/src/main.rs"), 100);
        write(&root.join("Documents/proj/target/debug/app.o"), 4096);
        write_text(&root.join("Documents/proj/target/CACHEDIR.TAG"), CARGO_TAG);
        symlink(
            outside.path().join("precioso.txt"),
            root.join("Documents/proj/target/link-externo"),
        )
        .unwrap();
        age_tree(&root.join("Documents/proj/target"), 1);

        // target de dados (não Cargo), também antigo: nunca é tocado.
        write(&root.join("Documents/dados/target/relatorio.csv"), 512);
        age_tree(&root.join("Documents/dados/target"), 1);

        // Limiar alto é ignorado no modo targets.
        let mut opts = options(&root, RunMode::Now, 10 * 1024 * 1024 * 1024);
        opts.targets = true;
        opts.force_build_active = Some(false);
        opts.log = tmp.path().join("clean-targets.log");
        let mut out = Vec::new();
        let outcome = run(&opts, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();

        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(outcome.deleted.len(), 1);
        assert_eq!(outcome.deleted[0].kind, Kind::Target);
        assert!(!root.join("Documents/proj/target").exists());
        assert!(root.join("Documents/proj/src/main.rs").exists());
        assert!(root.join("Documents/dados/target/relatorio.csv").exists());
        assert!(outside.path().join("precioso.txt").exists());
        assert!(text.contains("apagados: 1 itens"), "{text}");

        let log = fs::read_to_string(&opts.log).unwrap();
        assert!(log.contains("mode=now dev=false targets=true"), "{log}");
        assert!(log.contains(" remove "), "{log}");
        assert!(log.contains("target do cargo"), "{log}");
    }

    #[test]
    fn targets_defer_when_build_is_active() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();
        write(&root.join("Documents/proj/target/debug/app.o"), 4096);
        write_text(&root.join("Documents/proj/target/CACHEDIR.TAG"), CARGO_TAG);
        age_tree(&root.join("Documents/proj/target"), 1);

        let mut opts = options(&root, RunMode::Now, 0);
        opts.targets = true;
        opts.force_build_active = Some(true);
        opts.log = tmp.path().join("clean-targets.log");
        let mut out = Vec::new();
        let outcome = run(&opts, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();

        assert!(outcome.did_nothing);
        assert!(outcome.deleted.is_empty());
        assert!(outcome.scan.candidates.is_empty());
        assert!(text.contains("build em andamento; adiado"), "{text}");
        assert!(root.join("Documents/proj/target/debug/app.o").exists());

        let log = fs::read_to_string(&opts.log).unwrap();
        assert!(log.contains("build em andamento; adiado"), "{log}");
        assert!(log.contains("deleted=0"), "{log}");
        assert!(!log.contains(" remove "), "{log}");
    }

    #[test]
    fn build_process_matching_uses_exact_executable_names() {
        assert!(comm_is_build_process("/Users/omena/.cargo/bin/cargo"));
        assert!(comm_is_build_process(
            "/Users/omena/.rustup/toolchains/stable/bin/rustc"
        ));
        assert!(comm_is_build_process("clippy-driver"));
        assert!(comm_is_build_process("/usr/local/bin/rust-analyzer"));
        assert!(!comm_is_build_process("/usr/bin/grep"));
        assert!(!comm_is_build_process("cargo-watch"));
        assert!(!comm_is_build_process("my-cargo"));
        assert!(!comm_is_build_process(""));
    }

    #[test]
    fn targets_hold_file_defers_and_deletes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();
        write(&root.join("Documents/proj/target/debug/app.o"), 4096);
        write_text(&root.join("Documents/proj/target/CACHEDIR.TAG"), CARGO_TAG);
        age_tree(&root.join("Documents/proj/target"), 1);

        let hold = root.join(TARGETS_HOLD_REL);
        write(&hold, 0);

        let mut opts = options(&root, RunMode::Now, 0);
        opts.targets = true;
        opts.force_build_active = Some(false);
        opts.log = tmp.path().join("clean-targets.log");
        let mut out = Vec::new();
        let outcome = run(&opts, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();

        assert!(outcome.did_nothing);
        assert!(outcome.deleted.is_empty());
        assert!(outcome.scan.candidates.is_empty());
        assert!(text.contains("pausa manual ativa"), "{text}");
        assert!(root.join("Documents/proj/target/debug/app.o").exists());
        assert!(hold.exists(), "o hold não pode ser removido");

        let log = fs::read_to_string(&opts.log).unwrap();
        assert!(log.contains("pausa manual ativa"), "{log}");
        assert!(log.contains("deleted=0"), "{log}");
        assert!(!log.contains(" remove "), "{log}");
    }

    #[test]
    fn targets_recent_target_is_not_a_candidate_until_quiet() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(&root).unwrap();
        write(&root.join("Documents/proj/target/debug/app.o"), 1024);
        write_text(&root.join("Documents/proj/target/CACHEDIR.TAG"), CARGO_TAG);

        // Atividade há 60 s: menos que a quietude padrão (120 s).
        age_tree_secs(&root.join("Documents/proj/target"), 60);
        let config = ScanConfig {
            targets: true,
            ..macos_config()
        };
        let fresh = scan(&root, &config);
        assert!(
            fresh.candidates.is_empty(),
            "target recente virou candidato: {:?}",
            fresh.candidates
        );

        // Quietude configurável menor (30 s) torna o mesmo target candidato.
        let loose = scan(
            &root,
            &ScanConfig {
                targets: true,
                target_quiet_secs: 30,
                ..macos_config()
            },
        );
        assert_eq!(loose.candidates.len(), 1);
        assert_eq!(loose.candidates[0].kind, Kind::Target);

        // Envelhecido além de TARGET_QUIET_SECS vira candidato no padrão.
        age_tree_secs(&root.join("Documents/proj/target"), TARGET_QUIET_SECS + 60);
        let old = scan(&root, &config);
        assert_eq!(old.candidates.len(), 1);
        assert_eq!(old.candidates[0].kind, Kind::Target);
    }

    #[test]
    fn targets_symlinks_and_outside_root_are_never_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        fs::create_dir_all(root.join("Documents")).unwrap();
        let outside = tempfile::tempdir().unwrap();

        // Target Cargo fora da raiz.
        write(&outside.path().join("proj/target/debug/app.o"), 4096);
        write_text(&outside.path().join("proj/target/CACHEDIR.TAG"), CARGO_TAG);
        age_tree(&outside.path().join("proj"), 1);

        // Projeto inteiro por symlink, target direto por symlink e target de
        // um projeto local apontando para fora.
        symlink(
            outside.path().join("proj"),
            root.join("Documents/link-proj"),
        )
        .unwrap();
        symlink(
            outside.path().join("proj/target"),
            root.join("Documents/target"),
        )
        .unwrap();
        write(&root.join("Documents/local/src/main.rs"), 64);
        symlink(
            outside.path().join("proj/target"),
            root.join("Documents/local/target"),
        )
        .unwrap();

        let config = ScanConfig {
            targets: true,
            ..macos_config()
        };
        let scan = scan(&root, &config);
        assert!(
            scan.candidates.is_empty(),
            "symlink virou candidato: {:?}",
            scan.candidates
        );

        let mut opts = options(&root, RunMode::Now, 0);
        opts.targets = true;
        opts.force_build_active = Some(false);
        opts.log = tmp.path().join("clean-targets.log");
        let mut out = Vec::new();
        let outcome = run(&opts, &mut out).unwrap();
        assert!(outcome.deleted.is_empty());
        assert!(outcome.failed.is_empty());

        assert!(outside.path().join("proj/target/debug/app.o").exists());
        assert!(outside.path().join("proj/target/CACHEDIR.TAG").exists());
        assert!(root.join("Documents/link-proj").is_symlink());
        assert!(root.join("Documents/target").is_symlink());
        assert!(root.join("Documents/local/target").is_symlink());
        assert!(root.join("Documents/local/src/main.rs").exists());
    }

    #[test]
    fn linux_layout_uses_xdg_and_skips_macos_only_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("home");
        // Cache XDG antigo vira candidato; Library/ do macOS é ignorada.
        write(&root.join(".cache/velho/dados.bin"), 2048);
        age_tree(&root.join(".cache/velho"), 40);
        write(&root.join("Library/Caches/velho/dados.bin"), 2048);
        age_tree(&root.join("Library/Caches/velho"), 40);
        write(
            &root.join("Library/Developer/Xcode/DerivedData/app/x.o"),
            2048,
        );
        age_tree(&root.join("Library/Developer/Xcode/DerivedData/app"), 40);
        // Log antigo da própria suíte; estado de outro app fica.
        write(&root.join(".local/state/anima/antigo.log"), 1024);
        age(&root.join(".local/state/anima/antigo.log"), 40);
        write(&root.join(".local/state/outro-app/antigo.log"), 1024);
        age(&root.join(".local/state/outro-app/antigo.log"), 40);
        // Target em ~/Projects (base só do Linux).
        write(&root.join("Projects/proj/target/debug/app.o"), 1024);
        write_text(&root.join("Projects/proj/target/CACHEDIR.TAG"), CARGO_TAG);
        age_tree(&root.join("Projects/proj/target"), 1);

        let config = ScanConfig {
            targets: true,
            platform: Platform::Linux,
            ..macos_config()
        };
        let scan = scan(&root, &config);
        let mut found: Vec<&Path> = scan.candidates.iter().map(|c| relative(&root, c)).collect();
        found.sort();
        assert_eq!(
            found,
            vec![
                Path::new(".cache/velho"),
                Path::new(".local/state/anima/antigo.log"),
                Path::new("Projects/proj/target"),
            ]
        );
        assert_eq!(
            default_log_path(&root, Platform::Linux),
            root.join(".local/state/anima/anima-clean.log")
        );
        assert_eq!(
            targets_hold_path(&root, Platform::Linux),
            root.join(".config/anima/clean-targets.hold")
        );
    }
}
