// Port of the branch functions of KiCad 10.0.8 common/git/libgit_backend.cpp (`SwitchToBranch`, `BranchExists`,
// `CreateBranch`) and of common/dialogs/git/dialog_git_switch.cpp (`GetBranches`).

use std::collections::BTreeMap;
use std::fmt;

use super::{Repo, VcsError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchError {
    BranchNotFound(String),
    CheckoutFailed(String),
    Error(String),
}

impl fmt::Display for SwitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (SwitchError::BranchNotFound(message) | SwitchError::CheckoutFailed(message) | SwitchError::Error(message)) = self;
        f.write_str(message)
    }
}

impl std::error::Error for SwitchError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchData {
    pub commit_string: String,
    pub last_updated: i64,
    pub is_remote: bool,
}

fn detail(error: &VcsError) -> String {
    match error {
        VcsError::Git { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

impl Repo {
    fn lookup_branch_reference(&self, name: &str) -> Option<String> {
        if name.is_empty() || name.starts_with('-') {
            return None;
        }
        let full = self.git().try_run(&["rev-parse", "--verify", "-q", "--symbolic-full-name", name])?;
        Some(full.trim().to_string()).filter(|full| !full.is_empty())
    }

    pub fn switch_branches(&self) -> BTreeMap<String, BranchData> {
        let format = "--format=%(refname)%00%(symref)%00%(objecttype)%00%(committerdate:unix)%00%(contents)%00";
        let Some(list) = self.git().try_run(&["for-each-ref", format, "refs/heads", "refs/remotes"]) else {
            return BTreeMap::new();
        };
        let fields: Vec<&str> = list.split('\0').collect();
        fields
            .chunks_exact(5)
            .filter_map(|record| {
                if !record[1].is_empty() || record[2] != "commit" {
                    return None;
                }
                let reference = record[0].trim_start_matches(['\r', '\n']);
                let (name, is_remote) = match (reference.strip_prefix("refs/heads/"), reference.strip_prefix("refs/remotes/")) {
                    (Some(name), _) => (name, false),
                    (None, Some(name)) => (name, true),
                    (None, None) => return None,
                };
                let data = BranchData { commit_string: record[4].to_string(), last_updated: record[3].parse().unwrap_or(0), is_remote };
                Some((name.to_string(), data))
            })
            .collect()
    }

    pub fn branch_exists(&self, name: &str) -> bool {
        self.lookup_branch_reference(name).is_some()
    }

    pub fn create_branch(&self, name: &str) -> Result<(), VcsError> {
        self.git().run(&["branch", "--no-track", "--", name, "HEAD"]).map(drop)
    }

    pub fn switch_to_branch(&self, name: &str) -> Result<(), SwitchError> {
        let Some(reference) = self.lookup_branch_reference(name) else {
            return Err(SwitchError::BranchNotFound(format!("Failed to lookup branch '{name}': the reference does not exist")));
        };
        let object = |suffix: &str| self.git().run(&["rev-parse", "--verify", &format!("{reference}^{{{suffix}}}")]).map(|oid| oid.trim().to_string());
        let (commit, tree) = match (object("commit"), object("tree")) {
            (Ok(commit), Ok(tree)) => (commit, tree),
            (Err(error), _) | (_, Err(error)) => {
                return Err(SwitchError::Error(format!("Failed to find branch head for '{name}': {}", detail(&error))));
            }
        };
        let base = if self.git().head_is_unborn() {
            self.git()
                .run_with(&["hash-object", "-t", "tree", "--stdin"], &[], b"", None)
                .map(|oid| oid.trim().to_string())
                .map_err(|error| SwitchError::Error(format!("Failed to switch to branch '{name}': {}", detail(&error))))?
        } else {
            "HEAD".to_string()
        };
        self.git()
            .run(&["read-tree", "-m", "-u", &base, &tree])
            .map_err(|error| SwitchError::CheckoutFailed(format!("Failed to switch to branch '{name}': {}", detail(&error))))?;
        let head_error = |error: VcsError| SwitchError::Error(format!("Failed to update HEAD reference for branch '{name}': {}", detail(&error)));
        if let Some(shorthand) = reference.strip_prefix("refs/remotes/") {
            let local = shorthand.split_once('/').map_or(shorthand, |(_, rest)| rest);
            let local_reference = format!("refs/heads/{local}");
            if !self.git().succeeds(&["rev-parse", "--verify", "-q", &local_reference]) {
                self.git()
                    .run(&["branch", "--no-track", "--", local, &commit])
                    .map_err(|error| SwitchError::Error(format!("Failed to create local branch '{local}': {}", detail(&error))))?;
                let _ = self.git().run(&["branch", &format!("--set-upstream-to={shorthand}"), local]);
            }
            self.git().run(&["symbolic-ref", "HEAD", &local_reference]).map(drop).map_err(head_error)
        } else if reference.starts_with("refs/heads/") {
            self.git().run(&["symbolic-ref", "HEAD", &reference]).map(drop).map_err(head_error)
        } else {
            self.git().run(&["update-ref", "--no-deref", "HEAD", &commit]).map(drop).map_err(head_error)
        }
    }
}
