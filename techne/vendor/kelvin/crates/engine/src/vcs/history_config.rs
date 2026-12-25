// Port of KiCad 10.0.8 CommonSettings::AutosaveUsesLocalHistory and of SETTINGS_MANAGER::projectKeySuffix,
// GetLocalHistoryDirForPath, and GetAutosaveRootForProject from common/settings/settings_manager.cpp.

use std::path::{Path, PathBuf};

use super::local_history::is_project_file;
use super::sha256::hash256_hex_string;
use crate::project::user_settings_dir;
use crate::settings::common_settings::new_common_settings;
use crate::settings::settings_manager::{Platform, calculate_user_settings_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupLocation {
    ProjectDir,
    UserDir,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryConfig {
    pub enabled: bool,
    pub backup_enabled: bool,
    pub location: BackupLocation,
    pub user_settings: PathBuf,
}

impl Default for HistoryConfig {
    fn default() -> HistoryConfig {
        let env = |name: &str| std::env::var(name).ok();
        HistoryConfig { enabled: true, backup_enabled: true, location: BackupLocation::ProjectDir, user_settings: calculate_user_settings_path(Platform::current(), &env, true, true) }
    }
}

impl HistoryConfig {
    pub fn for_agent(directory: &Path) -> HistoryConfig {
        let mut config = Self::load();
        if config.enabled && !super::local_history::is_project_directory(directory) {
            config.enabled = false;
            config.location = BackupLocation::UserDir;
            config.user_settings = config.user_settings.join("agent-drafts").join(hash256_hex_string(directory.to_string_lossy().as_bytes()));
        }
        config
    }

    pub fn load() -> HistoryConfig {
        let mut common = new_common_settings();
        let _ = common.load_from_file(user_settings_dir().as_deref());
        let values = &common.values;
        HistoryConfig::from_settings(values.auto_backup_enabled, values.auto_backup_format, values.auto_backup_location, HistoryConfig::default().user_settings)
    }

    pub fn from_settings(backup_enabled: bool, format: i32, location: i32, user_settings: PathBuf) -> HistoryConfig {
        HistoryConfig {
            enabled: backup_enabled && format == 0,
            backup_enabled,
            location: if location == 0 { BackupLocation::ProjectDir } else { BackupLocation::UserDir },
            user_settings,
        }
    }
}

pub fn project_key_suffix(project: &Path) -> String {
    let Some(file) = std::fs::read_dir(project).ok().and_then(|entries| {
        let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(|path| path.is_file() && is_project_file(path)).collect();
        files.sort();
        files.into_iter().next()
    }) else {
        return String::new();
    };
    let name = file.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let hash = hash256_hex_string(file.to_string_lossy().as_bytes());
    format!("{name}-{}", &hash[..12])
}

pub fn local_history_dir(config: &HistoryConfig, project: &Path) -> PathBuf {
    match config.location {
        BackupLocation::ProjectDir => project.join(".history"),
        BackupLocation::UserDir => {
            let root = config.user_settings.join("local_history");
            match project_key_suffix(project) {
                key if key.is_empty() => root,
                key => root.join(key),
            }
        }
    }
}

pub fn autosave_root(config: &HistoryConfig, project: &Path) -> PathBuf {
    match config.location {
        BackupLocation::ProjectDir => project.to_path_buf(),
        BackupLocation::UserDir => {
            let root = config.user_settings.join("autosave");
            match project_key_suffix(project) {
                key if key.is_empty() => root,
                key => root.join(key),
            }
        }
    }
}
