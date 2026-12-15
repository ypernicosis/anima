//! The door to the ateliet. Techne and the ateliet share the same vault; this
//! only launches the other app on the same folder or on a note, so both can
//! be used side by side. No IPC, no lock: both watch the files.

use std::path::{Path, PathBuf};

pub struct Bridge {
    pub path: Option<PathBuf>,
    pub status: String,
}

impl Default for Bridge {
    fn default() -> Self {
        let path = detect();
        let status = match &path {
            Some(p) => format!("ateliet em {}", p.display()),
            None => "ateliet não encontrado (defina ATELIET_BIN ou instale o app).".into(),
        };
        Bridge { path, status }
    }
}

fn ateliet_name() -> &'static str {
    if cfg!(windows) {
        "ateliet.exe"
    } else {
        "ateliet"
    }
}

fn detect() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ATELIET_BIN")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    // In the single anima.app the ateliet sits next to the running techne.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(sibling) = exe.parent().map(|dir| dir.join(ateliet_name())) {
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    let mut candidates = vec![
        PathBuf::from("/Applications/anima.app/Contents/MacOS/ateliet"),
        PathBuf::from("/Applications/Ateliet.app/Contents/MacOS/ateliet"),
    ];
    if let Some(h) = dirs::home_dir() {
        candidates.push(h.join("Applications/Ateliet.app/Contents/MacOS/ateliet"));
        candidates.push(h.join("Documents/Projeto Padrão/ateliet/target/release/ateliet"));
        candidates.push(h.join("Documents/Projeto Padrão/ateliet/target/debug/ateliet"));
    }
    candidates.extend(
        std::env::var_os("PATH")
            .map(|p| {
                std::env::split_paths(&p)
                    .map(|d| d.join("ateliet"))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    );
    candidates.into_iter().find(|p| p.is_file())
}

impl Bridge {
    pub fn found(&self) -> bool {
        self.path.as_ref().is_some_and(|p| p.is_file())
    }

    /// Opens the vault or a note in the ateliet.
    pub fn launch(&self, target: &Path) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Err("O ateliet não foi encontrado. Instale o app ou defina ATELIET_BIN com o caminho do executável.".into());
        };
        std::process::Command::new(path)
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Não consegui abrir o ateliet: {e}"))
    }
}
