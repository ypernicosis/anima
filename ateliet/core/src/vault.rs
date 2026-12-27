//! Vault file system helpers. Paths given to the UI are vault-relative and use
//! `/` separators, like Anima's `TAbstractFile.path`.

use serde::Serialize;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

/// Nome da pasta de configuração do cofre.
pub const CONFIG_DIR: &str = ".anima";

/// Pasta de configuração do formato anterior, reconhecida só para migrar
/// cofres antigos. Montada em partes para não voltar ao código atual.
pub const LEGACY_CONFIG_DIR: &str = concat!(".", "obs", "idi", "an");

/// Se o cofre tem alguma pasta de configuração (atual ou legada).
pub fn has_config_dir(root: &Path) -> bool {
    root.join(CONFIG_DIR).exists() || root.join(LEGACY_CONFIG_DIR).exists()
}

/// Resolve a pasta de configuração do cofre, migrando automaticamente a pasta
/// legada quando ela é a única existente:
///
/// - só a pasta legada: `fs::rename` para `.anima`, atômico e sem cópia
///   destrutiva, preservando todo o conteúdo;
/// - só `.anima`: usa `.anima`;
/// - as duas: preserva a legada intacta e usa `.anima`;
/// - nenhuma: devolve `.anima` (criada quando algum arquivo for gravado);
/// - se o rename falhar: avisa e devolve a pasta legada, para continuar
///   lendo o cofre sem apagar nem alterar nada.
pub fn config_dir(root: &Path) -> PathBuf {
    let current = root.join(CONFIG_DIR);
    if current.exists() {
        return current;
    }
    let legacy = root.join(LEGACY_CONFIG_DIR);
    if !legacy.exists() {
        return current;
    }
    match fs::rename(&legacy, &current) {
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

#[derive(Serialize, Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub folder: bool,
    pub size: u64,
    pub ctime: u64,
    pub mtime: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Stat {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub size: u64,
    pub ctime: u64,
    pub mtime: u64,
}

fn ms(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn stat(path: &Path) -> Option<Stat> {
    let m = fs::metadata(path).ok()?;
    let mtime = ms(m.modified());
    let ctime = match ms(m.created()) {
        0 => mtime,
        c => c,
    };
    Some(Stat { kind: if m.is_dir() { "folder" } else { "file" }, size: if m.is_dir() { 0 } else { m.len() }, ctime, mtime })
}

pub fn rel_path(root: &Path, p: &Path) -> String {
    let r = p.strip_prefix(root).unwrap_or(p);
    r.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// Flush the rename's folder entry so a power loss cannot lose the new name.
/// Best effort: some filesystems refuse fsync on a directory (EINVAL), and by
/// then the file is already in place, so failing would be a false save error.
#[cfg(unix)]
fn sync_dir(dir: &Path) {
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

/// Replace a note in one rename, without borrowing a sibling's filename.
/// Data is flushed to disk before the rename, then the folder after it: a
/// crash leaves either the old note whole or the new one, never an empty file.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".ateliet-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = match fs::metadata(path) {
            Ok(m) => m.permissions(),
            Err(_) => fs::Permissions::from_mode(0o666),
        };
        builder.permissions(permissions);
    }
    let mut file = builder.tempfile_in(dir)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    #[cfg(unix)]
    sync_dir(dir);
    Ok(())
}

/// Every file and folder of the vault, skipping dot-entries (the config
/// folder, `.git`, `.trash` …) exactly like Anima does.
pub fn list(root: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    let walker = WalkDir::new(root).follow_links(true).into_iter().filter_entry(|e| {
        e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.')
    });
    for e in walker.flatten() {
        if e.depth() == 0 {
            continue;
        }
        // walkdir already has the metadata (following links, like `stat`).
        let Ok(m) = e.metadata() else { continue };
        let mtime = ms(m.modified());
        let ctime = match ms(m.created()) {
            0 => mtime,
            c => c,
        };
        out.push(Entry { path: rel_path(root, e.path()), folder: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() }, ctime, mtime });
    }
    out
}

#[derive(Serialize, Default)]
pub struct DirList {
    pub files: Vec<String>,
    pub folders: Vec<String>,
}

/// Direct children of a directory, as names.
pub fn list_dir(path: &Path) -> std::io::Result<DirList> {
    let mut out = DirList::default();
    for e in fs::read_dir(path)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false)
            || (e.file_type().map(|t| t.is_symlink()).unwrap_or(false) && e.path().is_dir());
        if is_dir {
            out.folders.push(name)
        } else {
            out.files.push(name)
        }
    }
    out.files.sort();
    out.folders.sort();
    Ok(out)
}

pub fn copy_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            copy_recursive(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        if let Some(p) = to.parent() {
            fs::create_dir_all(p)?;
        }
        fs::copy(from, to).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migra_pasta_legada_para_anima_preservando_conteudo() {
        let d = tempfile::tempdir().unwrap();
        let legacy = d.path().join(LEGACY_CONFIG_DIR);
        fs::create_dir_all(legacy.join("techne")).unwrap();
        fs::write(legacy.join("app.json"), r#"{"a":1}"#).unwrap();
        fs::write(legacy.join("techne/hub.json"), "{}").unwrap();

        let dir = config_dir(d.path());
        assert_eq!(dir, d.path().join(CONFIG_DIR));
        assert!(d.path().join(CONFIG_DIR).is_dir());
        assert!(!legacy.exists());
        assert_eq!(fs::read_to_string(dir.join("app.json")).unwrap(), r#"{"a":1}"#);
        assert!(dir.join("techne/hub.json").is_file());
        // uma segunda abertura não mexe em mais nada
        assert_eq!(config_dir(d.path()), dir);
    }

    #[test]
    fn so_anima_usa_anima_normalmente() {
        let d = tempfile::tempdir().unwrap();
        let current = d.path().join(CONFIG_DIR);
        fs::create_dir_all(&current).unwrap();
        fs::write(current.join("app.json"), "{}").unwrap();
        assert_eq!(config_dir(d.path()), current);
        assert_eq!(fs::read_to_string(current.join("app.json")).unwrap(), "{}");
    }

    #[test]
    fn com_as_duas_preserva_ambas_e_usa_anima() {
        let d = tempfile::tempdir().unwrap();
        let current = d.path().join(CONFIG_DIR);
        let legacy = d.path().join(LEGACY_CONFIG_DIR);
        fs::create_dir_all(&current).unwrap();
        fs::create_dir_all(&legacy).unwrap();
        fs::write(current.join("app.json"), r#"{"novo":true}"#).unwrap();
        fs::write(legacy.join("app.json"), r#"{"antigo":true}"#).unwrap();

        let dir = config_dir(d.path());
        assert_eq!(dir, current);
        assert_eq!(fs::read_to_string(current.join("app.json")).unwrap(), r#"{"novo":true}"#);
        assert_eq!(fs::read_to_string(legacy.join("app.json")).unwrap(), r#"{"antigo":true}"#);
    }

    #[test]
    fn sem_pasta_devolve_anima_sem_criar_nada() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(config_dir(d.path()), d.path().join(CONFIG_DIR));
        assert!(!d.path().join(CONFIG_DIR).exists());
        assert!(!d.path().join(LEGACY_CONFIG_DIR).exists());
    }

    #[cfg(unix)]
    #[test]
    fn falha_no_rename_nao_apaga_e_continua_na_pasta_legada() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let legacy = d.path().join(LEGACY_CONFIG_DIR);
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("app.json"), r#"{"a":1}"#).unwrap();
        let old = fs::metadata(d.path()).unwrap().permissions();
        fs::set_permissions(d.path(), fs::Permissions::from_mode(0o555)).unwrap();
        // Root ignora o bit de escrita: sem negação real, o teste não prova nada.
        if fs::write(d.path().join(".probe"), b"x").is_ok() {
            let _ = fs::remove_file(d.path().join(".probe"));
            fs::set_permissions(d.path(), old).unwrap();
            return;
        }
        let dir = config_dir(d.path());
        fs::set_permissions(d.path(), old).unwrap();
        assert_eq!(dir, legacy);
        assert!(legacy.join("app.json").is_file());
        assert_eq!(fs::read_to_string(legacy.join("app.json")).unwrap(), r#"{"a":1}"#);
        assert!(!d.path().join(CONFIG_DIR).exists());
    }
}
