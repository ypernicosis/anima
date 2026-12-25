// Port of KiCad 10.0.8 pcbnew/files.cpp (PCB_EDIT_FRAME::SavePcbFile and SavePcbCopy: the board file under another name, and the project files that go with it) and of common/settings/settings_manager.cpp (SaveProjectCopy).

use std::path::{Path, PathBuf};

use serde_json::json;

use super::{Engine, SaveError};
use crate::project::local_settings::LocalSettings;

pub fn ensure_extension(path: &Path, extension: &str) -> PathBuf {
    let name = path.to_string_lossy();
    match path.extension().map(|found| found.to_string_lossy().to_lowercase()) {
        Some(found) if found == extension => path.to_path_buf(),
        _ if name.ends_with('.') => PathBuf::from(format!("{name}{extension}")),
        _ => PathBuf::from(format!("{name}.{extension}")),
    }
}

pub fn ensure_board_extension(path: &Path) -> PathBuf {
    match path.extension().map(|extension| extension.to_string_lossy().to_lowercase()) {
        Some(extension) if extension == "brd" => path.with_extension("kicad_pcb"),
        _ => ensure_extension(path, "kicad_pcb"),
    }
}

impl Engine {
    pub fn save_all_but_board(&mut self) -> Result<Vec<PathBuf>, SaveError> {
        let held = self.modified.remove(&super::DocId::Board);
        let saved = self.save();
        if held {
            self.mark_unsaved(super::DocId::Board);
        }
        saved
    }

    pub fn save_all_but_schematic(&mut self) -> Result<Vec<PathBuf>, SaveError> {
        let held: Vec<super::DocId> = self.modified.iter().copied().filter(|doc| matches!(doc, super::DocId::Screen(_))).collect();
        for doc in &held {
            self.modified.remove(doc);
        }
        let saved = self.save();
        for doc in held {
            self.mark_unsaved(doc);
        }
        saved
    }

    pub fn save_board_copy(&self, path: &Path, create_project: bool) -> Result<Vec<PathBuf>, SaveError> {
        let target = ensure_board_extension(path);
        let io = |path: &Path, error| SaveError { path: path.to_path_buf(), error };
        crate::atomic_file::write_text(&target, &self.design.render(super::DocId::Board)).map_err(|error| io(&target, error))?;
        let mut written = vec![target.clone()];
        let project_file = target.with_extension("kicad_pro");
        if create_project && !project_file.exists() {
            written.extend(self.write_project_copy(&project_file)?);
        }
        let rules = target.with_extension("kicad_dru");
        if let (true, Some(current)) = (create_project && !rules.exists(), self.design.drc_rules_file().filter(|file| file.exists())) {
            std::fs::copy(&current, &rules).map_err(|error| io(&rules, error))?;
            written.push(rules);
        }
        Ok(written)
    }

    pub(super) fn write_project_copy(&self, project_file: &Path) -> Result<Vec<PathBuf>, SaveError> {
        let Some(project) = &self.project else { return Ok(Vec::new()) };
        let file_name = |path: &Path| json!(path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default());
        let mut file = project.file.clone();
        file.set("meta.filename", file_name(project_file));
        file.apply_defaults(self.design.board.is_some(), self.design.schematic.is_some());
        crate::atomic_file::write(project_file, file.write().as_bytes()).map_err(|error| SaveError { path: project_file.to_path_buf(), error })?;
        let mut written = vec![project_file.to_path_buf()];
        let local = project.path.with_extension("kicad_prl");
        if let Ok(text) = std::fs::read_to_string(&local)
            && let Ok(mut settings) = LocalSettings::parse(&text)
        {
            let target = project_file.with_extension("kicad_prl");
            settings.set("meta.filename", file_name(&target));
            crate::atomic_file::write(&target, settings.write().as_bytes()).map_err(|error| SaveError { path: target.clone(), error })?;
            written.push(target);
        }
        Ok(written)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = crate::test_ref::scratch(&format!("board-save-as-{name}"));
        dir
    }

    #[test]
    fn the_board_file_name_ends_in_kicad_pcb() {
        for (given, wanted) in [("a", "a.kicad_pcb"), ("a.", "a.kicad_pcb"), ("a.brd", "a.kicad_pcb"), ("a.kicad_pcb", "a.kicad_pcb"), ("v1.2", "v1.2.kicad_pcb"), ("A.KICAD_PCB", "A.KICAD_PCB")] {
            assert_eq!(ensure_board_extension(Path::new(given)), Path::new(wanted), "{given}");
        }
    }

    #[test]
    fn a_board_copy_holds_the_board_and_makes_a_project_that_names_itself() {
        let source = dir("source");
        std::fs::write(
            source.join("old.kicad_pcb"),
            "(kicad_pcb (version 20260206) (generator \"pcbnew\") (generator_version \"10.0\") (general (thickness 1.6) (legacy_teardrops no)) (paper \"A4\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (setup (pad_to_mask_clearance 0)))\n",
        )
        .unwrap();
        std::fs::write(source.join("old.kicad_pro"), "{\n  \"meta\": {\n    \"filename\": \"old.kicad_pro\",\n    \"version\": 3\n  }\n}\n").unwrap();
        std::fs::write(source.join("old.kicad_dru"), "(version 1)\n").unwrap();
        let engine = Engine::open(&source.join("old.kicad_pro")).unwrap();
        let target = dir("target");

        let written = engine.save_board_copy(&target.join("new"), true).unwrap();
        assert_eq!(written.len(), 3);
        assert_eq!(std::fs::read_to_string(target.join("new.kicad_pcb")).unwrap(), crate::richio::text_mode(&engine.design().render(super::super::DocId::Board)));
        assert!(std::fs::read_to_string(target.join("new.kicad_pro")).unwrap().contains("\"filename\": \"new.kicad_pro\""));
        assert_eq!(std::fs::read_to_string(target.join("new.kicad_dru")).unwrap(), "(version 1)\n");
        assert!(source.join("old.kicad_pro").exists() && std::fs::read_to_string(source.join("old.kicad_pro")).unwrap().contains("old.kicad_pro"));

        let alone = dir("alone");
        let written = engine.save_board_copy(&alone.join("only.kicad_pcb"), false).unwrap();
        assert_eq!(written, vec![alone.join("only.kicad_pcb")]);

        std::fs::write(target.join("new.kicad_pro"), "kept").unwrap();
        engine.save_board_copy(&target.join("new"), true).unwrap();
        assert_eq!(std::fs::read_to_string(target.join("new.kicad_pro")).unwrap(), "kept");
    }
}
