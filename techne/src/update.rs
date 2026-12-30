//! Atualização da suíte quando este Techne está dentro do `anima.app` (ou do
//! prefixo Linux): usa `anima_core::update`, o mesmo motor do lançador, que
//! instala anima, ateliet e techne juntos pelo pacote assinado (ou compila os
//! três no fallback por código). Só builds standalone, fora da suíte, ainda
//! fazem o self-update antigo a partir do checkout git.
//!
//! Checked every half hour; with automatic updates on (the default), the new
//! build is made in the background and starts with the app, or right away on
//! a restart.

use anima_core::{signed, update as core_update};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BUILT_COMMIT: &str = env!("ATELIET_GIT_COMMIT");
const SOURCE_DIR: &str = env!("ATELIET_SOURCE_DIR");
const FEATURES: &str = env!("ATELIET_FEATURES");
const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);

fn candidate_starts() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("ANIMA_SUITE") {
        if !p.is_empty() {
            candidates.push(PathBuf::from(p));
        }
    }
    if let Ok(p) = std::env::var("ATELIET_SOURCE") {
        if !p.is_empty() {
            candidates.push(PathBuf::from(p));
        }
    }
    if let Some(p) = saved_source() {
        candidates.push(p);
    }
    candidates.push(PathBuf::from(SOURCE_DIR));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            for a in parent.ancestors().take(10) {
                candidates.push(a.to_path_buf());
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for a in cwd.ancestors().take(10) {
            candidates.push(a.to_path_buf());
        }
    }
    candidates
}

fn suite_root_here() -> Option<PathBuf> {
    candidate_starts()
        .into_iter()
        .find_map(|p| core_update::suite_root(&p).map(|s| s.root))
}

fn bin_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// `true` quando o executável está ao lado de `anima` e `ateliet`/`techne`
/// (o `anima.app/Contents/MacOS` ou o `~/.local/bin` do bundle).
fn suite_bundle_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    for name in core_update::SUITE_BINS {
        if !dir.join(bin_name(name)).is_file() {
            return None;
        }
    }
    Some(dir.to_path_buf())
}

fn suite_mode() -> bool {
    suite_bundle_dir().is_some() || suite_root_here().is_some()
}

/// Traduz a linha `$ comando` do motor de atualização no passo curto da UI.
fn suite_step(line: &str) -> Option<String> {
    let line = line.strip_prefix("$ ")?;
    let cmd = line.split("  ·  ").next().unwrap_or(line);
    let step = if cmd.starts_with("curl ") {
        "Baixando o pacote da suíte".to_string()
    } else if cmd.starts_with("ditto ")
        || cmd.starts_with("tar ")
        || cmd.starts_with("unzip ")
    {
        "Extraindo o pacote da suíte".to_string()
    } else if cmd.contains("install.sh") || cmd.contains("instalar ") {
        "Instalando anima, ateliet e techne".to_string()
    } else if cmd.starts_with("git ") {
        "Baixando as mudanças".to_string()
    } else if cmd.starts_with("cargo build") {
        "Compilando a suíte (anima, ateliet e techne)".to_string()
    } else if cmd.contains("bundle-") {
        "Empacotando a suíte".to_string()
    } else {
        format!("Executando: {}", cmd.chars().take(60).collect::<String>())
    };
    Some(step)
}

fn check_suite_status() -> Result<Status, String> {
    let dir = signed::manifest_dir();
    // Lê o anima.version do bundle instalado (ou o fallback de desenvolvimento)
    // para comparar com o manifesto assinado do feed.
    let current = anima_core::version().to_string();
    let key = core_update::default_update_key();
    if std::env::var("ANIMA_UPDATE_OFFLINE").as_deref() != Ok("1") {
        let _ = core_update::sync_remote_manifest(&dir, &key, &signed::SshKeygenVerifier);
    }
    if !dir.join(signed::MANIFEST_FILE).is_file() {
        return Ok(Status {
            available: false,
            behind: 0,
            current: current.clone(),
            latest: current,
            upstream: "anima · sem manifesto assinado".into(),
            commits: Vec::new(),
        });
    }
    let check =
        core_update::check_signed_update(&dir, &key, &signed::SshKeygenVerifier, &current)?;
    let mut commits: Vec<String> = Vec::new();
    if let Some(notes) = &check.notes {
        for line in notes.lines().map(str::trim).filter(|l| !l.is_empty()).take(30) {
            commits.push(line.to_string());
        }
    }
    Ok(Status {
        available: check.available,
        behind: if check.available { 1 } else { 0 },
        current: check.current,
        latest: check.latest,
        upstream: format!(
            "anima · {} · {}",
            check.source,
            check.artifact.as_deref().unwrap_or("suíte")
        ),
        commits,
    })
}

/// Aplica a atualização da suíte inteira: pacote assinado (rápido, sem
/// compilar) quando o manifesto tem artefato; senão `plan(root)` dos três.
fn apply_suite(tx: &Sender<Msg>) -> Result<Cleaned, String> {
    let _ = tx.send(Msg::Step("Conferindo atualização assinada".into()));
    let dir = signed::manifest_dir();
    let key = core_update::default_update_key();
    if std::env::var("ANIMA_UPDATE_OFFLINE").as_deref() != Ok("1") {
        match core_update::sync_remote_manifest(&dir, &key, &signed::SshKeygenVerifier) {
            Ok(Some(v)) => {
                let _ = tx.send(Msg::Log(format!("manifesto remoto verificado · versão {v}")));
            }
            Ok(None) => {}
            Err(e) => {
                let _ = tx.send(Msg::Log(format!(
                    "aviso: {e} (seguindo com o manifesto local, se houver)"
                )));
            }
        }
    }
    let root = suite_root_here();
    let prepared = core_update::prepare_suite_update(root.as_deref(), &signed::SshKeygenVerifier)?;
    let version = prepared.update.manifest.version.clone();
    let metodo = match &prepared.method {
        core_update::UpdateMethod::Artifact(install) => format!(
            "artefato assinado · anima, ateliet e techne · destino {}",
            install.target.display()
        ),
        core_update::UpdateMethod::Source(steps) => format!(
            "código-fonte · {} passos · anima, ateliet e techne · bundle --skip-build",
            steps.len()
        ),
    };
    let _ = tx.send(Msg::Log(format!("atualização {version} · {metodo}")));
    let report = core_update::execute(&prepared, |line| {
        if let Some(step) = suite_step(line) {
            let _ = tx.send(Msg::Step(step));
        }
        let _ = tx.send(Msg::Log(line.to_string()));
    });
    if report.ok {
        let _ = tx.send(Msg::Step(
            "Suíte atualizada (anima, ateliet e techne)".into(),
        ));
        Ok(Cleaned::default())
    } else {
        Err(report
            .error
            .unwrap_or_else(|| "a atualização da suíte falhou".into()))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub available: bool,
    #[allow(dead_code)]
    pub behind: u32,
    pub current: String,
    pub latest: String,
    pub upstream: String,
    pub commits: Vec<String>,
}

/// What a pass over the build cache removed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cleaned {
    pub bytes: u64,
    pub sessions: usize,
    pub configs: usize,
}

impl Cleaned {
    pub fn is_empty(&self) -> bool {
        self.bytes == 0 && self.sessions == 0 && self.configs == 0
    }
}

/// A size as the update notice shows it (decimal comma, powers of 1024).
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        return format!("{bytes} B");
    }
    format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Idle,
    Checking,
    Building,
    /// Built: the new version starts with the app.
    Ready,
    Failed,
}

enum Msg {
    Checked(Result<Status, String>),
    Step(String),
    Log(String),
    Done(Result<Cleaned, String>),
}

pub struct Updater {
    pub status: Option<Status>,
    pub error: Option<String>,
    pub state: State,
    pub step: String,
    pub log: Vec<String>,
    pub auto: bool,
    pub open: bool,
    last_check: Option<Instant>,
    /// The commit a background build was tried for (not tried again).
    tried: String,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub notice: Option<String>,
    /// What the last finished update removed from the build cache.
    pub cleaned: Cleaned,
    /// Quando rodando dentro da suíte, atualiza Anima, Ateliet e Techne
    /// juntos pelo motor de `anima_core::update`. `false` = build standalone.
    suite: bool,
}

fn saved_source() -> Option<PathBuf> {
    crate::config::load_app_config()["sourceDir"].as_str().filter(|s| !s.is_empty()).map(PathBuf::from)
}

fn save_source(dir: &Path) {
    let mut cfg = crate::config::load_app_config();
    cfg["sourceDir"] = serde_json::json!(dir.to_string_lossy());
    let file = crate::config::app_config_path();
    if let Some(d) = file.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(file, serde_json::to_string_pretty(&cfg).unwrap_or_default());
}

/// Where the git checkout is, in order: `ATELIET_SOURCE`, the folder the
/// person chose in Atualizações, the folder this binary was built from, and
/// the folder of the running executable (a binary in `target/` still finds
/// its repository this way if the checkout moved). The first one that holds
/// a `.git` wins, and is remembered for the next start.
fn source_dir() -> Result<PathBuf, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("ATELIET_SOURCE") {
        candidates.push(PathBuf::from(p));
    }
    if let Some(p) = saved_source() {
        candidates.push(p);
    }
    candidates.push(PathBuf::from(SOURCE_DIR));
    let push_ancestors = |from: PathBuf, candidates: &mut Vec<PathBuf>| {
        for a in from.ancestors().take(8) {
            candidates.push(a.to_path_buf());
        }
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            push_ancestors(parent.to_path_buf(), &mut candidates);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        push_ancestors(cwd, &mut candidates);
    }
    for dir in candidates {
        let Some(root) = dir.ancestors().find(|a| a.join(".git").exists()) else {
            continue;
        };
        let package = match std::path::Path::new(SOURCE_DIR).file_name() {
            Some(name) if root.join(name).join("Cargo.toml").is_file() => root.join(name),
            _ if root.join("Cargo.toml").is_file() => root.to_path_buf(),
            _ => continue,
        };
        let dir = dunce::canonicalize(&package).unwrap_or(package);
        if saved_source().as_ref() != Some(&dir) {
            save_source(&dir);
        }
        return Ok(dir);
    }
    Err(format!(
        "Não achei o checkout git do Techne (o desta versão era {}). Escolha a pasta do repositório em Atualizações → Escolher pasta… (ou defina ATELIET_SOURCE).",
        SOURCE_DIR
    ))
}

/// Remembers a folder chosen by hand and checks it at once.
pub fn set_source(dir: PathBuf) -> Result<PathBuf, String> {
    if !dir.join(".git").exists() && core_update::suite_root(&dir).is_none() {
        return Err(format!(
            "{} não é um checkout git do Techne nem da suíte anima.",
            dir.display()
        ));
    }
    let dir = dunce::canonicalize(&dir).unwrap_or(dir);
    save_source(&dir);
    Ok(dir)
}

fn command(dir: &Path, prog: &str, args: &[&str]) -> Command {
    // Background compilation must yield to writing and video playback. Linux
    // and macOS have `nice`; Windows has no equivalent on the command line.
    #[cfg(unix)]
    let mut c = if prog == "cargo" {
        let mut c = Command::new("nice"); c.args(["-n", "10", prog]); c
    } else { Command::new(prog) };
    #[cfg(windows)]
    let mut c = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(prog);
        // git and cargo must not flash a console window over the app.
        c.creation_flags(0x0800_0000);
        c
    };
    #[cfg(not(any(unix, windows)))]
    let mut c = Command::new(prog);
    // no terminal to answer a prompt: fail instead of waiting for a password
    c.args(args).current_dir(dir).env("GIT_TERMINAL_PROMPT", "0").env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes").env("NO_COLOR", "1").env("CARGO_TERM_COLOR", "never").stdin(Stdio::null());
    // A desktop launch does not inherit the shell's PATH: `~/.cargo/bin` and
    // the usual Git locations have to be added by hand on every system.
    if let Some(home) = dirs::home_dir() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut parts: Vec<PathBuf> = std::env::split_paths(&path).collect();
        parts.push(home.join(".cargo").join("bin"));
        #[cfg(target_os = "macos")]
        parts.extend(["/opt/homebrew/bin", "/usr/local/bin"].iter().map(PathBuf::from));
        #[cfg(target_os = "linux")]
        parts.extend(["/usr/local/bin", "/usr/bin"].iter().map(PathBuf::from));
        #[cfg(windows)]
        {
            parts.push(PathBuf::from(r"C:\Program Files\Git\cmd"));
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                parts.push(PathBuf::from(local).join("Programs").join("Git").join("cmd"));
            }
        }
        if let Ok(p) = std::env::join_paths(parts) {
            c.env("PATH", p);
        }
    }
    c
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = command(dir, "git", args).output().map_err(|e| format!("git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn check_in(dir: &Path, built: &str) -> Result<Status, String> {
    git(dir, &["fetch", "--quiet"])?;
    let upstream = git(dir, &["rev-parse", "--abbrev-ref", "@{u}"]).map_err(|_| "O ramo do checkout não tem de onde atualizar (upstream)".to_string())?;
    let latest = git(dir, &["rev-parse", "@{u}"])?;
    let known = !built.is_empty() && git(dir, &["cat-file", "-e", &format!("{built}^{{commit}}")]).is_ok();
    let current = if known { built.to_string() } else { git(dir, &["rev-parse", "HEAD"])? };
    let range = format!("{current}..{latest}");
    let behind: u32 = git(dir, &["rev-list", "--count", &range])?.parse().unwrap_or(0);
    let commits = if behind > 0 { git(dir, &["log", "--format=%h %s", "-n", "30", &range])?.lines().map(String::from).collect() } else { Vec::new() };
    Ok(Status { available: behind > 0, behind, current, latest, upstream, commits })
}

/// A line as a terminal would show it: escapes removed, the last redraw only.
fn plain(line: &str) -> String {
    let line = line.rsplit('\r').find(|s| !s.is_empty()).unwrap_or("");
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        if chars.next() == Some('[') {
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
    }
    out
}

fn run(tx: &Sender<Msg>, dir: &Path, step: &str, prog: &str, args: &[&str]) -> Result<(), String> {
    let _ = tx.send(Msg::Step(step.into()));
    let mut child = command(dir, prog, args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("{step}: {prog}: {e}"))?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let t2 = tx.clone();
    let out = std::thread::spawn(move || {
        for l in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = t2.send(Msg::Log(plain(&l)));
        }
    });
    let mut tail: Vec<String> = Vec::new();
    for l in BufReader::new(stderr).lines().map_while(Result::ok) {
        let l = plain(&l);
        let _ = tx.send(Msg::Log(l.clone()));
        tail.push(l);
        if tail.len() > 12 {
            tail.remove(0);
        }
    }
    let _ = out.join();
    if child.wait().map_err(|e| e.to_string())?.success() {
        Ok(())
    } else {
        Err(format!("{step} falhou:\n{}", tail.join("\n")))
    }
}

/// Size of a file or directory tree; symlinks are not followed.
fn disk_usage(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    fs::read_dir(path).map(|entries| entries.flatten().map(|entry| disk_usage(&entry.path())).sum()).unwrap_or(0)
}

fn modified(path: &Path) -> SystemTime {
    fs::metadata(path).and_then(|meta| meta.modified()).unwrap_or(UNIX_EPOCH)
}

/// Removes the incremental-compilation sessions Cargo leaves behind. Cargo
/// starts a new session on every build and never deletes the old ones; with
/// `incremental = true` in the release profile, each update adds a few hundred
/// MB to `target/`. Deleting a session only makes Cargo rebuild that crate
/// from scratch next time, so it is always safe.
///
/// `since` is when this update's build started: sessions written after it
/// belong to the build that just finished and are kept. In an installed app
/// everything older goes, including configurations from old feature sets. In
/// a checkout (someone developing) only the newest session of each
/// configuration is kept, so switching feature sets does not throw away the
/// cache of the configuration still in use.
fn prune_incremental(target: &Path, profile: &str, since: SystemTime, installed: bool) -> Cleaned {
    let root = target.join(profile).join("incremental");
    let Ok(entries) = fs::read_dir(&root) else { return Cleaned::default() };
    let cutoff = since.checked_sub(Duration::from_millis(250)).unwrap_or(since);
    let mut configs: Vec<Vec<(SystemTime, PathBuf)>> = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let Ok(sessions) = fs::read_dir(entry.path()) else { continue };
        let mut found: Vec<(SystemTime, PathBuf)> = sessions
            .flatten()
            .filter(|session| session.file_name().to_string_lossy().starts_with("s-") && session.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|session| (modified(&session.path()), session.path()))
            .collect();
        if !found.is_empty() {
            found.sort_by(|a, b| b.0.cmp(&a.0));
            configs.push(found);
        }
    }
    // A build that changed nothing (only docs, for example) writes no session;
    // do not wipe a cache that nothing replaced.
    if installed && !configs.iter().flatten().any(|(when, _)| *when >= cutoff) {
        return Cleaned::default();
    }
    let mut cleaned = Cleaned::default();
    for sessions in configs {
        let keep = if installed { sessions.iter().filter(|(when, _)| *when >= cutoff).count() } else { 1 };
        for (_, session) in sessions.iter().skip(keep) {
            cleaned.bytes += disk_usage(session);
            if fs::remove_dir_all(session).is_ok() {
                cleaned.sessions += 1;
            }
        }
        let config = sessions[0].1.parent().map(Path::to_path_buf);
        if let Some(config) = config {
            if fs::read_dir(&config).is_ok_and(|mut dir| dir.next().is_none()) && fs::remove_dir(&config).is_ok() {
                cleaned.configs += 1;
            }
        }
    }
    cleaned
}

/// A hidden sibling of `exe` keeping its extension (Windows needs the `.exe`).
fn sibling(exe: &Path, stem: &str) -> PathBuf {
    let ext = exe.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    exe.with_file_name(format!("{stem}{ext}"))
}

#[cfg(windows)]
fn swap_script(exe: &Path) -> PathBuf {
    exe.with_file_name(".ateliet-swap.cmd")
}

/// Removes half-finished swaps left next to the executable by an old update.
fn remove_stale_install(exe: &Path) {
    // A pending script owns these files until it runs.
    #[cfg(windows)]
    if swap_script(exe).exists() {
        return;
    }
    for stem in [".ateliet-update", ".ateliet-old"] {
        for stale in [sibling(exe, stem), exe.with_file_name(stem)] {
            if stale != exe {
                let _ = fs::remove_file(stale);
            }
        }
    }
    #[cfg(windows)]
    let _ = fs::remove_file(exe.with_file_name(".ateliet-restart"));
}

/// Windows locks the image of a running `.exe`. Renaming it almost always
/// works (and is what [`install`] tries first); when it does not, this leaves
/// a detached script that waits for the process to end, swaps the file and,
/// if the person asked to restart, starts the new build.
#[cfg(windows)]
fn schedule_swap(staged: &Path, exe: &Path) -> Result<(), String> {
    use std::fmt::Write as _;
    let script = swap_script(exe);
    let pid = std::process::id();
    let flag = exe.with_file_name(".ateliet-restart");
    // cmd would expand `%VAR%` inside paths; doubling protects that.
    let q = |p: &Path| p.display().to_string().replace('%', "%%");
    // The restart keeps the vault/file the person opened. Quotes inside an
    // argument cannot be represented safely in a .cmd line, so drop them.
    let args: Vec<String> = std::env::args().skip(1).map(|a| format!("\"{}\"", a.replace('%', "%%").replace('"', ""))).collect();
    let start = format!("start \"\" \"{}\"{}", q(exe), if args.is_empty() { String::new() } else { format!(" {}", args.join(" ")) });
    let mut text = String::new();
    writeln!(text, "@echo off").unwrap();
    // User folders may contain accents; the file is written as UTF-8.
    writeln!(text, "chcp 65001 >NUL").unwrap();
    writeln!(text, "setlocal").unwrap();
    writeln!(text, ":wait").unwrap();
    writeln!(text, "set \"RUNNING=\"").unwrap();
    // The second column of tasklist is the PID; comparing the whole line
    // could match a number in the memory column by accident.
    writeln!(text, "for /f \"tokens=2\" %%p in ('tasklist /FI \"PID eq {pid}\" /NH 2^>NUL') do if \"%%p\"==\"{pid}\" set \"RUNNING=1\"").unwrap();
    writeln!(text, "if defined RUNNING (").unwrap();
    writeln!(text, "  ping -n 2 127.0.0.1 >NUL").unwrap();
    writeln!(text, "  goto wait").unwrap();
    writeln!(text, ")").unwrap();
    // Antivirus or the shell can hold the file for a moment after the exit.
    writeln!(text, "set \"TRIES=0\"").unwrap();
    writeln!(text, ":move").unwrap();
    writeln!(text, "move /Y \"{}\" \"{}\" >NUL 2>&1", q(staged), q(exe)).unwrap();
    writeln!(text, "if not errorlevel 1 goto moved").unwrap();
    writeln!(text, "set /a TRIES+=1").unwrap();
    writeln!(text, "if %TRIES% GEQ 5 goto failed").unwrap();
    writeln!(text, "ping -n 2 127.0.0.1 >NUL").unwrap();
    writeln!(text, "goto move").unwrap();
    writeln!(text, ":moved").unwrap();
    writeln!(text, "if exist \"{}\" (", q(&flag)).unwrap();
    writeln!(text, "  del \"{}\" >NUL 2>&1", q(&flag)).unwrap();
    writeln!(text, "  {}", start).unwrap();
    writeln!(text, ")").unwrap();
    writeln!(text, "goto done").unwrap();
    writeln!(text, ":failed").unwrap();
    writeln!(text, "del \"{}\" >NUL 2>&1", q(&flag)).unwrap();
    writeln!(text, ":done").unwrap();
    writeln!(text, "del \"%~f0\" >NUL 2>&1").unwrap();
    // cmd.exe is happier with CRLF in a batch file.
    let text = text.replace('\n', "\r\n");
    fs::write(&script, text).map_err(|e| format!("criar {}: {e}", script.display()))?;
    use std::os::windows::process::CommandExt;
    // A hidden console (not DETACHED): `chcp 65001` needs one, and the child
    // keeps running after this process exits.
    Command::new("cmd").args(["/C"]).arg(&script).creation_flags(0x0800_0000).spawn().map_err(|e| format!("iniciar a troca do executável: {e}"))?;
    Ok(())
}

/// Puts `new` in place of the running executable (renaming keeps the running process valid).
fn install(new: &Path, exe: &Path) -> Result<(), String> {
    #[cfg(windows)]
    if swap_script(exe).exists() {
        return Err("Já há uma atualização pronta esperando o Techne fechar; reinicie para aplicá-la.".into());
    }
    let staged = sibling(exe, ".ateliet-update");
    let old = sibling(exe, ".ateliet-old");
    remove_stale_install(exe);
    fs::copy(new, &staged).map_err(|e| format!("copiar {}: {e}", staged.display()))?;
    let renamed = fs::rename(exe, &old);
    if let Err(_err) = renamed {
        #[cfg(windows)]
        {
            // An antivirus or a locked image: let a helper do it after exit.
            schedule_swap(&staged, exe)?;
            return Ok(());
        }
        #[cfg(not(windows))]
        {
            let _ = fs::remove_file(&staged);
            return Err(format!("substituir {}: {_err}", exe.display()));
        }
    }
    if let Err(_err) = fs::rename(&staged, exe) {
        let _ = fs::rename(&old, exe);
        #[cfg(windows)]
        {
            schedule_swap(&staged, exe)?;
            return Ok(());
        }
        #[cfg(not(windows))]
        {
            let _ = fs::remove_file(&staged);
            return Err(format!("substituir {}: {_err}", exe.display()));
        }
    }
    let _ = fs::remove_file(&old);
    #[cfg(target_os = "macos")]
    if let Some(bundle) = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")) {
        let _ = Command::new("codesign").args(["--force", "--deep", "--sign", "-"]).arg(bundle).status();
    }
    Ok(())
}

fn apply(tx: &Sender<Msg>, dir: &Path) -> Result<Cleaned, String> {
    let exe = std::env::current_exe().and_then(dunce::canonicalize).map_err(|e| e.to_string())?;
    let target = dunce::canonicalize(dir.join("target")).unwrap_or_else(|_| dir.join("target"));
    // a binary in the checkout's target is rebuilt in place with its own
    // profile; anything else gets a release build copied over it
    let in_checkout = exe.parent().is_some_and(|p| p == target.join("debug") || p == target.join("release"));
    // Windows locks a running .exe: cargo cannot even link over it in place.
    // Installed builds swap the executable through the helper below; a
    // developer running from target/ has to rebuild by hand.
    #[cfg(windows)]
    if in_checkout {
        return Err("No Windows, o Techne em execução não consegue recompilar o próprio .exe dentro de target/. Feche o app, rode `cargo build --release` e abra de novo — ou instale com scripts\\bundle-windows.ps1 e use a atualização na versão instalada.".into());
    }
    let release = !in_checkout || exe.parent() == Some(target.join("release").as_path());
    run(tx, dir, "Baixando as mudanças", "git", &["pull", "--ff-only"])?;
    let mut args = vec!["build", "-p", "techne", "--locked", "--no-default-features", "--jobs", "2"];
    if !FEATURES.is_empty() {
        args.extend(["--features", FEATURES]);
    }
    if release {
        args.push("--release");
    }
    let build_start = SystemTime::now();
    run(tx, dir, "Compilando o Techne", "cargo", &args)?;
    if !in_checkout {
        let _ = tx.send(Msg::Step("Instalando".into()));
        let built = target.join("release").join(if cfg!(windows) { "techne.exe" } else { "techne" });
        install(&built, &exe)?;
    }
    let _ = tx.send(Msg::Step("Limpando artefatos antigos".into()));
    let cleaned = prune_incremental(&target, if release { "release" } else { "debug" }, build_start, !in_checkout);
    if !cleaned.is_empty() {
        let mut parts = vec![format!("{} de build antigo removidos", human_size(cleaned.bytes))];
        if cleaned.sessions > 0 {
            parts.push(format!("{} sessões incrementais", cleaned.sessions));
        }
        if cleaned.configs > 0 {
            parts.push(format!("{} configurações antigas", cleaned.configs));
        }
        let _ = tx.send(Msg::Log(format!("Limpeza: {}.", parts.join(", "))));
    }
    Ok(cleaned)
}

impl Updater {
    pub fn new() -> Updater {
        // A copy left by an update that died before the swap. The running
        // executable is never touched here, and a pending Windows swap keeps
        // its staged files.
        if let Ok(exe) = std::env::current_exe() {
            remove_stale_install(&exe);
        }
        let (tx, rx) = mpsc::channel();
        let auto = crate::config::load_app_config()["autoUpdate"].as_bool().unwrap_or(true);
        let suite = suite_mode();
        Updater { status: None, error: None, state: State::Idle, step: String::new(), log: Vec::new(), auto, open: false, last_check: None, tried: String::new(), tx, rx, notice: None, cleaned: Cleaned::default(), suite }
    }

    /// `true` quando este Techne está dentro da suíte e atualiza o Anima, o
    /// Ateliet e o Techne juntos.
    pub fn updates_suite(&self) -> bool {
        self.suite
    }

    pub fn set_auto(&mut self, on: bool) {
        self.auto = on;
        let mut cfg = crate::config::load_app_config();
        cfg["autoUpdate"] = serde_json::json!(on);
        let file = crate::config::app_config_path();
        if let Some(d) = file.parent() {
            let _ = fs::create_dir_all(d);
        }
        let _ = fs::write(file, serde_json::to_string_pretty(&cfg).unwrap_or_default());
    }

    /// Where the checkout/manifest is now, for the dialog to show.
    pub fn source(&self) -> Result<PathBuf, String> {
        if self.suite {
            return Ok(suite_root_here().unwrap_or_else(signed::manifest_dir));
        }
        source_dir()
    }

    /// Uses a folder chosen by hand and checks it at once.
    pub fn set_source(&mut self, dir: PathBuf) -> Result<(), String> {
        set_source(dir)?;
        self.suite = suite_mode();
        self.error = None;
        self.status = None;
        self.state = State::Idle;
        self.cleaned = Cleaned::default();
        self.check();
        Ok(())
    }

    pub fn check(&mut self) {
        if matches!(self.state, State::Checking | State::Building) {
            return;
        }
        self.state = State::Checking;
        self.last_check = Some(Instant::now());
        let tx = self.tx.clone();
        if self.suite {
            // Suíte: confere o manifesto assinado (sem git fetch).
            std::thread::spawn(move || {
                let r = check_suite_status();
                let _ = tx.send(Msg::Checked(r));
            });
        } else {
            std::thread::spawn(move || {
                let r = source_dir().and_then(|d| check_in(&d, BUILT_COMMIT));
                let _ = tx.send(Msg::Checked(r));
            });
        }
    }

    pub fn update(&mut self) {
        if matches!(self.state, State::Building | State::Ready) {
            return;
        }
        if self.suite {
            self.state = State::Building;
            self.log.clear();
            self.error = None;
            self.cleaned = Cleaned::default();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let r = apply_suite(&tx);
                let _ = tx.send(Msg::Done(r));
            });
            return;
        }
        let dir = match source_dir() {
            Ok(d) => d,
            Err(e) => {
                self.error = Some(e);
                self.state = State::Failed;
                return;
            }
        };
        self.state = State::Building;
        self.log.clear();
        self.error = None;
        self.cleaned = Cleaned::default();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = apply(&tx, &dir);
            let _ = tx.send(Msg::Done(r));
        });
    }

    /// Start the new build in place of this process.
    pub fn restart(&self) -> ! {
        if let Ok(exe) = std::env::current_exe() {
            #[cfg(windows)]
            if let Some(dir) = exe.parent() {
                // A helper is already waiting for this process to end; tell it
                // to start the new build after the swap.
                if dir.join(".ateliet-swap.cmd").exists() {
                    let _ = fs::write(dir.join(".ateliet-restart"), b"1");
                    std::process::exit(0);
                }
            }
            let _ = Command::new(exe).args(std::env::args().skip(1)).spawn();
        }
        std::process::exit(0)
    }

    /// Messages from the threads, and the periodic check.
    pub fn tick(&mut self, ctx: &eframe::egui::Context) {
        let first = self.last_check.is_none();
        if self.state == State::Idle && self.last_check.is_none_or(|t| t.elapsed() > CHECK_EVERY) {
            if first {
                // a little after start, not while the window opens
                self.last_check = Some(Instant::now() - CHECK_EVERY + Duration::from_secs(5));
            } else {
                self.check();
            }
        }
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Checked(Ok(s)) => {
                    self.state = State::Idle;
                    self.error = None;
                    if s.available && self.auto && self.tried != s.latest && !self.open {
                        self.tried = s.latest.clone();
                        self.notice = Some(if self.suite {
                            "Preparando a atualização da suíte em segundo plano.".into()
                        } else {
                            "Preparando uma atualização em segundo plano.".into()
                        });
                        self.status = Some(s);
                        self.update();
                    } else {
                        if s.available && !self.auto && self.tried != s.latest {
                            self.tried = s.latest.clone();
                            self.notice = Some(if self.suite {
                                "A suíte tem uma atualização: clique na seta no pé da barra lateral.".into()
                            } else {
                                "O Techne tem uma atualização: clique na seta no pé da barra lateral.".into()
                            });
                        }
                        self.status = Some(s);
                    }
                }
                Msg::Checked(Err(e)) => {
                    self.state = State::Idle;
                    self.error = Some(e);
                }
                Msg::Step(s) => self.step = s,
                Msg::Log(l) => {
                    self.log.push(l);
                    if self.log.len() > 400 {
                        self.log.remove(0);
                    }
                }
                Msg::Done(Ok(cleaned)) => {
                    self.state = State::Ready;
                    self.cleaned = cleaned;
                    let mut notice = if self.suite {
                        "A suíte (anima, ateliet e techne) foi atualizada: reinicie para usar a versão nova.".to_string()
                    } else {
                        "O Techne foi atualizado: reinicie para usar a versão nova.".to_string()
                    };
                    if cleaned.bytes > 0 {
                        notice.push_str(&format!(" {} de build antigo foram removidos.", human_size(cleaned.bytes)));
                    }
                    self.notice = Some(notice);
                }
                Msg::Done(Err(e)) => {
                    self.state = State::Failed;
                    self.notice = Some("Não foi possível preparar a atualização. Seu trabalho pode continuar.".into());
                    self.error = Some(e);
                }
            }
        }
        if matches!(self.state, State::Checking | State::Building) {
            ctx.request_repaint_after(Duration::from_millis(300));
        } else {
            ctx.request_repaint_after(Duration::from_secs(60));
        }
    }

    #[allow(dead_code)]
    pub fn available(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.available) || self.state == State::Ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The git scenarios below use `sh`; the Windows runner builds and tests
    /// the rest of the updater but is not asked to host a POSIX shell.
    #[cfg(unix)]
    fn sh(dir: &Path, script: &str) {
        let ok = Command::new("sh").arg("-c").arg(script).current_dir(dir).env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t").status().unwrap().success();
        assert!(ok, "{script}");
    }

    #[test]
    fn terminal_output_keeps_the_last_redraw() {
        assert_eq!(plain("\x1b[1mCompiling\x1b[0m x\r  Building 3/9"), "  Building 3/9");
    }

    #[test]
    fn staged_install_files_keep_the_windows_extension() {
        assert_eq!(sibling(Path::new("/opt/ateliet.exe"), ".ateliet-update"), Path::new("/opt/.ateliet-update.exe"));
        assert_eq!(sibling(Path::new("/opt/ateliet"), ".ateliet-update"), Path::new("/opt/.ateliet-update"));
    }

    #[cfg(unix)]
    #[test]
    fn sees_upstream_commits() {
        let base = std::env::temp_dir().join(format!("ateliet-upd-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        sh(&base, "git init -q --bare origin.git && git clone -q origin.git a 2>/dev/null && cd a && git commit -q --allow-empty -m one && git push -q origin HEAD 2>/dev/null");
        sh(&base, "git clone -q origin.git b && cd a && git commit -q --allow-empty -m two && git push -q origin HEAD 2>/dev/null");
        let built = git(&base.join("b"), &["rev-parse", "HEAD"]).unwrap();
        let s = check_in(&base.join("b"), &built).unwrap();
        assert!(s.available);
        assert_eq!(s.behind, 1);
        assert!(s.commits[0].ends_with("two"));
        let _ = fs::remove_dir_all(&base);
    }

    fn session(root: &Path, name: &str, bytes: usize) -> PathBuf {
        let dir = root.join(name);
        fs::create_dir_all(dir.join("obj")).unwrap();
        fs::write(dir.join("obj/artifact"), vec![0u8; bytes]).unwrap();
        dir
    }

    #[test]
    fn installed_update_removes_every_session_but_the_one_it_built() {
        let base = tempfile::tempdir().unwrap();
        let target = base.path().join("target");
        let root = target.join("release").join("incremental");
        let old_a = session(&root, "ateliet-aaa/s-1", 1024);
        let old_a2 = session(&root, "ateliet-aaa/s-2", 2048);
        let old_b = session(&root, "ateliet-bbb/s-1", 4096);
        std::thread::sleep(Duration::from_millis(400));
        let since = SystemTime::now();
        std::thread::sleep(Duration::from_millis(30));
        let current_a = session(&root, "ateliet-aaa/s-3", 512);
        let current_c = session(&root, "ateliet-ccc/s-1", 256);

        let cleaned = prune_incremental(&target, "release", since, true);
        assert!(!old_a.exists());
        assert!(!old_a2.exists());
        assert!(!old_b.exists(), "a configuração antiga inteira sai");
        assert!(current_a.exists());
        assert!(current_c.exists());
        assert_eq!(cleaned.sessions, 3);
        assert_eq!(cleaned.configs, 1);
        assert_eq!(cleaned.bytes, 1024 + 2048 + 4096);
    }

    #[test]
    fn checkout_update_keeps_the_newest_session_of_each_configuration() {
        let base = tempfile::tempdir().unwrap();
        let target = base.path().join("target");
        let root = target.join("debug").join("incremental");
        let old = session(&root, "ateliet-aaa/s-1", 1024);
        std::thread::sleep(Duration::from_millis(30));
        let newest = session(&root, "ateliet-aaa/s-2", 2048);
        let other = session(&root, "ateliet-bbb/s-1", 4096);

        let cleaned = prune_incremental(&target, "debug", SystemTime::now(), false);
        assert!(!old.exists());
        assert!(newest.exists());
        assert!(other.exists(), "outra configuração ainda pode estar em uso");
        assert_eq!(cleaned.sessions, 1);
        assert_eq!(cleaned.bytes, 1024);
    }

    #[test]
    fn no_op_build_does_not_wipe_the_cache() {
        let base = tempfile::tempdir().unwrap();
        let target = base.path().join("target");
        let root = target.join("release").join("incremental");
        let kept = session(&root, "ateliet-aaa/s-1", 1024);

        let cleaned = prune_incremental(&target, "release", SystemTime::now() + Duration::from_secs(1), true);
        assert!(cleaned.is_empty());
        assert!(kept.exists());
    }

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1,5 KB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3,0 GB");
    }

    #[test]
    fn suite_step_traduz_comandos_do_motor() {
        assert_eq!(
            suite_step("$ curl -fL --proto =https -o /tmp/a https://x/a  ·  /tmp").as_deref(),
            Some("Baixando o pacote da suíte")
        );
        assert_eq!(
            suite_step("$ cargo build --release --locked  ·  /repo").as_deref(),
            Some("Compilando a suíte (anima, ateliet e techne)")
        );
        assert!(suite_step("$ ditto -x -k a.zip b  ·  /tmp")
            .unwrap()
            .contains("Extraindo"));
        assert!(suite_step("saída normal de um comando").is_none());
    }
}
