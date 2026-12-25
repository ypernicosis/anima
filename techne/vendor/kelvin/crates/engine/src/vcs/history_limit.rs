// Port of KiCad 10.0.8 common/local_history.cpp LOCAL_HISTORY::EnforceSizeLimit and compactRepository. The pack
// builder of libgit2 becomes `git repack` for the compaction and a local `git fetch` of the rewritten commits into
// the new repository for the trimmed history.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::local_history::{HistoryLock, LocalHistory};
use super::{Git, VcsError};

#[derive(Debug, Clone)]
pub(super) struct Signature {
    pub name: String,
    pub email: String,
    pub when: String,
}

impl Signature {
    fn parse(line: &str) -> Option<Signature> {
        let (name, rest) = line.split_once('<')?;
        let (email, when) = rest.split_once('>')?;
        Some(Signature { name: name.trim_end().to_string(), email: email.to_string(), when: when.trim().to_string() })
    }

    pub(super) fn environment(&self, prefix: &str) -> [(String, String); 3] {
        [(format!("{prefix}_NAME"), self.name.clone()), (format!("{prefix}_EMAIL"), self.email.clone()), (format!("{prefix}_DATE"), self.when.clone())]
    }
}

#[derive(Debug, Clone)]
pub(super) struct RawCommit {
    pub tree: String,
    pub parents: Vec<String>,
    pub author: Signature,
    pub committer: Signature,
    pub message: String,
}

pub(super) fn read_commit(git: &Git, oid: &str) -> Option<RawCommit> {
    let text = git.try_run(&["cat-file", "commit", oid])?;
    let (headers, message) = text.split_once("\n\n").unwrap_or((&text, ""));
    let (mut tree, mut parents, mut author, mut committer) = (None, Vec::new(), None, None);
    for line in headers.lines() {
        match line.split_once(' ') {
            Some(("tree", value)) => tree = Some(value.to_string()),
            Some(("parent", value)) => parents.push(value.to_string()),
            Some(("author", value)) => author = Signature::parse(value),
            Some(("committer", value)) => committer = Signature::parse(value),
            _ => {}
        }
    }
    Some(RawCommit { tree: tree?, parents, author: author?, committer: committer?, message: message.to_string() })
}

pub(super) fn write_commit(git: &Git, commit: &RawCommit, parent: Option<&str>, message: &str) -> Result<String, VcsError> {
    let mut args = vec!["commit-tree", commit.tree.as_str()];
    if let Some(parent) = parent {
        args.extend(["-p", parent]);
    }
    let environment: Vec<(String, String)> = commit.author.environment("GIT_AUTHOR").into_iter().chain(commit.committer.environment("GIT_COMMITTER")).collect();
    let environment: Vec<(&str, &str)> = environment.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
    git.run_with(&args, &environment, message.as_bytes(), None).map(|oid| oid.trim().to_string())
}

pub(super) fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => dir_size(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map(|meta| meta.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

fn compact(git: &Git) {
    let _ = git.run(&["repack", "-a", "-d", "-q"]);
    let _ = git.run(&["prune", "--expire=now"]);
}

fn new_blob_bytes(git: &Git, commit: &str, seen: &mut HashSet<String>) -> u64 {
    let Some(listing) = git.try_run(&["ls-tree", "-r", "-l", "-z", commit]) else { return 0 };
    listing
        .split('\0')
        .filter_map(|record| {
            let (meta, _) = record.split_once('\t')?;
            let mut fields = meta.split_whitespace();
            let (_mode, kind, oid, size) = (fields.next()?, fields.next()?, fields.next()?, fields.next()?);
            (kind == "blob" && seen.insert(oid.to_string())).then(|| size.parse::<u64>().unwrap_or(0))
        })
        .sum()
}

impl LocalHistory {
    pub fn enforce_size_limit(&self, max_bytes: u64) -> bool {
        if max_bytes == 0 {
            return false;
        }
        if !self.history.is_dir() {
            #[cfg(windows)]
            let Ok(_guard) = HistoryLock::for_recovery(&self.history) else { return false };
            if !self.history.is_dir() {
                self.recover_interrupted_swap();
            }
        }
        let Ok(lock) = HistoryLock::acquire(&self.history) else { return false };
        self.recover_interrupted_swap();
        if dir_size(&self.history) <= max_bytes {
            return true;
        }
        compact(&self.git);
        let current = dir_size(&self.history);
        let target = max_bytes / 4 * 3;
        if current <= target {
            return true;
        }
        let Some(listing) = self.git.try_run(&["rev-list", "HEAD"]) else { return false };
        let commits: Vec<String> = listing.lines().map(str::to_string).collect();
        if commits.is_empty() {
            return true;
        }
        let copy_bytes = current.saturating_sub(dir_size(&self.history.join(".git")));
        let budget = target.saturating_sub(copy_bytes);
        let mut seen = HashSet::new();
        let mut kept_bytes = 0;
        let mut keep: Vec<String> = Vec::new();
        for commit in &commits {
            let added = new_blob_bytes(&self.git, commit, &mut seen);
            if keep.is_empty() || kept_bytes + added <= budget {
                keep.push(commit.clone());
                kept_bytes += added;
            } else {
                break;
            }
        }
        let mut tags = Vec::new();
        for name in self.git.try_run(&["tag", "--list"]).unwrap_or_default().lines() {
            if !(name.starts_with("Save_") || name.starts_with("Last_Save_")) {
                continue;
            }
            if let Some(target) = self.git.try_run(&["rev-parse", "--verify", "-q", &format!("refs/tags/{name}^{{commit}}")]) {
                let target = target.trim().to_string();
                if !keep.contains(&target) {
                    keep.push(target.clone());
                }
                tags.push((name.to_string(), target));
            }
        }
        let trim = self.swap_path("_trim");
        let _ = crate::fs_retry::remove_dir_all(&trim);
        if std::fs::create_dir_all(&trim).is_err() {
            return false;
        }
        match self.rebuild(&keep, &tags, &trim) {
            Some(()) => {}
            None => {
                let _ = crate::fs_retry::remove_dir_all(&trim);
                return false;
            }
        }
        let old = self.swap_path("_old");
        let Ok(_swap) = lock.into_swap_guard(&self.history) else {
            let _ = crate::fs_retry::remove_dir_all(&trim);
            return false;
        };
        if crate::fs_retry::rename(&self.history, &old).is_err() {
            let _ = crate::fs_retry::remove_dir_all(&trim);
            return false;
        }
        if crate::fs_retry::rename(&trim, &self.history).is_err() {
            let _ = crate::fs_retry::rename(&old, &self.history);
            let _ = crate::fs_retry::remove_dir_all(&trim);
            return false;
        }
        let _ = crate::fs_retry::remove_dir_all(&old);
        true
    }

    fn swap_path(&self, suffix: &str) -> PathBuf {
        PathBuf::from(format!("{}{suffix}", self.history.display()))
    }

    fn recover_interrupted_swap(&self) {
        let old = self.swap_path("_old");
        if !self.history.is_dir() && old.is_dir() {
            let _ = crate::fs_retry::rename(&old, &self.history);
        }
        for leftover in [old, self.swap_path("_trim")] {
            if leftover.exists() && self.history.is_dir() {
                let _ = crate::fs_retry::remove_dir_all(&leftover);
            }
        }
    }

    fn rebuild(&self, keep: &[String], tags: &[(String, String)], trim: &Path) -> Option<()> {
        let new_git = Git::new(trim);
        new_git.run(&["init", "-q"]).ok()?;
        new_git.run(&["config", "core.autocrlf", "false"]).ok()?;
        let mut parent: Option<String> = None;
        let mut mapping: Vec<(&String, String)> = Vec::new();
        for original in keep.iter().rev() {
            let commit = read_commit(&self.git, original)?;
            let rewritten = write_commit(&self.git, &commit, parent.as_deref(), &commit.message).ok()?;
            mapping.push((original, rewritten.clone()));
            parent = Some(rewritten);
        }
        let newest = parent?;
        self.git.run(&["update-ref", "refs/kelvin-trim", &newest]).ok()?;
        let branch = new_git.run(&["symbolic-ref", "HEAD"]).ok()?.trim().to_string();
        let source = self.history.join(".git");
        let refspec = format!("refs/kelvin-trim:{branch}");
        new_git.run(&["-c", "transfer.unpackLimit=1", "fetch", "-q", "--no-tags", "--update-head-ok", &source.to_string_lossy(), &refspec]).ok()?;
        let _ = self.git.run(&["update-ref", "-d", "refs/kelvin-trim"]);
        new_git.run(&["read-tree", "HEAD"]).ok()?;
        for (name, target) in tags {
            if let Some((_, rewritten)) = mapping.iter().find(|(original, _)| *original == target) {
                new_git.run(&["update-ref", &format!("refs/tags/{name}"), rewritten]).ok()?;
            }
        }
        Some(())
    }
}
