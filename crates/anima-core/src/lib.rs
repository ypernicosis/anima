//! The contract of the anima suite.
//!
//! anima does not reimplement the studios. It knows the two modes, finds the
//! apps on disk, remembers the vault and the last choice, and opens the right
//! door. Everything here is pure enough to test without a window.

pub mod history;
pub mod input;
pub mod signed;
pub mod update;

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The house colours. The same three of ateliet and techne; no fourth.
pub const PAPER: [u8; 3] = [0xF4, 0xF2, 0xEC];
pub const INK: [u8; 3] = [0x18, 0x18, 0x1C];
pub const BLUE: [u8; 3] = [0x9B, 0xD3, 0xEA];
pub const GUIDE: [u8; 3] = [0x86, 0xC6, 0xE3];

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Lê a versão do release instalado do arquivo `anima.version` que o bundle
/// coloca ao lado dos binários (ou em `../Resources/anima.version` no macOS).
/// Fora de um bundle (desenvolvimento/testes), devolve `None`.
pub fn installed_version_file() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let mut paths = vec![dir.join("anima.version")];
    if let Some(parent) = dir.parent() {
        paths.push(parent.join("Resources").join("anima.version"));
        paths.push(parent.join("share").join("anima").join("version"));
    }
    for p in paths {
        if let Ok(text) = std::fs::read_to_string(p) {
            let text = text.trim();
            if !text.is_empty() {
                return Some(text.to_string());
            }
        }
    }
    None
}

/// Versão do release instalado (do bundle) ou, em desenvolvimento, a versão
/// fixa deste crate. O número do release mora no `Cargo.toml` da raiz e no
/// arquivo `anima.version` do pacote, para não forçar recompilar o techne a
/// cada bump de versão.
pub fn version() -> &'static str {
    static CACHED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CACHED
        .get_or_init(|| {
            installed_version_file().unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
        })
        .as_str()
}

/// Nome da pasta de configuração do cofre.
pub const CONFIG_DIR: &str = ".anima";

/// Pasta de configuração do formato anterior, reconhecida só para migrar
/// cofres antigos. Montada em partes para não voltar ao código atual.
pub const LEGACY_CONFIG_DIR: &str = concat!(".", "obs", "idi", "an");

/// Se o cofre tem alguma pasta de configuração (atual ou legada).
pub fn has_config_dir(root: &Path) -> bool {
    root.join(CONFIG_DIR).exists() || root.join(LEGACY_CONFIG_DIR).exists()
}

/// Resolve a pasta de configuração do cofre, migrando a pasta legada quando
/// ela é a única existente. Em caso de falha no rename, avisa e devolve a
/// pasta legada, sem apagar nem copiar nada.
pub fn config_dir(root: &Path) -> PathBuf {
    let current = root.join(CONFIG_DIR);
    if current.exists() {
        return current;
    }
    let legacy = root.join(LEGACY_CONFIG_DIR);
    if !legacy.exists() {
        return current;
    }
    match std::fs::rename(&legacy, &current) {
        Ok(()) => current,
        Err(err) => {
            eprintln!(
                "anima: não foi possível migrar a pasta de configuração {} para {}: {err}; seguindo com a pasta antiga",
                legacy.display(),
                current.display()
            );
            legacy
        }
    }
}

/// The two ways of working. One makes the notes; the other makes the work.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Ateliet,
    Techne,
}

impl Mode {
    pub const ALL: [Mode; 2] = [Mode::Ateliet, Mode::Techne];

    pub fn id(self) -> &'static str {
        match self {
            Mode::Ateliet => "ateliet",
            Mode::Techne => "techne",
        }
    }

    /// The word as it is written: always lowercase, like the marks.
    pub fn title(self) -> &'static str {
        self.id()
    }

    pub fn craft(self) -> &'static str {
        match self {
            Mode::Ateliet => "pensar e escrever",
            Mode::Techne => "fazer e produzir",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Mode::Ateliet => {
                "notas, journal, leitor e tracker. o vault continua sendo o mesmo \
                 caderno de sempre, aberto sem espera."
            }
            Mode::Techne => {
                "letter, visual, cinema, audio e dev. cinco estúdios, uma obra, \
                 do primeiro traço ao produto final."
            }
        }
    }

    /// The old standalone bundle. The single app keeps both modes as
    /// executables beside `anima` inside `anima.app/Contents/MacOS/`.
    pub fn bundle(self) -> &'static str {
        match self {
            Mode::Ateliet => "Ateliet.app",
            Mode::Techne => "Techne.app",
        }
    }

    pub fn executable(self) -> &'static str {
        match self {
            Mode::Ateliet => "ateliet",
            Mode::Techne => "techne",
        }
    }

    pub fn env_key(self) -> &'static str {
        match self {
            Mode::Ateliet => "ANIMA_ATELIET",
            Mode::Techne => "ANIMA_TECHNE",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ateliet" | "notas" | "notes" => Some(Mode::Ateliet),
            "techne" | "estudios" | "studios" => Some(Mode::Techne),
            _ => None,
        }
    }
}

/// Where an app was found. `bundle` is the .app on macOS; `binary` is the
/// executable inside it (or the plain binary elsewhere).
#[derive(Clone, Debug, Default)]
pub struct Install {
    pub bundle: Option<PathBuf>,
    pub binary: Option<PathBuf>,
}

impl Install {
    pub fn found(&self) -> bool {
        self.bundle.is_some() || self.binary.is_some()
    }

    pub fn display_path(&self) -> Option<&Path> {
        self.bundle.as_deref().or(self.binary.as_deref())
    }

    /// How to open the app with an optional vault. On macOS the bundle goes
    /// through `open`; a bare binary is executed directly.
    pub fn launch_spec(&self, vault: Option<&Path>) -> Option<LaunchSpec> {
        self.launch_spec_with(vault, &[])
    }

    /// `extra` are passed through to the app (for example `--studio=cinema`).
    pub fn launch_spec_with(&self, vault: Option<&Path>, extra: &[String]) -> Option<LaunchSpec> {
        self.launch_spec_with_file(vault, None, extra)
    }

    /// Like `launch_spec_with`, but when `file` is given it is the positional
    /// argument handed to the mode instead of the vault: both ateliet and
    /// techne take `<vault>` or `<note>` as their first argument, so a note
    /// opens its vault and the note itself. The vault is not passed twice.
    pub fn launch_spec_with_file(
        &self,
        vault: Option<&Path>,
        file: Option<&Path>,
        extra: &[String],
    ) -> Option<LaunchSpec> {
        let target = file.or(vault);
        if let Some(bundle) = &self.bundle {
            let mut args = vec!["-a".to_string(), bundle.to_string_lossy().into_owned()];
            if target.is_some() || !extra.is_empty() {
                args.push("--args".to_string());
            }
            if let Some(v) = target {
                args.push(v.to_string_lossy().into_owned());
            }
            args.extend(extra.iter().cloned());
            return Some(LaunchSpec {
                program: "open".into(),
                args,
            });
        }
        let binary = self.binary.as_ref()?;
        let mut args = Vec::new();
        if let Some(v) = target {
            args.push(v.to_string_lossy().into_owned());
        }
        args.extend(extra.iter().cloned());
        Some(LaunchSpec {
            program: binary.to_string_lossy().into_owned(),
            args,
        })
    }

    pub fn launch(&self, vault: Option<&Path>) -> Result<(), String> {
        self.launch_with(vault, &[])
    }

    pub fn launch_with(&self, vault: Option<&Path>, extra: &[String]) -> Result<(), String> {
        let spec = self
            .launch_spec_with(vault, extra)
            .ok_or_else(|| "app não encontrado".to_string())?;
        spec.spawn().map(|_| ())
    }

    pub fn launch_with_file(
        &self,
        vault: Option<&Path>,
        file: Option<&Path>,
        extra: &[String],
    ) -> Result<(), String> {
        let spec = self
            .launch_spec_with_file(vault, file, extra)
            .ok_or_else(|| "app não encontrado".to_string())?;
        spec.spawn().map(|_| ())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
}

impl LaunchSpec {
    /// The command that will be run, with the sibling hints already applied.
    pub fn command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args);
        // Inside the single anima.app the three binaries live side by side.
        // Tell the mode where its sibling is so the bridge between ateliet
        // and techne keeps working without the old separate bundles.
        if let Some(dir) = Path::new(&self.program)
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
        {
            if std::env::var_os("ATELIET_BIN").is_none() {
                if let Some(bin) = sibling_in(dir, Mode::Ateliet) {
                    cmd.env("ATELIET_BIN", bin);
                }
            }
            if std::env::var_os("TECHNE_BIN").is_none() {
                if let Some(bin) = sibling_in(dir, Mode::Techne) {
                    cmd.env("TECHNE_BIN", bin);
                }
            }
        }
        cmd
    }

    pub fn spawn(&self) -> Result<std::process::Child, String> {
        self.command()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{}: {e}", self.program))
    }

    pub fn line(&self) -> String {
        let mut parts = vec![self.program.clone()];
        parts.extend(self.args.iter().cloned());
        parts.join(" ")
    }
}

/// The folders an app may live in, most specific first.
pub fn install_roots() -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut roots = Vec::new();
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Applications"));
        }
        roots.push(PathBuf::from("/Applications"));
    }
    #[cfg(target_os = "windows")]
    if let Some(local) = dirs::data_local_dir() {
        roots.push(local.join("Programs"));
    }
    roots
}

fn executable_in(bundle: &Path, mode: Mode) -> PathBuf {
    bundle
        .join("Contents")
        .join("MacOS")
        .join(mode.executable())
}

/// The mode binary beside `dir`, if it is there. On Windows the executables
/// carry `.exe`.
pub fn sibling_in(dir: &Path, mode: Mode) -> Option<PathBuf> {
    let plain = dir.join(mode.executable());
    if plain.is_file() {
        return Some(plain);
    }
    #[cfg(windows)]
    {
        let exe = dir.join(format!("{}.exe", mode.executable()));
        if exe.is_file() {
            return Some(exe);
        }
    }
    None
}

/// The mode binary next to the running anima. In the single app this is
/// `anima.app/Contents/MacOS/ateliet` or `.../techne`.
pub fn bundled_binary(mode: Mode) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    sibling_in(exe.parent()?, mode)
}

/// The `.app` that contains the running anima, when there is one.
pub fn running_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
        .map(Path::to_path_buf)
}

/// Finds a mode. The environment override wins, then the binary bundled in
/// the single anima app, then the old separate app bundles, then `PATH`.
pub fn discover(mode: Mode) -> Install {
    if let Ok(raw) = std::env::var(mode.env_key()) {
        let p = PathBuf::from(raw);
        if p.is_dir() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) {
            return Install {
                bundle: Some(p.clone()),
                binary: Some(executable_in(&p, mode)),
            };
        }
        if p.is_file() {
            return Install {
                bundle: None,
                binary: Some(p),
            };
        }
    }
    if let Some(binary) = bundled_binary(mode) {
        return Install {
            bundle: None,
            binary: Some(binary),
        };
    }
    for root in install_roots() {
        let bundle = root.join(mode.bundle());
        if bundle.is_dir() {
            return Install {
                bundle: Some(bundle.clone()),
                binary: Some(executable_in(&bundle, mode)),
            };
        }
    }
    let local = dirs::home_dir().and_then(|h| sibling_in(&h.join(".local/bin"), mode));
    if let Some(path) = find_in_path(mode.executable()).or(local) {
        return Install {
            bundle: None,
            binary: Some(path),
        };
    }
    Install::default()
}

/// Where the mode lives in the single app: `anima.app/Contents/MacOS/<modo>`.
/// Used by the empty state, not by `discover`.
pub fn expected_path(mode: Mode) -> PathBuf {
    if cfg!(target_os = "macos") {
        let bundle = running_bundle().unwrap_or_else(|| PathBuf::from("/Applications/anima.app"));
        executable_in(&bundle, mode)
    } else {
        dirs::home_dir()
            .unwrap_or_default()
            .join(".local/bin")
            .join(mode.executable())
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

// ── preferências ────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    pub fn flipped(self) -> Theme {
        match self {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultEntry {
    pub path: PathBuf,
    pub name: String,
    /// Milliseconds since the Unix epoch, for ordering only.
    pub opened_ms: u64,
}

impl VaultEntry {
    pub fn new(path: &Path) -> VaultEntry {
        VaultEntry {
            path: path.to_path_buf(),
            name: vault_name(path),
            opened_ms: now_ms(),
        }
    }
}

/// Um arquivo aberto por um modo, dentro de um vault. É o que permite
/// "continuar: nota.md" no cartão do modo e `anima --continue`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: PathBuf,
    #[serde(default)]
    pub mode: Option<Mode>,
    #[serde(default)]
    pub vault: Option<PathBuf>,
    /// Milliseconds since the Unix epoch, for ordering only.
    #[serde(default)]
    pub opened_ms: u64,
}

impl FileEntry {
    pub fn name(&self) -> String {
        file_name(&self.path)
    }
}

/// Nome curto de um arquivo (último componente; o caminho inteiro se vazio).
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Versão atual do arquivo de config. A v1 não tinha `last_file`,
/// `recent_files` nem `update_key`; a v2 tem.
pub const CONFIG_VERSION: u32 = 2;

/// Quantos arquivos recentes a config guarda.
pub const RECENT_FILES_MAX: usize = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "config_version")]
    pub version: u32,
    #[serde(default)]
    pub last_vault: Option<PathBuf>,
    #[serde(default)]
    pub last_mode: Option<Mode>,
    #[serde(default)]
    pub theme: Theme,
    /// Keep the launcher open after opening a mode. Off by default: the
    /// launcher is a door, not a second window to close.
    #[serde(default)]
    pub stay_open: bool,
    #[serde(default)]
    pub vaults: Vec<VaultEntry>,
    /// Último arquivo aberto (qualquer modo), para `--continue` sem modo.
    #[serde(default)]
    pub last_file: Option<PathBuf>,
    /// Arquivos recentes com o modo e o vault em que foram abertos.
    #[serde(default)]
    pub recent_files: Vec<FileEntry>,
    /// Chave pública Ed25519 (linha `ssh-ed25519 ...`) que substitui a chave
    /// fixada em builds locais. `None` = usa `update::PINNED_UPDATE_KEY`.
    #[serde(default)]
    pub update_key: Option<String>,
}

fn config_version() -> u32 {
    CONFIG_VERSION
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: CONFIG_VERSION,
            last_vault: None,
            last_mode: None,
            theme: Theme::Dark,
            stay_open: false,
            vaults: Vec::new(),
            last_file: None,
            recent_files: Vec::new(),
            update_key: None,
        }
    }
}

/// Migração pura: recebe o JSON cru e devolve o JSON no formato atual, mais
/// `true` se mudou alguma coisa. Idempotente: uma config já na versão atual
/// volta idêntica e `false`. Versões futuras são recusadas em vez de
/// reescritas às cegas.
pub fn migrate_config(value: &serde_json::Value) -> Result<(serde_json::Value, bool), String> {
    let Some(obj) = value.as_object() else {
        return Err("config inválida: esperado um objeto json".into());
    };
    let version = match obj.get("version") {
        None | Some(serde_json::Value::Null) => 1,
        Some(v) => v
            .as_u64()
            .ok_or_else(|| "config inválida: campo version não é um número".to_string())?
            as u32,
    };
    if version > CONFIG_VERSION {
        return Err(format!(
            "config da versão {version} é mais nova que esta anima (v{CONFIG_VERSION}); atualize a anima antes"
        ));
    }
    if version == 0 {
        return Err("config inválida: versão 0".into());
    }
    // Postel: `theme` chega em qualquer caixa/alias ("Dark", "ESCURO",
    // "claro") de config editada à mão; normaliza só esse campo para a forma
    // canônica sem derrubar o resto do documento. Valor desconhecido fica
    // como veio para a desserialização falhar e `load_checked` avisar.
    let mut next = obj.clone();
    let mut theme_changed = false;
    if let Some(raw) = next.get("theme").and_then(|v| v.as_str()) {
        if let Ok(theme) = crate::input::parse_theme_input(raw) {
            let canon = match theme {
                Theme::Dark => "dark",
                Theme::Light => "light",
            };
            if raw != canon {
                next.insert("theme".into(), serde_json::Value::from(canon));
                theme_changed = true;
            }
        }
    }
    if version == CONFIG_VERSION {
        let out = if theme_changed {
            serde_json::Value::Object(next)
        } else {
            value.clone()
        };
        return Ok((out, theme_changed));
    }
    // v1 → v2: preserva last_vault, last_mode, theme, stay_open e vaults;
    // acrescenta os campos novos com default.
    next.insert("version".into(), serde_json::Value::from(CONFIG_VERSION));
    next.entry("last_file".to_string())
        .or_insert(serde_json::Value::Null);
    next.entry("recent_files".to_string())
        .or_insert_with(|| serde_json::Value::Array(Vec::new()));
    next.entry("update_key".to_string())
        .or_insert(serde_json::Value::Null);
    Ok((serde_json::Value::Object(next), true))
}

/// Nome do backup do arquivo antigo: `config.json.v1.bak`.
pub fn backup_path(path: &Path, from_version: u32) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config.json".into());
    path.with_file_name(format!("{name}.v{from_version}.bak"))
}

/// Nome do backup de uma config que não deu para entender: `config.json.bak`.
pub fn broken_backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config.json".into());
    path.with_file_name(format!("{name}.bak"))
}

/// Preserva os bytes originais de uma config ilegível em `backup`, de forma
/// atômica. Um `.bak` anterior só é sobrescrito se o conteúdo tiver mudado
/// (o mais recente que a anima não entendeu é o que importa recuperar).
fn preserve_broken_config(path: &Path, backup: &Path) -> Result<(), String> {
    let original = std::fs::read(path).map_err(|e| e.to_string())?;
    if let Ok(existing) = std::fs::read(backup) {
        if existing == original {
            return Ok(());
        }
    }
    let mut tmp = backup.as_os_str().to_os_string();
    tmp.push(format!(".tmp.{}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, &original).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&tmp, backup) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

impl Config {
    pub fn path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("anima")
            .join("config.json")
    }

    /// Load, and on a fresh install adopt the vault ateliet already knows.
    /// Friction is measured in decisions the user has to repeat.
    pub fn load() -> Config {
        Self::load_checked().0
    }

    /// Como [`Config::load`], mas não engole o erro quando a config existia e
    /// não deu para entender (JSON inválido, versão futura, campo com tipo
    /// errado): preserva o original em `<config>.bak` (ao lado do arquivo; um
    /// `.bak` anterior só é sobrescrito quando o conteúdo mudou) e devolve o
    /// aviso em pt-BR no segundo item, junto com `Config::default()`. Sem
    /// arquivo ou com arquivo válido o aviso é `None` e o comportamento é o de
    /// sempre (adoção do vault legado quando falta `last_vault`).
    pub fn load_checked() -> (Config, Option<String>) {
        let (mut cfg, warning) = Self::load_checked_from(&Self::path());
        if warning.is_some() {
            return (cfg, warning);
        }
        if cfg.last_vault.is_none() {
            cfg.last_vault = legacy_vault();
        }
        if let Some(v) = cfg.last_vault.clone() {
            cfg.remember(&v);
        }
        (cfg, warning)
    }

    /// Parte testável de [`Config::load_checked`]: lê um caminho qualquer, sem
    /// adotar vault legado. Arquivo ausente é config nova (default, sem
    /// aviso); arquivo presente que falha vira default + `.bak` + aviso.
    fn load_checked_from(path: &Path) -> (Config, Option<String>) {
        match Self::load_from(path) {
            Ok(cfg) => (cfg, None),
            Err(_) if !path.exists() => (Config::default(), None),
            Err(err) => {
                let backup = broken_backup_path(path);
                let fate = match preserve_broken_config(path, &backup) {
                    Ok(()) => format!("guardei uma cópia do original em {}", backup.display()),
                    Err(e) => format!(
                        "não consegui guardar uma cópia em {}: {e}",
                        backup.display()
                    ),
                };
                let warning = format!(
                    "a config em {} não foi entendida ({err}); {fate}. abri com os padrões, sem descartar o original",
                    path.display()
                );
                (Config::default(), Some(warning))
            }
        }
    }

    /// Lê e migra a config. Um arquivo v1 é migrado para v2, o original é
    /// copiado para `config.json.v1.bak` (sem sobrescrever backup existente) e
    /// o arquivo migrado é gravado atomicamente. JSON inválido continua sendo
    /// erro — o chamador cai no default, sem panic.
    pub fn load_from(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let from_version = value
            .get("version")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or(1);
        let (migrated, changed) =
            migrate_config(&value).map_err(|e| format!("{}: {e}", path.display()))?;
        let cfg: Config =
            serde_json::from_value(migrated).map_err(|e| format!("{}: {e}", path.display()))?;
        if changed {
            let backup = backup_path(path, from_version);
            if !backup.exists() {
                std::fs::write(&backup, &text).map_err(|e| {
                    format!("{}: não consegui gravar o backup: {e}", backup.display())
                })?;
            }
            cfg.save_to(path)?;
        }
        Ok(cfg)
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::path())
    }

    /// Grava a config atomicamente: temporário único ao lado do destino
    /// (`.<arquivo>.tmp.<pid>.<n>`), `sync_all` no arquivo, `rename` por cima e
    /// `sync_all` da pasta. Se qualquer passo falhar, o temporário é removido,
    /// o arquivo antigo fica intacto e o erro diz qual caminho falhou.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        static NEXT_TMP: AtomicU64 = AtomicU64::new(0);
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| format!("{}: não consegui serializar a config: {e}", path.display()))?;
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("{}: não consegui criar a pasta: {e}", dir.display()))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "config.json".into());
        let seq = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".{name}.tmp.{}.{seq}", std::process::id()));
        let write = || -> std::io::Result<()> {
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            Ok(())
        };
        if let Err(e) = write() {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!(
                "{}: não consegui gravar o temporário {}: {e}",
                path.display(),
                tmp.display()
            ));
        }
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!(
                "{}: não consegui substituir a config: {e}",
                path.display()
            ));
        }
        if let Ok(pasta) = std::fs::File::open(dir) {
            let _ = pasta.sync_all();
        }
        Ok(())
    }

    /// Records a vault as the last one, deduplicating by path and keeping the
    /// five most recent.
    pub fn remember(&mut self, path: &Path) {
        let path = path.to_path_buf();
        self.last_vault = Some(path.clone());
        self.vaults.retain(|v| v.path != path);
        self.vaults.insert(0, VaultEntry::new(&path));
        self.vaults.truncate(5);
    }

    pub fn recent(&self) -> &[VaultEntry] {
        &self.vaults
    }

    pub fn choose_vault(&mut self, path: PathBuf) {
        self.remember(&path);
    }

    /// Lembra um arquivo aberto: atualiza `last_file`, põe o arquivo no topo
    /// de `recent_files` para o par (modo, vault) e mantém no máximo
    /// `RECENT_FILES_MAX` entradas.
    pub fn remember_file(&mut self, path: &Path, mode: Option<Mode>, vault: Option<&Path>) {
        let path = path.to_path_buf();
        self.last_file = Some(path.clone());
        self.recent_files
            .retain(|f| !(f.path == path && f.mode == mode));
        self.recent_files.insert(
            0,
            FileEntry {
                path,
                mode,
                vault: vault.map(Path::to_path_buf),
                opened_ms: now_ms(),
            },
        );
        self.recent_files.truncate(RECENT_FILES_MAX);
    }

    pub fn recent_files(&self) -> &[FileEntry] {
        &self.recent_files
    }

    /// Último arquivo do modo dentro do vault dado que ainda existe no disco:
    /// percorre `recent_files` do mais recente para o mais antigo e para no
    /// primeiro do par (modo, vault) com `is_file()`. O par é exato: vault
    /// `None` casa com `None`. Arquivo apagado não bloqueia o anterior.
    pub fn last_file_for(&self, mode: Mode, vault: Option<&Path>) -> Option<&FileEntry> {
        self.recent_files
            .iter()
            .filter(|f| f.mode == Some(mode) && f.vault.as_deref() == vault)
            .find(|f| f.path.is_file())
    }

    /// Como `last_file_for`: devolve o caminho do arquivo ainda existente, ou
    /// `None` se nenhum dos recentes do par (modo, vault) existir mais.
    pub fn continue_file(&self, mode: Mode, vault: Option<&Path>) -> Option<&Path> {
        self.last_file_for(mode, vault).map(|f| f.path.as_path())
    }

    /// Modo em que este caminho foi aberto da última vez.
    pub fn mode_for_file(&self, path: &Path) -> Option<Mode> {
        self.recent_files
            .iter()
            .find(|f| f.path == path)
            .and_then(|f| f.mode)
    }
}

/// The ateliet config keeps the last vault in `last`. Reading it once saves a
/// whole onboarding step on a machine that has been using the suite for months.
pub fn legacy_vault() -> Option<PathBuf> {
    let root = dirs::config_dir()?;
    for (file, key) in [
        ("ateliet/ateliet.json", "last"),
        ("techne/techne.json", "last"),
    ] {
        let path = root.join(file);
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(v) = json.get(key).and_then(|v| v.as_str()) {
                    let p = PathBuf::from(v);
                    if p.is_dir() {
                        return Some(p);
                    }
                }
            }
        }
    }
    // No configuration yet: the first folder under Documents that looks like
    // an Anima vault is a better guess than an arbitrary folder.
    let documents = dirs::home_dir()?.join("Documents");
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(documents)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && has_config_dir(p))
        .collect();
    candidates.sort();
    let chosen = candidates.into_iter().next()?;
    config_dir(&chosen);
    Some(chosen)
}

/// Cofre ao qual um arquivo pertence (mesma regra do ateliet): sobe pelos
/// ancestrais da pasta do arquivo procurando uma pasta de configuração
/// (`.anima` ou a legada); se achar, o cofre é o pai dessa pasta e a legada é
/// migrada para `.anima`. Sem pasta de configuração, a pasta do próprio
/// arquivo é o cofre. Um caminho que é pasta devolve a pasta (ou o ancestral
/// com configuração, se houver). Caminho canônico quando o disco permite.
pub fn vault_of(path: &Path) -> Option<PathBuf> {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let is_dir = path.is_dir();
    let start = if is_dir {
        path.as_path()
    } else {
        path.parent()?
    };
    if start.as_os_str().is_empty() {
        return None;
    }
    if let Some(root) = start.ancestors().find(|d| has_config_dir(d)) {
        config_dir(root);
        return Some(root.to_path_buf());
    }
    if is_dir {
        Some(path)
    } else {
        Some(start.to_path_buf())
    }
}

pub fn vault_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// A native folder chooser without a GUI toolkit dependency: AppleScript asks
/// Finder on macOS; on Linux, zenity (GNOME) or kdialog (KDE) when present.
/// Returns None when the user cancels or the platform has no chooser.
pub fn choose_folder() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let script = r#"POSIX path of (choose folder with prompt "escolha o vault da anima")"#;
        let out = Command::new("osascript")
            .args(["-e", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_end_matches('/')
            .to_string();
        if text.is_empty() {
            None
        } else {
            Some(PathBuf::from(text))
        }
    }
    #[cfg(target_os = "linux")]
    {
        let start = dirs::home_dir()
            .map(|h| h.to_string_lossy().into_owned())
            .unwrap_or_else(|| ".".into());
        let attempts: [(&str, Vec<String>); 2] = [
            (
                "zenity",
                vec![
                    "--file-selection".into(),
                    "--directory".into(),
                    "--title=escolha o vault da anima".into(),
                    format!("--filename={start}/"),
                ],
            ),
            (
                "kdialog",
                vec![
                    "--getexistingdirectory".into(),
                    start,
                    "--title".into(),
                    "escolha o vault da anima".into(),
                ],
            ),
        ];
        for (program, args) in attempts {
            let Ok(out) = Command::new(program).args(&args).output() else {
                continue;
            };
            if !out.status.success() {
                return None;
            }
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return if text.is_empty() {
                None
            } else {
                Some(PathBuf::from(text))
            };
        }
        None
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

pub fn reveal(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-R", &path.to_string_lossy()])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "linux")]
    {
        // FileManager1 (GNOME Files, Dolphin, Thunar…) selects the item;
        // xdg-open on the parent folder is the honest fallback.
        let uri = file_uri(path);
        let shown = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.FileManager1",
                "--object-path",
                "/org/freedesktop/FileManager1",
                "--method",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("['{uri}']"),
                "",
            ])
            .output()
            .is_ok_and(|o| o.status.success());
        if shown {
            return Ok(());
        }
        let dir = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("xdg-open: {e}"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = path;
        Err("abrir no gerenciador de arquivos não é suportado aqui".into())
    }
}

/// `file://` URI with percent-encoding, for the FileManager1 D-Bus call.
#[cfg(target_os = "linux")]
fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                uri.push(byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        (dir, path)
    }

    #[test]
    fn modo_vai_e_volta() {
        for m in Mode::ALL {
            assert_eq!(Mode::parse(m.id()), Some(m));
        }
        assert_eq!(Mode::parse("ATELIET"), Some(Mode::Ateliet));
        assert_eq!(Mode::parse("nada"), None);
    }

    #[test]
    fn nome_do_vault_e_o_ultimo_componente() {
        assert_eq!(vault_name(Path::new("/Users/a/Documents/ocean")), "ocean");
        assert_eq!(vault_name(Path::new("/")), "/");
    }

    #[test]
    fn nome_do_vault_cobre_espaco_barra_final_e_sem_componente() {
        assert_eq!(
            vault_name(Path::new("/Users/a/Documents/Meu Vault")),
            "Meu Vault"
        );
        // Barra final não muda o nome: o componente ainda é Documents.
        assert_eq!(vault_name(Path::new("/Users/a/Documents/")), "Documents");
        // Sem componente final (`..`), o nome cai no caminho inteiro. É feio,
        // mas é o comportamento atual; está registrado em docs/BUGS.md.
        assert_eq!(vault_name(Path::new("/Users/a/..")), "/Users/a/..");
        assert_eq!(vault_name(Path::new("")), "");
    }

    #[test]
    fn config_corrompida_devolve_erro_e_cai_no_default() {
        let (_dir, path) = temp_config();
        std::fs::write(&path, "{ \"last_vault\": ").unwrap();

        let err = Config::load_from(&path).unwrap_err();
        assert!(
            err.contains(&path.display().to_string()),
            "o erro deve dizer qual arquivo falhou: {err}"
        );

        // O caminho usado por `Config::load`: erro vira default, sem panic.
        let cfg = Config::load_from(&path).unwrap_or_default();
        assert_eq!(cfg.version, CONFIG_VERSION);
        assert_eq!(cfg.last_vault, None);
        assert_eq!(cfg.last_mode, None);
        assert_eq!(cfg.theme, Theme::Dark);
        assert!(!cfg.stay_open);
        assert!(cfg.vaults.is_empty());
        // Arquivo corrompido não vira backup nem é reescrito.
        assert!(!backup_path(&path, 1).exists());
    }

    fn config_v1_realista() -> String {
        r#"{
            "version": 1,
            "last_vault": "/Users/a/Documents/Meu Vault",
            "last_mode": "techne",
            "theme": "light",
            "stay_open": true,
            "vaults": [
                {"path": "/Users/a/Documents/Meu Vault", "name": "Meu Vault", "opened_ms": 1700000000000},
                {"path": "/Users/a/Documents/ocean", "name": "ocean", "opened_ms": 1699999999000}
            ]
        }"#
        .to_string()
    }

    #[test]
    fn migra_config_v1_realista_faz_backup_e_preserva_campos() {
        let (_dir, path) = temp_config();
        let v1 = config_v1_realista();
        std::fs::write(&path, &v1).unwrap();

        let cfg = Config::load_from(&path).unwrap();
        assert_eq!(cfg.version, CONFIG_VERSION);
        assert_eq!(cfg.version, 2);
        assert_eq!(
            cfg.last_vault.as_deref(),
            Some(Path::new("/Users/a/Documents/Meu Vault"))
        );
        assert_eq!(cfg.last_mode, Some(Mode::Techne));
        assert_eq!(cfg.theme, Theme::Light);
        assert!(cfg.stay_open);
        assert_eq!(cfg.vaults.len(), 2);
        assert_eq!(cfg.vaults[0].name, "Meu Vault");
        assert_eq!(cfg.last_file, None);
        assert!(cfg.recent_files.is_empty());
        assert_eq!(cfg.update_key, None);

        // backup do arquivo antigo, byte a byte
        let backup = backup_path(&path, 1);
        assert_eq!(backup.file_name().unwrap(), "config.json.v1.bak");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), v1);

        // o arquivo migrado já está na v2 no disco
        let disk: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(disk["version"], 2);
        assert!(disk.get("last_file").is_some());
        assert!(disk.get("update_key").is_some());
    }

    #[test]
    fn migracao_e_idempotente_e_nao_sobrescreve_backup() {
        let (_dir, path) = temp_config();
        let v1 = config_v1_realista();
        std::fs::write(&path, &v1).unwrap();

        let first = Config::load_from(&path).unwrap();
        let after_first = std::fs::read_to_string(&path).unwrap();
        let backup_before = std::fs::read_to_string(backup_path(&path, 1)).unwrap();

        let second = Config::load_from(&path).unwrap();
        assert_eq!(first, second);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_first);
        assert_eq!(
            std::fs::read_to_string(backup_path(&path, 1)).unwrap(),
            backup_before
        );
        assert!(!backup_path(&path, 2).exists());
        // e o backup continua sendo o original v1
        assert_eq!(backup_before, v1);

        // migrar o JSON já migrado de novo é no-op
        let value: serde_json::Value = serde_json::from_str(&after_first).unwrap();
        let (again, changed) = migrate_config(&value).unwrap();
        assert!(!changed);
        assert_eq!(again, value);
    }

    #[test]
    fn migracao_pura_aceita_sem_version_como_v1_e_recusa_futura() {
        // config antiga sem "version" é tratada como v1
        let old = serde_json::json!({"last_vault": "/tmp/v", "theme": "dark"});
        let (migrated, changed) = migrate_config(&old).unwrap();
        assert!(changed);
        assert_eq!(migrated["version"], 2);
        assert_eq!(migrated["last_vault"], "/tmp/v");
        assert_eq!(migrated["theme"], "dark");
        assert!(migrated["recent_files"].is_array());

        // versão futura: erro claro, sem reescrever
        let (_dir, path) = temp_config();
        let future = r#"{"version": 9, "last_vault": "/tmp/v"}"#;
        std::fs::write(&path, future).unwrap();
        let err = Config::load_from(&path).unwrap_err();
        assert!(err.contains("versão 9"), "{err}");
        assert!(err.contains("mais nova"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), future);
        assert!(!backup_path(&path, 9).exists());

        // não-objeto e versão não numérica
        assert!(migrate_config(&serde_json::json!([1, 2])).is_err());
        assert!(migrate_config(&serde_json::json!({"version": "um"})).is_err());
        assert!(migrate_config(&serde_json::json!({"version": 0})).is_err());
    }

    #[test]
    fn roundtrip_v2_preserva_campos_novos_e_antigos() {
        let (_dir, path) = temp_config();
        let mut cfg = Config {
            last_mode: Some(Mode::Ateliet),
            theme: Theme::Light,
            stay_open: true,
            ..Config::default()
        };
        cfg.remember(Path::new("/tmp/vault-a"));
        cfg.remember_file(
            Path::new("/tmp/vault-a/nota.md"),
            Some(Mode::Ateliet),
            Some(Path::new("/tmp/vault-a")),
        );
        cfg.update_key = Some(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINOO5jsnsRg8FT0s38nierw4wD6oIKbVP25dHNMyO44N teste"
                .into(),
        );
        cfg.save_to(&path).unwrap();

        let read = Config::load_from(&path).unwrap();
        assert_eq!(read, cfg);
        assert_eq!(read.version, 2);
        assert_eq!(
            read.last_file.as_deref(),
            Some(Path::new("/tmp/vault-a/nota.md"))
        );
        assert_eq!(read.recent_files.len(), 1);
        assert_eq!(read.recent_files[0].mode, Some(Mode::Ateliet));
        assert!(read.update_key.is_some());
    }

    #[test]
    fn continuar_guarda_ultimo_arquivo_por_modo_e_vault() {
        let dir = tempfile::tempdir().unwrap();
        let vault_a = dir.path().join("vault-a");
        let vault_b = dir.path().join("vault-b");
        std::fs::create_dir_all(&vault_a).unwrap();
        std::fs::create_dir_all(&vault_b).unwrap();
        let nota = vault_a.join("nota.md");
        let cinema = vault_b.join("filme.tcinema");
        std::fs::write(&nota, "oi").unwrap();
        std::fs::write(&cinema, "cena").unwrap();

        let mut cfg = Config::default();
        cfg.remember_file(&nota, Some(Mode::Ateliet), Some(&vault_a));
        cfg.remember_file(&cinema, Some(Mode::Techne), Some(&vault_b));
        assert_eq!(cfg.last_file.as_deref(), Some(cinema.as_path()));
        assert_eq!(
            cfg.continue_file(Mode::Ateliet, Some(&vault_a)),
            Some(nota.as_path())
        );
        assert_eq!(
            cfg.continue_file(Mode::Techne, Some(&vault_b)),
            Some(cinema.as_path())
        );
        // outro vault não herda o arquivo deste
        assert_eq!(cfg.continue_file(Mode::Ateliet, Some(&vault_b)), None);
        // modo sem arquivo
        assert_eq!(cfg.continue_file(Mode::Techne, Some(&vault_a)), None);
        // arquivo apagado não é mais "continuar"
        std::fs::remove_file(&nota).unwrap();
        assert_eq!(cfg.continue_file(Mode::Ateliet, Some(&vault_a)), None);
        assert_eq!(cfg.mode_for_file(&cinema), Some(Mode::Techne));

        // arquivo reaberto sobe para o topo sem duplicar
        let outra = vault_a.join("outra.md");
        std::fs::write(&outra, "x").unwrap();
        cfg.remember_file(&nota, Some(Mode::Ateliet), Some(&vault_a));
        cfg.remember_file(&outra, Some(Mode::Ateliet), Some(&vault_a));
        cfg.remember_file(&nota, Some(Mode::Ateliet), Some(&vault_a));
        assert_eq!(cfg.recent_files.len(), 3);
        assert_eq!(cfg.recent_files[0].path, nota);
        assert_eq!(cfg.recent_files[1].path, outra);
    }

    #[test]
    fn arquivos_recentes_limitados() {
        let mut cfg = Config::default();
        for i in 0..12 {
            cfg.remember_file(
                &PathBuf::from(format!("/tmp/f{i}.md")),
                Some(Mode::Ateliet),
                Some(Path::new("/tmp")),
            );
        }
        assert_eq!(cfg.recent_files().len(), RECENT_FILES_MAX);
        assert_eq!(cfg.recent_files()[0].name(), "f11.md");
        assert_eq!(cfg.last_file.as_deref(), Some(Path::new("/tmp/f11.md")));
    }

    #[test]
    fn config_vazia_tambem_devolve_erro() {
        let (_dir, path) = temp_config();
        std::fs::write(&path, "").unwrap();
        assert!(Config::load_from(&path).is_err());
    }

    #[test]
    fn config_guarda_e_lembra_o_vault() {
        let (_dir, path) = temp_config();
        let mut cfg = Config::default();
        cfg.remember(Path::new("/tmp/vault-a"));
        cfg.remember(Path::new("/tmp/vault-b"));
        cfg.remember(Path::new("/tmp/vault-a"));
        cfg.last_mode = Some(Mode::Techne);
        cfg.save_to(&path).unwrap();

        let read = Config::load_from(&path).unwrap();
        assert_eq!(read.last_vault.as_deref(), Some(Path::new("/tmp/vault-a")));
        assert_eq!(read.last_mode, Some(Mode::Techne));
        assert_eq!(read.vaults.len(), 2, "sem duplicata");
        assert_eq!(read.vaults[0].path, Path::new("/tmp/vault-a"));
        assert_eq!(read.vaults[1].path, Path::new("/tmp/vault-b"));
    }

    #[test]
    fn recentes_ficam_limitados_a_cinco() {
        let mut cfg = Config::default();
        for i in 0..9 {
            cfg.remember(&PathBuf::from(format!("/tmp/v{i}")));
        }
        assert_eq!(cfg.recent().len(), 5);
        assert_eq!(cfg.recent()[0].name, "v8");
    }

    #[test]
    fn caminho_relativo_fica_relativo_documentando_b4() {
        let mut cfg = Config::default();
        cfg.remember(Path::new("notas"));
        // O config guarda o texto como veio; a próxima execução resolve
        // contra outro cwd. Comportamento atual em docs/BUGS.md (b4).
        assert_eq!(cfg.last_vault.as_deref(), Some(Path::new("notas")));
        assert_eq!(cfg.recent()[0].path.as_path(), Path::new("notas"));
    }

    #[test]
    fn o_bundle_mac_abre_pelo_open() {
        let install = Install {
            bundle: Some(PathBuf::from("/Applications/Ateliet.app")),
            binary: Some(PathBuf::from(
                "/Applications/Ateliet.app/Contents/MacOS/ateliet",
            )),
        };
        let spec = install.launch_spec(Some(Path::new("/tmp/vault"))).unwrap();
        assert_eq!(spec.program, "open");
        assert_eq!(
            spec.args,
            vec!["-a", "/Applications/Ateliet.app", "--args", "/tmp/vault"]
        );
    }

    #[test]
    fn o_binario_abre_com_o_vault_como_argumento() {
        let install = Install {
            bundle: None,
            binary: Some(PathBuf::from("/usr/local/bin/techne")),
        };
        let spec = install.launch_spec(Some(Path::new("/tmp/vault"))).unwrap();
        assert_eq!(spec.program, "/usr/local/bin/techne");
        assert_eq!(spec.args, vec!["/tmp/vault"]);
    }

    #[test]
    fn args_extras_passam_pelo_bundle() {
        let install = Install {
            bundle: Some(PathBuf::from("/Applications/Techne.app")),
            binary: None,
        };
        let spec = install
            .launch_spec_with(Some(Path::new("/tmp/vault")), &["--studio=cinema".into()])
            .unwrap();
        assert_eq!(
            spec.args,
            vec![
                "-a",
                "/Applications/Techne.app",
                "--args",
                "/tmp/vault",
                "--studio=cinema"
            ]
        );
    }

    #[test]
    fn bundle_sem_vault_com_estudio_mantem_a_ordem() {
        let install = Install {
            bundle: Some(PathBuf::from("/Applications/Techne.app")),
            binary: Some(PathBuf::from(
                "/Applications/Techne.app/Contents/MacOS/techne",
            )),
        };

        // Sem vault, o único argumento depois de --args é o estúdio.
        let spec = install
            .launch_spec_with(None, &["--studio=cinema".into()])
            .unwrap();
        assert_eq!(spec.program, "open");
        assert_eq!(
            spec.args,
            vec![
                "-a",
                "/Applications/Techne.app",
                "--args",
                "--studio=cinema"
            ]
        );

        // Sem vault e sem extras, `--args` não aparece.
        let plain = install.launch_spec_with(None, &[]).unwrap();
        assert_eq!(plain.args, vec!["-a", "/Applications/Techne.app"]);
    }

    #[test]
    fn binario_sem_vault_recebe_so_os_extras() {
        let install = Install {
            bundle: None,
            binary: Some(PathBuf::from("/usr/local/bin/techne")),
        };
        let spec = install
            .launch_spec_with(None, &["--studio=cinema".into()])
            .unwrap();
        assert_eq!(spec.program, "/usr/local/bin/techne");
        assert_eq!(spec.args, vec!["--studio=cinema"]);
    }

    #[test]
    fn sem_app_nao_ha_espec() {
        assert!(Install::default().launch_spec(None).is_none());
        assert!(!Install::default().found());
    }

    #[test]
    fn arquivo_vira_o_argumento_posicional_do_modo() {
        let bin = Install {
            bundle: None,
            binary: Some(PathBuf::from("/usr/local/bin/ateliet")),
        };
        // binário: arquivo substitui o vault no primeiro argumento
        let spec = bin
            .launch_spec_with_file(
                Some(Path::new("/tmp/vault")),
                Some(Path::new("/tmp/vault/nota.md")),
                &[],
            )
            .unwrap();
        assert_eq!(spec.program, "/usr/local/bin/ateliet");
        assert_eq!(spec.args, vec!["/tmp/vault/nota.md"]);

        // bundle: arquivo vai depois de --args
        let bundle = Install {
            bundle: Some(PathBuf::from(
                "/Applications/anima.app/Contents/MacOS/ateliet",
            )),
            binary: None,
        };
        let spec = bundle
            .launch_spec_with_file(
                Some(Path::new("/tmp/vault")),
                Some(Path::new("/tmp/vault/nota.md")),
                &["--studio=cinema".into()],
            )
            .unwrap();
        assert_eq!(spec.program, "open");
        assert_eq!(
            spec.args,
            vec![
                "-a",
                "/Applications/anima.app/Contents/MacOS/ateliet",
                "--args",
                "/tmp/vault/nota.md",
                "--studio=cinema"
            ]
        );

        // sem arquivo, o comportamento antigo continua igual
        let plain = bin
            .launch_spec_with_file(Some(Path::new("/tmp/vault")), None, &[])
            .unwrap();
        assert_eq!(plain.args, vec!["/tmp/vault"]);
        // só arquivo, sem vault
        let only_file = bin
            .launch_spec_with_file(None, Some(Path::new("/tmp/nota.md")), &[])
            .unwrap();
        assert_eq!(only_file.args, vec!["/tmp/nota.md"]);
    }

    #[test]
    fn irmao_embutido_e_encontrado_ao_lado_do_anima() {
        let dir = tempfile::tempdir().unwrap();
        assert!(sibling_in(dir.path(), Mode::Ateliet).is_none());
        let ateliet = dir.path().join("ateliet");
        let techne = dir.path().join("techne");
        std::fs::write(&ateliet, "").unwrap();
        std::fs::write(&techne, "").unwrap();
        assert_eq!(sibling_in(dir.path(), Mode::Ateliet), Some(ateliet));
        assert_eq!(sibling_in(dir.path(), Mode::Techne), Some(techne));
    }

    #[cfg(unix)]
    #[test]
    fn abrir_modo_embutido_aponta_o_irmao_no_ambiente() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let ateliet = dir.path().join("ateliet");
        std::fs::write(&ateliet, "#!/bin/sh\nexit 0\n").unwrap();
        let techne = dir.path().join("techne");
        std::fs::write(
            &techne,
            "#!/bin/sh\nprintf '%s|%s|%s' \"$ATELIET_BIN\" \"$TECHNE_BIN\" \"$1\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&techne, std::fs::Permissions::from_mode(0o755)).unwrap();

        let spec = LaunchSpec {
            program: techne.to_string_lossy().into_owned(),
            args: vec!["/tmp/vault".into()],
        };
        let out = spec.command().output().unwrap();
        assert!(out.status.success());
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            text,
            format!("{}|{}|/tmp/vault", ateliet.display(), techne.display())
        );
    }

    #[test]
    fn tema_inverte() {
        assert_eq!(Theme::Dark.flipped(), Theme::Light);
        assert_eq!(Theme::Light.flipped(), Theme::Dark);
    }

    #[test]
    fn load_checked_sem_arquivo_nao_avisa_nem_cria_bak() {
        let (_dir, path) = temp_config();
        let (cfg, warning) = Config::load_checked_from(&path);
        assert_eq!(cfg, Config::default());
        assert!(warning.is_none(), "{warning:?}");
        assert!(!broken_backup_path(&path).exists());
    }

    #[test]
    fn load_checked_config_corrompida_preserva_bak_e_avisa() {
        let (_dir, path) = temp_config();
        let quebrada = "{ \"last_vault\": ";
        std::fs::write(&path, quebrada).unwrap();

        let (cfg, warning) = Config::load_checked_from(&path);
        assert_eq!(cfg, Config::default());
        let aviso = warning.expect("config quebrada deve avisar");
        assert!(aviso.contains("não foi entendida"), "{aviso}");
        assert!(aviso.contains(".bak"), "{aviso}");
        assert!(aviso.contains(&path.display().to_string()), "{aviso}");

        // original preservado byte a byte em `<config>.bak`
        let backup = broken_backup_path(&path);
        assert_eq!(backup.file_name().unwrap(), "config.json.bak");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), quebrada);
        // e o arquivo original continua onde estava, sem reescrita
        assert_eq!(std::fs::read_to_string(&path).unwrap(), quebrada);

        // um .bak antigo só é sobrescrito quando o conteúdo muda
        std::fs::write(&backup, "antigo").unwrap();
        let (_, again) = Config::load_checked_from(&path);
        assert!(again.is_some());
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), quebrada);
    }

    #[test]
    fn load_checked_config_de_versao_futura_avisa_e_preserva() {
        let (_dir, path) = temp_config();
        let futura = r#"{"version": 9, "last_vault": "/tmp/v"}"#;
        std::fs::write(&path, futura).unwrap();

        let (cfg, warning) = Config::load_checked_from(&path);
        assert_eq!(cfg, Config::default());
        let aviso = warning.expect("versão futura deve avisar");
        assert!(aviso.contains("versão 9"), "{aviso}");
        assert!(aviso.contains("mais nova"), "{aviso}");
        assert_eq!(
            std::fs::read_to_string(broken_backup_path(&path)).unwrap(),
            futura
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), futura);
    }

    #[test]
    fn migracao_normaliza_tema_em_qualquer_caixa_e_preserva_o_resto() {
        let value = serde_json::json!({"version": 1, "theme": "Dark", "last_vault": "/tmp/x"});
        let (migrated, changed) = migrate_config(&value).unwrap();
        assert!(changed);
        assert_eq!(migrated["version"], 2);
        assert_eq!(migrated["theme"], "dark");
        assert_eq!(migrated["last_vault"], "/tmp/x");

        for (raw, canon, theme) in [
            ("ESCURO", "dark", Theme::Dark),
            ("Light", "light", Theme::Light),
            ("claro", "light", Theme::Light),
            ("  Claro ", "light", Theme::Light),
        ] {
            let v = serde_json::json!({"version": 2, "theme": raw, "last_vault": "/tmp/x"});
            let (m, changed) = migrate_config(&v).unwrap();
            assert!(changed, "raw={raw:?}");
            assert_eq!(m["theme"], canon, "raw={raw:?}");
            assert_eq!(m["last_vault"], "/tmp/x", "raw={raw:?}");
            let cfg: Config = serde_json::from_value(m).unwrap();
            assert_eq!(cfg.theme, theme);
            assert_eq!(cfg.last_vault.as_deref(), Some(Path::new("/tmp/x")));
        }

        // já canônica continua idempotente
        let ok = serde_json::json!({"version": 2, "theme": "light", "last_vault": "/tmp/x"});
        let (same, changed) = migrate_config(&ok).unwrap();
        assert!(!changed);
        assert_eq!(same, ok);
    }

    #[test]
    fn load_from_com_tema_em_maiuscula_preserva_vault_e_recentes() {
        let (_dir, path) = temp_config();
        let nota = Path::new("/tmp/vault/nota.md");
        let text = serde_json::json!({
            "version": 1,
            "theme": "ESCURO",
            "last_vault": "/tmp/vault",
            "last_mode": "ateliet",
            "last_file": nota,
            "recent_files": [{"path": nota, "mode": "ateliet", "vault": "/tmp/vault", "opened_ms": 7}]
        })
        .to_string();
        std::fs::write(&path, &text).unwrap();

        let cfg = Config::load_from(&path).unwrap();
        assert_eq!(cfg.theme, Theme::Dark);
        assert_eq!(cfg.last_vault.as_deref(), Some(Path::new("/tmp/vault")));
        assert_eq!(cfg.last_mode, Some(Mode::Ateliet));
        assert_eq!(cfg.last_file.as_deref(), Some(nota));
        assert_eq!(cfg.recent_files.len(), 1);
        let disk: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(disk["theme"], "dark");
        assert_eq!(disk["last_vault"], "/tmp/vault");
    }

    #[test]
    fn save_to_e_atomico_e_nao_deixa_temporario() {
        let (dir, path) = temp_config();
        let cfg = Config {
            stay_open: true,
            ..Config::default()
        };
        cfg.save_to(&path).unwrap();
        let entries: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["config.json".to_string()]);
        assert_eq!(Config::load_from(&path).unwrap(), cfg);
    }

    #[cfg(unix)]
    #[test]
    fn save_to_em_pasta_sem_escrita_falha_com_caminho_e_preserva_antigo() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let ro = dir.path().join("ro");
        std::fs::create_dir(&ro).unwrap();
        let target = ro.join("config.json");
        let antigo = Config {
            theme: Theme::Light,
            ..Config::default()
        };
        std::fs::write(&target, serde_json::to_string_pretty(&antigo).unwrap()).unwrap();
        let before = std::fs::read_to_string(&target).unwrap();

        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Root (e alguns filesystems) ignoram o bit de escrita: sem um
        // ambiente que negue a escrita, o teste não prova nada.
        if std::fs::write(ro.join(".probe"), b"x").is_ok() {
            let _ = std::fs::remove_file(ro.join(".probe"));
            std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }
        let novo = Config {
            stay_open: true,
            theme: Theme::Light,
            ..Config::default()
        };
        let result = novo.save_to(&target);
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();

        let err = result.unwrap_err();
        assert!(
            err.contains(&target.display().to_string()),
            "o erro deve nomear o caminho: {err}"
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), before);
        let leftovers: Vec<String> = std::fs::read_dir(&ro)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temporário órfão: {leftovers:?}");
    }

    #[test]
    fn vault_of_sobe_ate_anima_e_cai_na_pasta_do_arquivo() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();

        // cofre com .anima e nota aninhada
        let vault = root.join("cofre");
        let nested = vault.join("sub").join("pasta");
        std::fs::create_dir_all(vault.join(CONFIG_DIR)).unwrap();
        std::fs::create_dir_all(&nested).unwrap();
        let nota = nested.join("nota.md");
        std::fs::write(&nota, "oi").unwrap();
        assert_eq!(vault_of(&nota), Some(vault.clone()));
        assert_eq!(vault_of(&vault), Some(vault.clone()));

        // sem .anima: a pasta do próprio arquivo é o cofre
        let solta = root.join("solta");
        std::fs::create_dir_all(&solta).unwrap();
        let arquivo = solta.join("livre.md");
        std::fs::write(&arquivo, "oi").unwrap();
        assert_eq!(vault_of(&arquivo), Some(solta.clone()));

        // um .anima mais perto vence o de cima
        let interno = vault.join("sub").join("segundo");
        std::fs::create_dir_all(interno.join(CONFIG_DIR)).unwrap();
        let dentro = interno.join("outra.md");
        std::fs::write(&dentro, "x").unwrap();
        assert_eq!(vault_of(&dentro), Some(interno));
    }

    #[test]
    fn vault_of_migra_pasta_legada_ao_encontrar_o_cofre() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let vault = root.join("cofre-legado");
        let legacy = vault.join(LEGACY_CONFIG_DIR);
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("app.json"), "{}").unwrap();
        let nota = vault.join("nota.md");
        std::fs::write(&nota, "oi").unwrap();

        assert_eq!(vault_of(&nota), Some(vault.clone()));
        assert!(vault.join(CONFIG_DIR).join("app.json").is_file());
        assert!(!legacy.exists());
    }

    #[test]
    fn continuar_pula_arquivo_apagado_e_pega_o_anterior() {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        std::fs::create_dir_all(&vault).unwrap();
        let a = vault.join("a.md");
        let b = vault.join("b.md");
        let c = vault.join("c.md");
        for f in [&a, &b, &c] {
            std::fs::write(f, "x").unwrap();
        }
        let mut cfg = Config::default();
        cfg.remember_file(&c, Some(Mode::Ateliet), Some(&vault));
        cfg.remember_file(&b, Some(Mode::Ateliet), Some(&vault));
        cfg.remember_file(&a, Some(Mode::Ateliet), Some(&vault));
        assert_eq!(
            cfg.continue_file(Mode::Ateliet, Some(&vault)),
            Some(a.as_path())
        );

        // o mais novo some: cai para o anterior ainda existente
        std::fs::remove_file(&a).unwrap();
        assert_eq!(
            cfg.continue_file(Mode::Ateliet, Some(&vault)),
            Some(b.as_path())
        );
        assert_eq!(
            cfg.last_file_for(Mode::Ateliet, Some(&vault))
                .map(|f| f.path.as_path()),
            Some(b.as_path())
        );

        std::fs::remove_file(&b).unwrap();
        assert_eq!(
            cfg.continue_file(Mode::Ateliet, Some(&vault)),
            Some(c.as_path())
        );

        // nenhum existe mais: None (não devolve caminho morto)
        std::fs::remove_file(&c).unwrap();
        assert_eq!(cfg.continue_file(Mode::Ateliet, Some(&vault)), None);
        assert_eq!(cfg.last_file_for(Mode::Ateliet, Some(&vault)), None);
        // outro vault/modo continua vazio
        assert_eq!(cfg.continue_file(Mode::Techne, Some(&vault)), None);
        assert_eq!(cfg.continue_file(Mode::Ateliet, None), None);
    }
}
