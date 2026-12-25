// Port of KiCad 10.0.8 kicad/import_proj.cpp (IMPORT_PROJ_HELPER::addLocalLibraries and joinSourceLibNicknames) with the
// MAIL_ADD_LOCAL_LIB handlers of eeschema/cross-probing.cpp and pcbnew/cross-probing.cpp.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::import::common::wx_log::WxLog;
use crate::project::library_table::{LibraryTableRow, LibraryTableType};

use super::project_import::{project_table, write_text};
use super::CommandError;

const SYMBOL_LIBRARY_TYPE: &str = "Altium";
const FOOTPRINT_LIBRARY_TYPE: &str = "Altium Designer";

fn file_stem(path: &Path) -> String {
    path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default()
}

pub(super) fn source_library_nicknames(paths: &BTreeSet<String>) -> Vec<String> {
    paths.iter().map(|path| file_stem(Path::new(path))).filter(|nickname| !nickname.is_empty()).collect()
}

fn is_project_local(kind: LibraryTableType, file: &Path, source_dir: &Path) -> bool {
    if kind == LibraryTableType::Symbol {
        file.to_string_lossy().starts_with(source_dir.to_string_lossy().as_ref())
    } else {
        !source_dir.as_os_str().is_empty() && file.strip_prefix(source_dir).is_ok()
    }
}

pub(super) fn add_local_libraries(
    kind: LibraryTableType,
    names: &BTreeSet<String>,
    source_dir: &Path,
    project_dir: &Path,
    log: &mut WxLog,
) -> Result<(), CommandError> {
    let (table_file, mut table) = project_table(project_dir, kind)?;
    let library_type = if kind == LibraryTableType::Symbol { SYMBOL_LIBRARY_TYPE } else { FOOTPRINT_LIBRARY_TYPE };
    let mut added = false;
    for name in names {
        let file = PathBuf::from(name);
        let Some(file_name) = file.file_name().map(|name| name.to_string_lossy().into_owned()) else { continue };
        let uri = if is_project_local(kind, &file, source_dir) {
            if !file.is_file() {
                continue;
            }
            let target = project_dir.join(&file_name);
            if file != target && !target.exists() {
                let copied = fs::copy(&file, &target);
                if copied.is_err() && kind == LibraryTableType::Footprint {
                    log.error(&format!("Error copying footprint library '{}'.", file.display()));
                    continue;
                }
            }
            format!("${{KIPRJMOD}}/{file_name}")
        } else {
            file.display().to_string()
        };
        let nickname = file_stem(&file);
        if table.row(&nickname).is_none() {
            table.rows.push(LibraryTableRow { nickname, library_type: library_type.to_string(), uri, ..LibraryTableRow::default() });
            added = true;
        }
    }
    if added {
        write_text(&table_file, &table.write())?;
    }
    Ok(())
}
