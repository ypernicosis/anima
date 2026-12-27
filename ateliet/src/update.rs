//! Self-update from the git checkout this binary was built from: `git fetch`
//! tells whether the upstream branch moved past the built commit; updating
//! pulls, rebuilds the app with the same
//! features and swaps the running executable. Checked every half hour; with
//! automatic updates on (the default), the new build is made in the
//! background and starts with the app, or right away on a restart.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

const BUILT_COMMIT: &str = env!("ATELIET_GIT_COMMIT");
const SOURCE_DIR: &str = env!("ATELIET_SOURCE_DIR");
const FEATURES: &str = env!("ATELIET_FEATURES");
const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub available: bool,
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
}

impl Cleaned {
    pub fn is_empty(&self) -> bool {
        self.bytes == 0 && self.sessions == 0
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
        "Não achei o checkout git do Ateliet (o desta versão era {}). Escolha a pasta do repositório em Atualizações → Escolher pasta… (ou defina ATELIET_SOURCE).",
        SOURCE_DIR
    ))
}

/// Remembers a folder chosen by hand and checks it at once.
pub fn set_source(dir: PathBuf) -> Result<PathBuf, String> {
    if !dir.join(".git").exists() {
        return Err(format!("{} não é um checkout git do Ateliet.", dir.display()));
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
    if prog == "cargo" {
        // Incremental sessions are the bulk of target/ and Cargo never deletes
        // them. An installed update rebuilds the app anyway; the dependency
        // cache below is what makes the next build fast.
        c.env("CARGO_INCREMENTAL", "0");
    }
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
        // The linker's command is a dozen lines by itself; keep enough of the
        // end that the actual `ld:` error stays visible with it.
        if tail.len() > 40 {
            tail.remove(0);
        }
    }
    let _ = out.join();
    if child.wait().map_err(|e| e.to_string())?.success() {
        Ok(())
    } else {
        let mut msg = format!("{step} falhou:\n{}", tail.join("\n"));
        if tail.iter().any(|l| l.contains("No space left on device")) {
            msg.push_str("\n\nO disco está cheio. Libere espaço e tente novamente.");
        }
        Err(msg)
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

/// Deletes what a build leaves behind. The dependency cache stays, so the
/// next update only recompiles the app; the incremental sessions and the
/// app's own copy in `target/` go.
///
/// Incremental sessions are the bulk of the build directory (hundreds of MB
/// per update) and Cargo never deletes them. The updater builds with
/// `CARGO_INCREMENTAL=0`, so there is nothing to keep.
fn prune_build_cache(target: &Path, profile: &str, installed: bool) -> Cleaned {
    let profile_dir = target.join(profile);
    let mut cleaned = Cleaned::default();

    let incremental = profile_dir.join("incremental");
    if incremental.exists() {
        cleaned.sessions = count_sessions(&incremental);
        cleaned.bytes += disk_usage(&incremental);
        let _ = fs::remove_dir_all(&incremental);
    }

    if installed {
        // The new executable is already in the installed app; the copy Cargo
        // left in `target` and the previous package artifacts are garbage.
        for path in [profile_dir.join("ateliet"), profile_dir.join("ateliet.d"), profile_dir.join("Ateliet.app")] {
            if path.exists() {
                cleaned.bytes += disk_usage(&path);
                if path.is_dir() {
                    let _ = fs::remove_dir_all(&path);
                } else {
                    let _ = fs::remove_file(&path);
                }
            }
        }
        for dir in [profile_dir.join("deps"), profile_dir.join(".fingerprint"), profile_dir.join("build")] {
            for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                if entry.file_name().to_string_lossy().starts_with("ateliet-") {
                    cleaned.bytes += disk_usage(&entry.path());
                    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        let _ = fs::remove_dir_all(entry.path());
                    } else {
                        let _ = fs::remove_file(entry.path());
                    }
                }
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

fn count_sessions(root: &Path) -> usize {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|config| fs::read_dir(config.path()).into_iter().flatten().flatten())
        .filter(|session| session.file_name().to_string_lossy().starts_with("s-"))
        .count()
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
        return Err("Já há uma atualização pronta esperando o Ateliet fechar; reinicie para aplicá-la.".into());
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
    // A binary directly in target/ or inside target/release/Ateliet.app is a
    // checkout build; it is rebuilt in place and never installed over itself.
    let in_checkout = exe.starts_with(&target);
    let release = !in_checkout || exe.starts_with(target.join("release"));
    // Windows locks a running .exe: cargo cannot even link over it in place.
    // Installed builds swap the executable through the helper below; a
    // developer running from target/ has to rebuild by hand.
    #[cfg(windows)]
    if in_checkout {
        return Err("No Windows, o Ateliet em execução não consegue recompilar o próprio .exe dentro de target/. Feche o app, rode `cargo build --release` e abra de novo — ou instale com scripts\\bundle-windows.ps1 e use a atualização na versão instalada.".into());
    }
    run(tx, dir, "Baixando as mudanças", "git", &["pull", "--ff-only"])?;
    let mut args = vec!["build", "-p", "ateliet", "--locked", "--no-default-features", "--jobs", "2"];
    if !FEATURES.is_empty() {
        args.extend(["--features", FEATURES]);
    }
    if release {
        args.push("--release");
    }
    let build = run(tx, dir, "Compilando o Ateliet", "cargo", &args);
    let installed = if build.is_ok() && !in_checkout {
        let _ = tx.send(Msg::Step("Instalando".into()));
        let built = target.join("release").join(if cfg!(windows) { "ateliet.exe" } else { "ateliet" });
        install(&built, &exe)
    } else {
        Ok(())
    };
    // Clean even when the build failed: a failed build is exactly when the
    // old sessions hurt most, and nothing in them is worth keeping.
    let _ = tx.send(Msg::Step("Limpando artefatos antigos".into()));
    let cleaned = prune_build_cache(&target, if release { "release" } else { "debug" }, !in_checkout);
    if !cleaned.is_empty() {
        let mut parts = vec![format!("{} de build antigo removidos", human_size(cleaned.bytes))];
        if cleaned.sessions > 0 {
            parts.push(format!("{} sessões incrementais", cleaned.sessions));
        }
        let _ = tx.send(Msg::Log(format!("Limpeza: {}.", parts.join(", "))));
    }
    build?;
    installed?;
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
        Updater { status: None, error: None, state: State::Idle, step: String::new(), log: Vec::new(), auto, open: false, last_check: None, tried: String::new(), tx, rx, notice: None, cleaned: Cleaned::default() }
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

    /// Where the checkout is now, for the dialog to show.
    pub fn source(&self) -> Result<PathBuf, String> {
        source_dir()
    }

    /// Uses a folder chosen by hand and checks it at once.
    pub fn set_source(&mut self, dir: PathBuf) -> Result<(), String> {
        set_source(dir)?;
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
        std::thread::spawn(move || {
            let r = source_dir().and_then(|d| check_in(&d, BUILT_COMMIT));
            let _ = tx.send(Msg::Checked(r));
        });
    }

    pub fn update(&mut self) {
        if matches!(self.state, State::Building | State::Ready) {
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
                        self.notice = Some("Preparando uma atualização em segundo plano.".into());
                        self.status = Some(s);
                        self.update();
                    } else {
                        if s.available && !self.auto && self.tried != s.latest {
                            self.tried = s.latest.clone();
                            self.notice = Some("O Ateliet tem uma atualização: clique na seta no pé da barra lateral.".into());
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
                    let mut notice = "O Ateliet foi atualizado: reinicie para usar a versão nova.".to_string();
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
    fn installed_cleanup_removes_sessions_and_app_artifacts() {
        let base = tempfile::tempdir().unwrap();
        let target = base.path().join("target");
        let profile = target.join("release");
        let root = profile.join("incremental");
        session(&root, "ateliet-aaa/s-1", 1024);
        session(&root, "ateliet-aaa/s-2", 2048);
        let app = profile.join("Ateliet.app");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("ateliet"), vec![0u8; 4096]).unwrap();
        fs::write(profile.join("ateliet"), vec![0u8; 1024]).unwrap();
        let deps = profile.join("deps");
        fs::create_dir_all(&deps).unwrap();
        fs::write(deps.join("ateliet-abc"), vec![0u8; 1024]).unwrap();
        let dependency = deps.join("libfoo-abc.rlib");
        fs::write(&dependency, vec![0u8; 512]).unwrap();
        let fingerprints = profile.join(".fingerprint");
        fs::create_dir_all(fingerprints.join("ateliet-abc")).unwrap();
        fs::create_dir_all(fingerprints.join("foo-abc")).unwrap();

        let cleaned = prune_build_cache(&target, "release", true);
        assert!(!root.exists(), "incremental sessions go");
        assert!(!app.exists(), "the target .app is not the installed one");
        assert!(!profile.join("ateliet").exists());
        assert!(!deps.join("ateliet-abc").exists());
        assert!(dependency.exists(), "third-party dependencies stay");
        assert!(!fingerprints.join("ateliet-abc").exists());
        assert!(fingerprints.join("foo-abc").exists());
        assert_eq!(cleaned.sessions, 2);
        assert!(cleaned.bytes >= 1024 + 2048 + 4096 + 1024 + 1024);
    }

    #[test]
    fn checkout_cleanup_keeps_the_running_binary() {
        let base = tempfile::tempdir().unwrap();
        let target = base.path().join("target");
        let profile = target.join("debug");
        let root = profile.join("incremental");
        session(&root, "ateliet-aaa/s-1", 1024);
        let exe = profile.join("ateliet");
        fs::write(&exe, vec![0u8; 2048]).unwrap();

        let cleaned = prune_build_cache(&target, "debug", false);
        assert!(!root.exists());
        assert!(exe.exists(), "a dev build must not delete the binary it runs");
        assert_eq!(cleaned.sessions, 1);
    }

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1,5 KB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3,0 GB");
    }
}
