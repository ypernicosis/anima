//! Vault file system helpers. Paths given to the UI are vault-relative and use
//! `/` separators, like Obsidian's `TAbstractFile.path`.

use serde::Serialize;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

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

/// Replace a note in one rename, without borrowing a sibling's filename.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    write_atomic_bytes(path, text.as_bytes())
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

/// The byte form of [`write_atomic`], for packages (`.tcinema`, `.ecproj`).
/// The temporary file lives in the destination's own folder, so the final
/// `rename` never crosses a filesystem: the old file survives a failure whole.
/// Data is flushed to disk before the rename, then the folder after it.
pub fn write_atomic_bytes(path: &Path, data: &[u8]) -> io::Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".techne-");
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
    file.write_all(data)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    #[cfg(unix)]
    sync_dir(dir);
    Ok(())
}

/// Every file and folder of the vault, skipping dot-entries (the config
/// folder, `.git`, `.trash` …) exactly like Obsidian does.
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

    /// The old file must survive whole when the write cannot happen: a plain
    /// file where the target folder should be makes `create_dir_all` fail
    /// before the temporary file is ever created.
    #[test]
    fn o_save_atomico_preserva_o_arquivo_antigo_e_nao_deixa_resto() {
        let d = tempfile::tempdir().unwrap();
        let note = d.path().join("nota.md");
        write_atomic(&note, "primeiro").unwrap();
        write_atomic(&note, "segundo").unwrap();
        assert_eq!(fs::read_to_string(&note).unwrap(), "segundo");

        let blocker = d.path().join("blocker");
        fs::write(&blocker, "conteúdo antigo").unwrap();
        let target = blocker.join("impossivel.md");
        assert!(write_atomic(&target, "novo").is_err());
        assert_eq!(fs::read_to_string(&blocker).unwrap(), "conteúdo antigo");

        let leftovers: Vec<_> = fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".techne-"))
            .collect();
        assert!(leftovers.is_empty(), "arquivos temporários: {leftovers:?}");
    }

    /// Bytes are the package's case: an invalid existing file is replaced in
    /// one rename, never read and rewritten by halves.
    #[test]
    fn bytes_atomicos_trocam_um_arquivo_invalido_inteiro() {
        let d = tempfile::tempdir().unwrap();
        let pkg = d.path().join("filme.tcinema");
        fs::write(&pkg, b"lixo antigo").unwrap();
        write_atomic_bytes(&pkg, b"PK\x03\x04novo").unwrap();
        assert_eq!(fs::read(&pkg).unwrap(), b"PK\x03\x04novo");
    }
}
