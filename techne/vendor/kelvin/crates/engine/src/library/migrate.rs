// Port of KiCad 10.0.8 pcbnew/pcb_io/pcb_io_mgr.cpp, eeschema/sch_io/sch_io_mgr.cpp and common/design_block_io.cpp (ConvertLibrary), as the Migrate Libraries buttons of panel_fp_lib_table.cpp, panel_sym_lib_table.cpp and panel_design_block_lib_table.cpp call it.

use std::path::Path;

use crate::import::common::eeschema_jobs_handler::{self, SYMBOL_LIBRARY_PLUGINS};
use crate::import::common::pcbnew_jobs_handler::{self, LIBRARY_PLUGINS};
use crate::import::common::wx_log::WxLog;
use crate::pcb::export::Reporter;
use crate::sch::legacy_lib::LegacyLibCache;
use crate::sch::write_symbol_lib;

pub struct Migration {
    pub done: bool,
    pub messages: Vec<String>,
}

pub fn migrate_footprint_library(old_path: &Path, new_path: &Path) -> Migration {
    let plugin = LIBRARY_PLUGINS.iter().find(|plugin| (plugin.can_read_library)(old_path));
    let Some(plugin) = plugin else { return Migration { done: false, messages: vec![format!("No plugin reads '{}'.", old_path.display())] } };
    let mut reporter = Reporter::default();
    let done = pcbnew_jobs_handler::convert_library(plugin, old_path, new_path, &mut reporter);
    Migration { done, messages: reporter.messages.into_iter().map(|(_, message)| message.trim_end().to_owned()).collect() }
}

pub fn migrate_design_block_library(old_path: &Path, new_path: &Path) -> Migration {
    let readable = old_path.is_dir() && old_path.extension().is_some_and(|extension| extension == crate::design_block::LIBRARY_EXTENSION);
    if !readable {
        return Migration { done: false, messages: Vec::new() };
    }
    let copied = std::fs::create_dir_all(new_path).and_then(|()| {
        for entry in std::fs::read_dir(old_path)?.flatten() {
            let path = entry.path();
            if path.is_dir() && path.extension().is_some_and(|extension| extension == crate::design_block::BLOCK_EXTENSION) {
                copy_folder(&path, &new_path.join(entry.file_name()))?;
            }
        }
        Ok(())
    });
    Migration { done: copied.is_ok(), messages: Vec::new() }
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)?.flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

pub fn migrate_symbol_library(old_path: &Path, new_path: &Path) -> Migration {
    let legacy = old_path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("lib"));
    if legacy {
        let converted = LegacyLibCache::load(old_path).map_err(|error| error.to_string()).and_then(|cache| {
            crate::atomic_file::write_text(Path::new(&new_path), &write_symbol_lib(&cache.convert())).map_err(|error| error.to_string())
        });
        return match converted {
            Ok(()) => Migration { done: true, messages: Vec::new() },
            Err(message) => Migration { done: false, messages: vec![message] },
        };
    }
    let Some(plugin) = SYMBOL_LIBRARY_PLUGINS.iter().find(|plugin| (plugin.can_read_library)(old_path)) else {
        return Migration { done: false, messages: vec![format!("No plugin reads '{}'.", old_path.display())] };
    };
    let mut log = WxLog::default();
    let done = eeschema_jobs_handler::convert_library(plugin, old_path, new_path, &mut log);
    Migration { done, messages: log.lines }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_design_block_library_folder_is_copied_block_by_block_and_another_folder_is_refused() {
        let root = crate::test_ref::scratch("design-block-migrate");
        let old = root.join("old.kicad_blocks");
        std::fs::create_dir_all(old.join("a.kicad_block")).unwrap();
        std::fs::write(old.join("a.kicad_block").join("a.kicad_pcb"), "(kicad_pcb)").unwrap();
        std::fs::create_dir_all(old.join("note")).unwrap();
        let new = root.join("new").join("new.kicad_blocks");
        let migrated = migrate_design_block_library(&old, &new);
        assert!(migrated.done);
        assert_eq!(std::fs::read_to_string(new.join("a.kicad_block").join("a.kicad_pcb")).unwrap(), "(kicad_pcb)");
        assert!(!new.join("note").exists(), "a folder that is not a design block stays behind");
        assert!(!migrate_design_block_library(&root.join("new"), &root.join("other.kicad_blocks")).done);
        let _ = std::fs::remove_dir_all(&root);
    }
}
