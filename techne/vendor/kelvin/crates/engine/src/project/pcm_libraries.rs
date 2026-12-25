// Port of KiCad 10.0.8 common/libraries/library_manager.cpp: PCM_LIB_TRAVERSER, the PCM scans of LIBRARY_MANAGER::LoadGlobalTables, and LIBRARY_MANAGER::IsPcmManagedRow.

use std::fs;
use std::path::{Path, PathBuf};

use super::env_vars::{Environment, is_versioned_env_var, versioned_env_var_name};
use super::library_table::{LibraryTable, LibraryTableError, LibraryTableRow, LibraryTableType};
use super::pcm::third_party_path;
use crate::settings::kicad_settings::new_kicad_settings;

const ADDED_BY_PCM: &str = "Added by Plugin and Content Manager";

struct Content {
    table_type: LibraryTableType,
    table_file: &'static str,
    category: &'static str,
    extension: &'static str,
    is_directory: bool,
}

const CONTENT: [Content; 3] = [
    Content { table_type: LibraryTableType::Symbol, table_file: "sym-lib-table", category: "symbols", extension: ".kicad_sym", is_directory: false },
    Content { table_type: LibraryTableType::Footprint, table_file: "fp-lib-table", category: "footprints", extension: ".pretty", is_directory: true },
    Content {
        table_type: LibraryTableType::DesignBlock,
        table_file: "design-block-lib-table",
        category: "design_blocks",
        extension: ".kicad_blocks",
        is_directory: true,
    },
];

pub fn is_pcm_managed_row(row: &LibraryTableRow) -> bool {
    let Some(rest) = row.uri.strip_prefix("${") else { return false };
    let Some(end) = rest.find('}') else { return false };
    if end == 0 || !is_versioned_env_var(&rest[..end], "3RD_PARTY") {
        return false;
    }
    let Some(path) = rest[end + 1..].strip_prefix('/') else { return false };
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() < 3 || parts.iter().any(|part| part.is_empty()) {
        return false;
    }
    let leaf = parts[parts.len() - 1];
    CONTENT.iter().any(|content| content.category == parts[0] && leaf.len() > content.extension.len() && leaf.ends_with(content.extension))
}

struct Found {
    content: &'static Content,
    parts: Vec<String>,
}

fn scan(directory: &Path, relative: &mut Vec<String>, found: &mut Vec<Found>) {
    let Ok(entries) = fs::read_dir(directory) else { return };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path())).collect();
    entries.sort();
    let (directories, files): (Vec<_>, Vec<_>) = entries.into_iter().partition(|(_, path)| path.is_dir());
    for (name, _) in &files {
        relative.push(name.clone());
        if let Some(content) = CONTENT.iter().find(|content| !content.is_directory && content.category == relative[0]) {
            if relative.len() >= 3 && name.len() > content.extension.len() && name.ends_with(content.extension) {
                found.push(Found { content, parts: relative.clone() });
            }
        }
        relative.pop();
    }
    for (name, path) in &directories {
        relative.push(name.clone());
        if let Some(content) = CONTENT.iter().find(|content| content.is_directory && content.category == relative[0]) {
            if relative.len() >= 3 && name.ends_with(content.extension) {
                found.push(Found { content, parts: relative.clone() });
            }
        }
        scan(path, relative, found);
        relative.pop();
    }
}

fn add_row_if_necessary(table: &mut LibraryTable, found: &Found, prefix: &str) -> bool {
    let uri = format!("${{{}}}/{}", versioned_env_var_name("3RD_PARTY"), found.parts.join("/"));
    if table.rows.iter().any(|row| row.uri == uri) {
        return false;
    }
    let leaf = &found.parts[found.parts.len() - 1];
    let name = &leaf[..leaf.len() - found.content.extension.len()];
    let mut nickname = format!("{prefix}{name}");
    let mut increment = 1;
    while table.row(&nickname).is_some() {
        nickname = format!("{prefix}{name}_{increment}");
        increment += 1;
    }
    table.rows.push(LibraryTableRow {
        nickname,
        library_type: "KiCad".to_string(),
        uri,
        description: ADDED_BY_PCM.to_string(),
        ..LibraryTableRow::default()
    });
    true
}

fn remove_missing_libraries(table: &mut LibraryTable, environment: &Environment, base_dir: &Path) -> bool {
    let before = table.rows.len();
    table.rows.retain(|row| !is_pcm_managed_row(row) || row.resolved_uri(environment, base_dir).exists());
    table.rows.len() != before
}

pub fn update_global_tables(settings_dir: &Path, environment: &Environment, auto_add: bool, auto_remove: bool, prefix: &str) -> Vec<(PathBuf, LibraryTableError)> {
    let Some(third_party) = third_party_path(environment) else { return Vec::new() };
    let mut tables: Vec<(&'static Content, LibraryTable, bool)> = CONTENT
        .iter()
        .filter_map(|content| LibraryTable::read(&settings_dir.join(content.table_file), content.table_type).ok().map(|table| (content, table, false)))
        .collect();
    if auto_add && third_party.is_dir() {
        let mut found = Vec::new();
        scan(&third_party, &mut Vec::new(), &mut found);
        for item in &found {
            if let Some((_, table, modified)) = tables.iter_mut().find(|(content, _, _)| std::ptr::eq(*content, item.content)) {
                *modified |= add_row_if_necessary(table, item, prefix);
            }
        }
    }
    if auto_remove {
        for (_, table, modified) in &mut tables {
            *modified |= remove_missing_libraries(table, environment, settings_dir);
        }
    }
    let mut failures = Vec::new();
    for (content, table, _) in tables.iter().filter(|(_, _, modified)| *modified) {
        let path = settings_dir.join(content.table_file);
        if let Err(error) = crate::atomic_file::write_text(&path, &table.write()) {
            failures.push((path.clone(), LibraryTableError::Io(format!("{}: {error}", path.display()))));
        }
    }
    failures
}

pub fn load_global_tables(settings_dir: &Path, environment: &Environment) -> Vec<(PathBuf, LibraryTableError)> {
    let mut settings = new_kicad_settings();
    let _ = settings.load_from_file(Some(settings_dir));
    let values = &settings.values;
    update_global_tables(settings_dir, environment, values.pcm_lib_auto_add, values.pcm_lib_auto_remove, &values.pcm_lib_prefix)
}
