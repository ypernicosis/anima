//! The open vault: its files, the page index (from the core) and a watcher
//! that keeps both current.

use ateliet_core::dataview::Index;
use ateliet_core::vault as corevault;
use notify::Watcher;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

/// A folder of the explorer tree.
#[derive(Default, Debug, Clone)]
pub struct Folder {
    pub folders: BTreeMap<String, Folder>,
    /// file name → vault-relative path
    pub files: BTreeMap<String, String>,
}

pub struct Vault {
    pub root: PathBuf,
    pub name: String,
    pub files: Vec<corevault::Entry>,
    pub tree: Folder,
    pub index: Arc<RwLock<Index>>,
    /// Set by the indexing thread when the first build finishes.
    pub indexed: Arc<std::sync::atomic::AtomicBool>,
    changes: Receiver<Vec<String>>,
    changed_file: mpsc::Sender<PathBuf>,
    _watcher: Option<notify::RecommendedWatcher>,
}

fn build_tree(files: &[corevault::Entry]) -> Folder {
    let mut root = Folder::default();
    for e in files {
        let parts: Vec<&str> = e.path.split('/').collect();
        let mut node = &mut root;
        let last = parts.len() - 1;
        for (i, part) in parts.iter().enumerate() {
            if i == last && !e.folder {
                node.files.insert(part.to_string(), e.path.clone());
            } else {
                node = node.folders.entry(part.to_string()).or_default();
            }
        }
    }
    root
}

impl Vault {
    pub fn open(root: &Path, ctx: eframe::egui::Context) -> Vault {
        let files = corevault::list(root);
        let tree = build_tree(&files);
        let index = Arc::new(RwLock::new(Index::empty(root)));
        let indexed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // watcher → batched vault-relative paths; the index is updated off the UI thread
        let (tx, rx) = mpsc::channel::<Vec<String>>();
        let (raw_tx, raw_rx) = mpsc::channel::<PathBuf>();
        let changed_file = raw_tx.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                if matches!(ev.kind, notify::EventKind::Access(_)) {
                    return;
                }
                for p in ev.paths {
                    let _ = raw_tx.send(p);
                }
            }
        })
        .ok()
        .and_then(|mut w| w.watch(root, notify::RecursiveMode::Recursive).ok().map(|_| w));
        {
            let (r, ix, done, c) = (root.to_path_buf(), index.clone(), indexed.clone(), ctx);
            // The tree walk above already has every entry and its metadata;
            // the index reuses it instead of walking the vault a second time.
            let entries = files.clone();
            std::thread::spawn(move || {
                // Subscribe first. Replay changes that arrive during the initial scan
                // after publishing it, so it cannot overwrite a newer watcher update.
                let started = Instant::now();
                let built = Index::build_from(&r, entries);
                eprintln!("[ateliet] indexed {} notes in {} ms", built.len(), started.elapsed().as_millis());
                *ix.write().unwrap() = built;
                done.store(true, std::sync::atomic::Ordering::SeqCst);
                c.request_repaint();
                while let Ok(first) = raw_rx.recv() {
                    let mut batch = vec![first];
                    let deadline = Instant::now() + Duration::from_millis(120);
                    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
                        match raw_rx.recv_timeout(left) {
                            Ok(p) => batch.push(p),
                            Err(mpsc::RecvTimeoutError::Timeout) => break,
                            Err(_) => return,
                        }
                    }
                    let mut rels: Vec<String> = batch.iter().map(|p| corevault::rel_path(&r, p)).filter(|r| !r.is_empty() && !r.split('/').any(|s| s.starts_with('.'))).collect();
                    rels.sort();
                    rels.dedup();
                    if rels.is_empty() {
                        continue;
                    }
                    ix.write().unwrap().update(&rels);
                    if tx.send(rels).is_err() {
                        return;
                    }
                    c.request_repaint();
                }
            });
        }
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| root.to_string_lossy().into_owned());
        Vault { root: root.to_path_buf(), name, files, tree, index, indexed, changes: rx, changed_file, _watcher: watcher }
    }

    /// Paths changed on disk since the last call (the file list is refreshed when there are any).
    pub fn poll_changes(&mut self) -> Vec<String> {
        let mut all = Vec::new();
        while let Ok(r) = self.changes.try_recv() {
            all.extend(r);
        }
        if !all.is_empty() {
            all.sort();
            all.dedup();
            self.refresh_files(&all);
        }
        all
    }

    fn refresh_files(&mut self, changed: &[String]) {
        // Overwriting a note changes only its metadata. Walking the entire vault
        // here used to stall the UI after each autosave, even with the tree closed.
        let mut stats: BTreeMap<_, _> = changed.iter()
            .map(|path| (path.as_str(), corevault::stat(&self.abs(path))))
            .collect();
        let mut structural = false;
        for entry in &mut self.files {
            if let Some(stat) = stats.remove(entry.path.as_str()) {
                match stat {
                    Some(stat) if !entry.folder && stat.kind == "file" => {
                        entry.size = stat.size;
                        entry.mtime = stat.mtime;
                        entry.ctime = stat.ctime;
                    }
                    _ => { structural = true; break; }
                }
            }
            if stats.is_empty() { break; }
        }
        // A new entry, removal, directory move or type change can affect a subtree.
        if structural || stats.values().any(Option::is_some) {
            self.rescan();
        }
    }

    pub fn rescan(&mut self) {
        self.files = corevault::list(&self.root);
        self.tree = build_tree(&self.files);
    }

    pub fn abs(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn markdown_files(&self) -> impl Iterator<Item = &corevault::Entry> {
        self.files.iter().filter(|e| !e.folder && e.path.to_lowercase().ends_with(".md"))
    }

    /// Resolve a link target to a vault path (Obsidian's rules, from the index).
    pub fn resolve(&self, link: &str, source: &str) -> Option<String> {
        let target = link.split('#').next().unwrap_or(link);
        if target.is_empty() {
            return Some(source.to_string());
        }
        if let Some(p) = self.index.read().ok().and_then(|ix| ix.resolve(target, source)) {
            return Some(p);
        }
        // before the index is ready: by exact path or file name
        let lower = target.to_lowercase();
        self.files
            .iter()
            .filter(|e| !e.folder)
            .find(|e| {
                let p = e.path.to_lowercase();
                p == lower || p == format!("{lower}.md") || p.rsplit('/').next() == Some(&lower) || p.rsplit('/').next() == Some(&format!("{lower}.md"))
            })
            .map(|e| e.path.clone())
    }

    /// A free path `base.ext`, `base 1.ext`, …
    pub fn available_path(&self, base: &str, ext: &str) -> String {
        let mut p = format!("{base}.{ext}");
        let mut n = 1;
        while self.abs(&p).exists() {
            p = format!("{base} {n}.{ext}");
            n += 1;
        }
        p
    }

    /// Write a note, creating folders; atomic (temp file + rename).
    pub fn write(&self, rel: &str, text: &str) -> std::io::Result<()> {
        let abs = self.abs(rel);
        corevault::write_atomic(&abs, text)?;
        // Also works if the system watcher is unavailable or coalesces events.
        let _ = self.changed_file.send(abs);
        Ok(())
    }
}

/// A vault-relative name Windows cannot store. The check only applies there:
/// on macOS and Linux these names are legal, but a vault that may travel
/// between systems is better kept portable.
pub fn name_problem(path: &str) -> Option<String> {
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
    #[cfg(windows)]
    {
        for part in path.split('/') {
            if part.is_empty() {
                continue;
            }
            if let Some(c) = part.chars().find(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')) {
                return Some(format!("O Windows não aceita o caractere \"{c}\" em nomes de arquivo."));
            }
            if part.ends_with('.') || part.ends_with(' ') {
                return Some("O Windows não aceita nome terminado em ponto ou espaço.".into());
            }
            let stem = part.split('.').next().unwrap_or(part).trim().to_ascii_uppercase();
            let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit());
            if reserved {
                return Some(format!("\"{stem}\" é um nome reservado do Windows."));
            }
        }
        None
    }
}

/// Last path segment without `.md`.
pub fn basename(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

pub fn parent(path: &str) -> &str {
    path.rfind('/').map(|i| &path[..i]).unwrap_or("")
}
