// Port of KiCad 10.0.8 common/startwizard/startwizard_provider_settings.cpp, startwizard_provider_libraries.cpp and startwizard_provider_privacy.cpp (the decisions of the three pages, without the panels), and of the global library table functions of common/libraries/library_manager.cpp.

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

use super::env_vars::{Environment, versioned_env_var_name};
use super::library_table::{LibraryTable, LibraryTableRow, LibraryTableType};
use crate::settings::common_settings::new_common_settings;
use crate::settings::kicad_settings::new_kicad_settings;
use crate::settings::settings_manager::{KICAD_CONFIG_DIR, Platform, SettingsManager};

pub const TABLE_TYPES: [LibraryTableType; 3] = [LibraryTableType::Symbol, LibraryTableType::Footprint, LibraryTableType::DesignBlock];
const CHAINED_ROW_TYPE: &str = "Table";
const CHAINED_ROW_NICKNAME: &str = "KiCad";
const CHAINED_ROW_DESCRIPTION: &str = "KiCad Default Libraries";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibrariesMode {
    UseDefaults,
    Import,
}

pub fn table_file_name(table_type: LibraryTableType) -> &'static str {
    match table_type {
        LibraryTableType::Symbol => "sym-lib-table",
        LibraryTableType::Footprint => "fp-lib-table",
        LibraryTableType::DesignBlock => "design-block-lib-table",
    }
}

pub fn default_global_table_path(settings_dir: &Path, table_type: LibraryTableType) -> PathBuf {
    settings_dir.join(table_file_name(table_type))
}

pub fn stock_table_path(environment: &Environment, table_type: LibraryTableType) -> PathBuf {
    let templates = environment.get(&versioned_env_var_name("TEMPLATE_DIR")).map(PathBuf::from).unwrap_or_default();
    templates.join(table_file_name(table_type))
}

pub fn is_table_valid(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| text.len() <= 1 || LibraryTable::parse(&text).is_ok())
}

pub fn invalid_global_tables(settings_dir: &Path) -> Vec<LibraryTableType> {
    TABLE_TYPES.into_iter().filter(|table_type| !is_table_valid(&default_global_table_path(settings_dir, *table_type))).collect()
}

fn chained_row(uri: &str) -> LibraryTableRow {
    LibraryTableRow { nickname: CHAINED_ROW_NICKNAME.to_owned(), library_type: CHAINED_ROW_TYPE.to_owned(), uri: uri.to_owned(), description: CHAINED_ROW_DESCRIPTION.to_owned(), ..LibraryTableRow::default() }
}

pub fn create_global_table(settings_dir: &Path, environment: &Environment, table_type: LibraryTableType, populate_default_libraries: bool) -> bool {
    let mut table = LibraryTable { table_type, version: None, rows: Vec::new() };
    if populate_default_libraries {
        table.rows.push(chained_row(&stock_table_path(environment, table_type).to_string_lossy()));
    }
    fs::create_dir_all(settings_dir).is_ok() && crate::atomic_file::write_text(&default_global_table_path(settings_dir, table_type), &table.write()).is_ok()
}

fn wildcard_matches(mask: &str, text: &str) -> bool {
    let mask: Vec<char> = mask.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut m, mut t, mut star, mut mark) = (0, 0, None, 0);
    while t < text.len() {
        if m < mask.len() && mask[m] == '*' {
            star = Some(m);
            mark = t;
            m += 1;
        } else if m < mask.len() && (mask[m] == '?' || mask[m] == text[t]) {
            m += 1;
            t += 1;
        } else if let Some(at) = star {
            m = at + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    mask[m..].iter().all(|c| *c == '*')
}

fn built_in_pattern(table_type: LibraryTableType) -> Regex {
    let pattern = if table_type == LibraryTableType::Symbol { r"^\$\{KICAD\d+_SYMBOL_DIR\}" } else { r"^\$\{KICAD\d+_FOOTPRINT_DIR\}" };
    Regex::new(pattern).expect("the pattern is valid")
}

pub(super) fn own_rows(table: &LibraryTable) -> impl Iterator<Item = &LibraryTableRow> {
    let built_in = built_in_pattern(table.table_type);
    table.rows.iter().filter(move |row| row.library_type != CHAINED_ROW_TYPE && !built_in.is_match(&row.uri))
}

pub fn migrate_built_in_libraries(table: &mut LibraryTable, stock_path: &str, stock_path_valid: bool) -> bool {
    let built_in = built_in_pattern(table.table_type);
    let mut insert_stock = false;
    let mut have_chained = false;
    let mut chained_repointed = false;
    let mut to_remove: Vec<String> = Vec::new();
    for row in &mut table.rows {
        if built_in.is_match(&row.uri) {
            to_remove.push(row.uri.clone());
            insert_stock = true;
        } else if row.library_type == CHAINED_ROW_TYPE && row.nickname == CHAINED_ROW_NICKNAME {
            have_chained = true;
            let already_latest = wildcard_matches(&row.uri, stock_path);
            let working_elsewhere = is_table_valid(Path::new(&row.uri)) && !stock_path_valid;
            if !already_latest && !working_elsewhere {
                row.description = CHAINED_ROW_DESCRIPTION.to_owned();
                row.uri = stock_path.to_owned();
                chained_repointed = true;
            }
        }
    }
    table.rows.retain(|row| !to_remove.contains(&row.uri));
    if have_chained {
        insert_stock = false;
    }
    if insert_stock {
        table.rows.insert(0, chained_row(stock_path));
    }
    !to_remove.is_empty() || insert_stock || chained_repointed
}

pub fn finish_libraries(settings_dir: &Path, environment: &Environment, mode: LibrariesMode) -> Vec<String> {
    let mut failures = Vec::new();
    if mode == LibrariesMode::Import {
        for table_type in [LibraryTableType::Symbol, LibraryTableType::Footprint] {
            let table_path = default_global_table_path(settings_dir, table_type);
            let stock_path = stock_table_path(environment, table_type);
            let Ok(mut table) = LibraryTable::read(&table_path, table_type) else { continue };
            if is_table_valid(&table_path) && migrate_built_in_libraries(&mut table, &stock_path.to_string_lossy(), is_table_valid(&stock_path)) {
                if let Err(error) = crate::atomic_file::write_text(&table_path, &table.write()) {
                    failures.push(format!("{}: {error}", table_path.display()));
                }
            }
        }
    }
    failures.extend(create_missing_tables(settings_dir, environment, mode == LibrariesMode::UseDefaults));
    failures
}

pub fn apply_library_defaults(settings_dir: &Path, environment: &Environment) -> Vec<String> {
    create_missing_tables(settings_dir, environment, true)
}

fn create_missing_tables(settings_dir: &Path, environment: &Environment, populate_default_libraries: bool) -> Vec<String> {
    invalid_global_tables(settings_dir)
        .into_iter()
        .filter(|&table_type| !create_global_table(settings_dir, environment, table_type, populate_default_libraries))
        .map(|table_type| format!("{} could not be written", default_global_table_path(settings_dir, table_type).display()))
        .collect()
}

pub fn settings_need_user_input(settings_dir: &Path) -> bool {
    !SettingsManager::new(settings_dir.to_path_buf()).settings_directory_valid()
}

pub fn source_name(path: &Path) -> String {
    let version = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{} {version}", if is_kicad_source(path) { "KiCad" } else { "Kelvin" })
}

pub fn is_kicad_source(path: &Path) -> bool {
    path.parent().and_then(Path::file_name).is_some_and(|folder| folder == KICAD_CONFIG_DIR)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    pub present: Vec<PathBuf>,
    pub gone: usize,
}

pub fn recent_projects(settings_dir: &Path) -> Recent {
    let mut recent = Recent::default();
    let Ok(text) = fs::read_to_string(settings_dir.join("kicad.json")) else { return recent };
    let Ok(settings) = serde_json::from_str::<serde_json::Value>(&text) else { return recent };
    let history = settings.pointer("/system/file_history").and_then(serde_json::Value::as_array);
    for project in history.into_iter().flatten().filter_map(serde_json::Value::as_str).map(PathBuf::from) {
        match fs::metadata(&project) {
            Ok(file) if file.is_file() => recent.present.push(project),
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => recent.present.push(project),
            _ => recent.gone += 1,
        }
    }
    recent
}

pub fn installed_kicad() -> Option<PathBuf> {
    let places: &[&str] = match Platform::current() {
        Platform::Mac => &["/Applications/KiCad/KiCad.app", "/Applications/KiCad.app"],
        Platform::Windows => &["C:/Program Files/KiCad/10.0", "C:/Program Files/KiCad/9.0", "C:/Program Files/KiCad/8.0"],
        Platform::Unix => &["/usr/bin/kicad", "/usr/local/bin/kicad"],
    };
    places.iter().map(PathBuf::from).find(|place| place.exists())
}

pub fn apply_settings_defaults(settings_dir: &Path) {
    let _ = fs::create_dir_all(settings_dir);
    let mut common = new_common_settings();
    let _ = common.load_from_file(Some(settings_dir));
    common.save_to_file(Some(settings_dir), true);
}

pub fn finish_privacy(settings_dir: &Path, check_for_package_updates: bool) {
    let mut kicad = new_kicad_settings();
    let _ = kicad.load_from_file(Some(settings_dir));
    kicad.values.pcm_check_for_updates = check_for_package_updates;
    kicad.save_to_file(Some(settings_dir), false);
}
