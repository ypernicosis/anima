// Port of KiCad 10.0.8 common/settings/settings_manager.cpp (ClearFileHistory, ResetToDefaults) and common/dialogs/panel_maintenance.cpp (doClearDontShowAgain), over the settings files of one user settings directory.
// Forced by SettingsManager: KiCad walks the settings objects that the running programs registered; Kelvin has no registry, so each function names the settings files that KiCad registers for a user.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::bitmap2cmp_settings::new_bitmap2cmp_settings;
use super::color_settings::new_color_settings;
use super::common_settings::{CommonSettings, new_common_settings};
use super::cvpcb_settings::new_cvpcb_settings;
use super::eda_3d_viewer_settings::new_eda_3d_viewer_settings;
use super::eeschema_settings::new_eeschema_settings;
use super::footprint_editor_settings::new_footprint_editor_settings;
use super::gerbview_settings::new_gerbview_settings;
use super::json_settings::{JsonSettings, SettingsError, unreadable};
use super::kicad_settings::new_kicad_settings;
use super::params::Params;
use super::pcb_calculator_settings::new_pcb_calculator_settings;
use super::pcbnew_settings::new_pcbnew_settings;
use super::pl_editor_settings::new_pl_editor_settings;
use super::symbol_editor_settings::new_symbol_editor_settings;

pub const FILE_HISTORY: &str = "system.file_history";
const DO_NOT_SHOW_AGAIN: &str = "do_not_show_again";

fn existing<T: Params + Default>(new: fn() -> JsonSettings<T>, dir: &Path) -> Option<JsonSettings<T>> {
    let mut settings = new();
    match settings.load_from_file(Some(dir)) {
        Err(SettingsError::Missing(_)) => None,
        _ => Some(settings),
    }
}

pub fn unreadable_settings(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = [dir.to_path_buf(), dir.join("colors"), dir.join("toolbars")]
        .iter()
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "json") && fs::read(path).is_ok_and(|contents| unreadable(&contents)))
        .collect();
    found.sort();
    found
}

pub fn clear_file_history_of<T: Params + Default>(settings: &mut JsonSettings<T>) -> bool {
    if !settings.doc.contains(FILE_HISTORY) {
        return false;
    }
    settings.doc.set(FILE_HISTORY, json!([]));
    settings.load();
    true
}

fn clear_history_of<T: Params + Default>(new: fn() -> JsonSettings<T>, dir: &Path) {
    if let Some(mut settings) = existing(new, dir)
        && clear_file_history_of(&mut settings)
    {
        settings.save_to_file(Some(dir), true);
    }
}

pub fn clear_file_history(dir: &Path) {
    clear_history_of(new_common_settings, dir);
    clear_history_of(new_kicad_settings, dir);
    clear_history_of(new_eeschema_settings, dir);
    clear_history_of(new_symbol_editor_settings, dir);
    clear_history_of(new_pcbnew_settings, dir);
    clear_history_of(new_footprint_editor_settings, dir);
    clear_history_of(new_eda_3d_viewer_settings, dir);
    clear_history_of(new_gerbview_settings, dir);
    clear_history_of(new_pl_editor_settings, dir);
    clear_history_of(new_pcb_calculator_settings, dir);
    clear_history_of(new_cvpcb_settings, dir);
    clear_history_of(new_bitmap2cmp_settings, dir);
}

pub fn clear_do_not_show_again_of(settings: &mut JsonSettings<CommonSettings>) {
    let paths: Vec<String> = settings.doc.get_json(DO_NOT_SHOW_AGAIN).and_then(Value::as_object).map(|members| members.keys().map(|key| format!("{DO_NOT_SHOW_AGAIN}.{key}")).collect()).unwrap_or_default();
    for path in paths {
        settings.doc.set(&path, Value::Bool(false));
    }
    settings.load();
}

pub fn clear_do_not_show_again_values(common: &mut CommonSettings) {
    common.do_not_show_again_zone_fill_warning = false;
    common.do_not_show_again_env_var_overwrite_warning = false;
    common.do_not_show_again_scaled_3d_models_warning = false;
    common.do_not_show_again_data_collection_prompt = false;
    common.do_not_show_again_update_check_prompt = false;
    common.do_not_show_again_migrate_wrl_prompt = false;
}

pub fn clear_do_not_show_again(dir: &Path) {
    if let Some(mut settings) = existing(new_common_settings, dir) {
        clear_do_not_show_again_of(&mut settings);
        settings.save_to_file(Some(dir), true);
    }
}

fn clear_to_defaults<T: Params + Default>(settings: &mut JsonSettings<T>) {
    settings.doc.internals = Value::Null;
    settings.doc.original = Value::Null;
    settings.load();
    let filename = settings.full_filename();
    settings.doc.set("meta.filename", Value::String(filename));
}

fn reset_file<T: Params + Default>(new: fn() -> JsonSettings<T>, dir: &Path) {
    let Some(mut settings) = existing(new, dir) else { return };
    let history = settings.doc.get_json(FILE_HISTORY).cloned();
    clear_to_defaults(&mut settings);
    if let Some(history) = history {
        settings.doc.set(FILE_HISTORY, history);
        settings.load();
    }
    settings.save_to_file(Some(dir), true);
}

pub fn reset_to_defaults(dir: &Path) {
    reset_file(new_common_settings, dir);
    reset_file(new_kicad_settings, dir);
    reset_file(new_eeschema_settings, dir);
    reset_file(new_symbol_editor_settings, dir);
    reset_file(new_pcbnew_settings, dir);
    reset_file(new_footprint_editor_settings, dir);
    reset_file(new_eda_3d_viewer_settings, dir);
    reset_file(new_gerbview_settings, dir);
    reset_file(new_pl_editor_settings, dir);
    reset_file(new_pcb_calculator_settings, dir);
    reset_file(new_cvpcb_settings, dir);
    reset_file(new_bitmap2cmp_settings, dir);
    let colors = dir.join("colors");
    let Ok(entries) = fs::read_dir(&colors) else { return };
    let mut names: Vec<String> = entries.filter_map(Result::ok).map(|entry| entry.path()).filter(|path| path.is_file() && path.extension().is_some_and(|extension| extension == "json")).filter_map(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned())).collect();
    names.sort();
    for name in names {
        let mut theme = new_color_settings(&name, false);
        if theme.load_from_file(Some(&colors)).is_err() {
            continue;
        }
        clear_to_defaults(&mut theme);
        theme.save_to_file(Some(&colors), true);
    }
}
