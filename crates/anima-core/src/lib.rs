//! The contract of the anima suite.
//!
//! anima does not reimplement the studios. It knows the two modes, finds the
//! apps on disk, remembers the vault and the last choice, and opens the right
//! door. Everything here is pure enough to test without a window.

pub mod history;
pub mod update;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// The house colours. The same three of ateliet and techne; no fourth.
pub const PAPER: [u8; 3] = [0xF4, 0xF2, 0xEC];
pub const INK: [u8; 3] = [0x18, 0x18, 0x1C];
pub const BLUE: [u8; 3] = [0x9B, 0xD3, 0xEA];
pub const GUIDE: [u8; 3] = [0x86, 0xC6, 0xE3];

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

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
        if let Some(bundle) = &self.bundle {
            let mut args = vec!["-a".to_string(), bundle.to_string_lossy().into_owned()];
            if vault.is_some() || !extra.is_empty() {
                args.push("--args".to_string());
            }
            if let Some(v) = vault {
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
        if let Some(v) = vault {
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
    let mut roots = Vec::new();
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("Applications"));
    }
    roots.push(PathBuf::from("/Applications"));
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
    if let Some(path) = find_in_path(mode.executable()) {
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

#[derive(Clone, Debug, Serialize, Deserialize)]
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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "one")]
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
}

fn one() -> u32 {
    1
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: 1,
            last_vault: None,
            last_mode: None,
            theme: Theme::Dark,
            stay_open: false,
            vaults: Vec::new(),
        }
    }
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
        let mut cfg = Self::load_from(&Self::path()).unwrap_or_default();
        if cfg.last_vault.is_none() {
            cfg.last_vault = legacy_vault();
        }
        if let Some(v) = cfg.last_vault.clone() {
            cfg.remember(&v);
        }
        cfg
    }

    pub fn load_from(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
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
    // an Obsidian vault is a better guess than an arbitrary folder.
    let documents = dirs::home_dir()?.join("Documents");
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(documents)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join(".obsidian").is_dir())
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

pub fn vault_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// A native folder chooser without a GUI toolkit dependency: AppleScript asks
/// Finder. Returns None when the user cancels or the platform has no chooser.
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
    #[cfg(not(target_os = "macos"))]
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
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err("abrir no gerenciador de arquivos não é suportado aqui".into())
    }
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
        assert_eq!(cfg.version, 1);
        assert_eq!(cfg.last_vault, None);
        assert_eq!(cfg.last_mode, None);
        assert_eq!(cfg.theme, Theme::Dark);
        assert!(!cfg.stay_open);
        assert!(cfg.vaults.is_empty());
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
}
