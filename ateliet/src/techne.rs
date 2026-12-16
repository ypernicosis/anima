//! The door to the techne. The studios (letter, visual, cinema, audio, dev)
//! live there; the ateliet only launches the app on the same vault, with the
//! requested studio. No IPC, no lock: both watch the vault's files.
//!
//! macOS uses `open -a Techne --args <alvo> --studio=<estúdio>`; elsewhere the
//! binary is found on `PATH` (or `%LOCALAPPDATA%` on Windows) and executed
//! with the same arguments. When the techne is not installed the caller gets
//! an error naming the path it looked for, so the ateliet keeps working and
//! can still offer the system app.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The five studios, in the order the suite presents them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Studio {
    Letter,
    Visual,
    Cinema,
    Audio,
    Dev,
}

impl Studio {
    #[cfg(test)]
    pub const ALL: [Studio; 5] = [
        Studio::Letter,
        Studio::Visual,
        Studio::Cinema,
        Studio::Audio,
        Studio::Dev,
    ];

    /// The value of `--studio=`, as the techne reads it.
    pub fn key(self) -> &'static str {
        match self {
            Studio::Letter => "letter",
            Studio::Visual => "visual",
            Studio::Cinema => "cinema",
            Studio::Audio => "audio",
            Studio::Dev => "dev",
        }
    }

    /// A lowercase label for menus and toasts.
    pub fn label(self) -> &'static str {
        self.key()
    }
}

/// `.storyboard` and `.clip` belong to the visual studio; the Journal still
/// reads storyboards, but opening one is the techne's job.
pub fn is_visual_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".storyboard") || lower.ends_with(".clip")
}

/// Where a visual file should be opened. The techne finds the vault from a
/// storyboard; a `.clip` is imported from the visual studio, so the vault is
/// the useful target there.
fn visual_target<'a>(vault: &'a Path, file: &'a Path) -> &'a Path {
    if file
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("storyboard"))
    {
        file
    } else {
        vault
    }
}

#[derive(Clone, Debug)]
enum Found {
    /// A macOS bundle; launched through Launch Services so the app activates.
    MacApp,
    /// An executable (development builds and the other systems).
    Bin(PathBuf),
}

fn techne_name() -> &'static str {
    if cfg!(windows) {
        "techne.exe"
    } else {
        "techne"
    }
}

/// In the single anima.app the three binaries live side by side, so the
/// sibling next to the running ateliet is the techne.
fn sibling() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let candidate = exe.parent()?.join(techne_name());
    candidate.is_file().then_some(candidate)
}

fn detect() -> Option<Found> {
    if let Some(p) = std::env::var_os("TECHNE_BIN")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(Found::Bin(p));
    }
    if let Some(p) = sibling() {
        return Some(Found::Bin(p));
    }
    #[cfg(target_os = "macos")]
    {
        let mut apps = vec![PathBuf::from("/Applications/Techne.app")];
        if let Some(home) = dirs::home_dir() {
            apps.push(home.join("Applications/Techne.app"));
        }
        if apps.iter().any(|p| p.is_dir()) {
            return Some(Found::MacApp);
        }
        // The app may live elsewhere; `open -Ra` is the same lookup `open -a`
        // uses when it launches.
        if let Ok(out) = Command::new("open").args(["-Ra", "Techne"]).output() {
            if out.status.success() && !out.stdout.is_empty() {
                return Some(Found::MacApp);
            }
        }
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        detect_binary().map(Found::Bin)
    }
}

fn found() -> Option<Found> {
    static FOUND: OnceLock<Option<Found>> = OnceLock::new();
    FOUND.get_or_init(detect).clone()
}

/// Whether the techne can be launched. Cached: the status bar asks every frame.
pub fn installed() -> bool {
    found().is_some()
}

/// The path (or lookup) named when the app is missing.
pub fn expected() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "/Applications/anima.app/Contents/MacOS/techne"
    }
    #[cfg(target_os = "windows")]
    {
        "%LOCALAPPDATA%\\Techne\\techne.exe"
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        "techne no PATH"
    }
}

#[cfg(not(target_os = "macos"))]
fn detect_binary() -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        "techne.exe"
    } else {
        "techne"
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            candidates.push(local.join("Techne").join(exe));
            candidates.push(local.join("Programs").join("Techne").join(exe));
        }
        if let Some(programs) = std::env::var_os("ProgramFiles") {
            candidates.push(PathBuf::from(programs).join("Techne").join(exe));
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/bin").join(exe));
        }
        for dir in ["/usr/local/bin", "/usr/bin", "/opt/techne"] {
            candidates.push(Path::new(dir).join(exe));
        }
    }
    candidates.extend(
        std::env::var_os("PATH")
            .map(|path| {
                std::env::split_paths(&path)
                    .map(|d| d.join(exe))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    );
    candidates.into_iter().find(|p| p.is_file())
}

fn missing() -> String {
    format!(
        "techne não encontrado em {} — instale o techne ou use abrir no app do sistema",
        expected()
    )
}

/// Open the vault in a studio.
pub fn open(vault: &Path, studio: Studio) -> Result<(), String> {
    launch(vault, studio)
}

/// Open a `.storyboard`/`.clip` in the visual studio.
pub fn open_visual(vault: &Path, file: &Path) -> Result<(), String> {
    launch(visual_target(vault, file), Studio::Visual)
}

fn launch(target: &Path, studio: Studio) -> Result<(), String> {
    let studio_arg = format!("--studio={}", studio.key());
    match found() {
        Some(Found::MacApp) => {
            let status = Command::new("open")
                .args(["-a", "Techne", "--args"])
                .arg(target)
                .arg(studio_arg)
                .status()
                .map_err(|e| format!("não consegui abrir o techne: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(missing())
            }
        }
        Some(Found::Bin(path)) => Command::new(path)
            .arg(target)
            .arg(studio_arg)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("não consegui abrir o techne: {e}")),
        None => Err(missing()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storyboards_and_clips_are_visual() {
        assert!(is_visual_file("Roteiro.storyboard"));
        assert!(is_visual_file("pintura.CLIP"));
        assert!(!is_visual_file("nota.md"));
        assert!(!is_visual_file("clipe.mp4"));
    }

    #[test]
    fn the_five_studios_have_the_techne_keys() {
        assert_eq!(
            Studio::ALL.map(Studio::key),
            ["letter", "visual", "cinema", "audio", "dev"]
        );
    }

    #[test]
    fn a_storyboard_is_its_own_target_a_clip_is_the_vault() {
        let vault = Path::new("/vault");
        assert_eq!(
            visual_target(vault, Path::new("/vault/roteiro.storyboard")),
            Path::new("/vault/roteiro.storyboard")
        );
        assert_eq!(visual_target(vault, Path::new("/vault/arte.clip")), vault);
    }
}
