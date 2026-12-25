use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::carry_over::{Ledger, Missing, Part, Parts, Problem, Report, bring_over, scan, undo};
use super::library_table::{LibraryTable, LibraryTableType};
use crate::settings::settings_manager::Platform;

const ALL: Parts = Parts { settings: true, keys: true, colours: true, libraries: true };
const HOTKEYS: &str = "# my keys\npcbnew.InteractiveRouter.SingleTrack\tQ\t\npcbnew.InteractiveRouter.DiffPair\tCtrl+Alt+Shift+D\t\ncommon.Control.zoomFitScreen\tCtrl+Alt+Shift+F\t\ncommon.Control.save\tCtrl+S\t\nnot.an.action\tZ\t\n";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn rows(keyword: &str, rows: &[(&str, &str)]) -> String {
    let rows: String = rows.iter().map(|(name, uri)| format!("(lib (name \"{name}\")(type \"KiCad\")(uri \"{uri}\")(options \"\")(descr \"\"))")).collect();
    format!("({keyword} (version 7) {rows})")
}

fn profile(folder: &Path) {
    let parts = folder.parent().unwrap().parent().unwrap().join("my-parts");
    write(&parts.join("mine.kicad_sym"), "x");
    let parts = parts.to_string_lossy().replace('\\', "/");
    let vars = serde_json::json!({ "MY_PARTS": parts, "VENDOR": "/nowhere", "KICAD8_SYMBOL_DIR": "/old", "KISYSMOD": "/old" });
    write(&folder.join("kicad_common.json"), &serde_json::json!({ "meta": { "version": 4 }, "environment": { "vars": vars } }).to_string());
    let project = folder.parent().unwrap().parent().unwrap().join("blinker/blinker.kicad_pro");
    write(&project, "{}");
    write(&folder.join("kicad.json"), &serde_json::json!({ "system": { "file_history": [project, "/gone/away.kicad_pro"] } }).to_string());
    write(&folder.join("pcbnew.json"), "{\"appearance\":{\"color_theme\":\"Work\"}}");
    write(&folder.join("eeschema.json"), "{}");
    write(&folder.join("colors/Work.json"), "{}");
    write(&folder.join("3d/lighting.json"), "{}");
    write(&folder.join("toolbars/pcbnew-toolbars.json"), "{}");
    write(&folder.join("installed_packages.json"), "{}");
    write(&folder.join("eeschema.hotkeys"), "shortcut");
    write(&folder.join("user.hotkeys"), HOTKEYS);
    write(&folder.join("sym-lib-table"), &rows("sym_lib_table", &[("Mine", "${MY_PARTS}/mine.kicad_sym"), ("Lost", "${NOT_SET_ANYWHERE}/x.kicad_sym")]));
    write(&folder.join("fp-lib-table"), &rows("fp_lib_table", &[("Gone", "/gone/foot.pretty")]));
    write(&folder.join("design-block-lib-table"), "(design_block_lib_table (version 7))");
}

fn folders(name: &str) -> (PathBuf, PathBuf) {
    let root = crate::test_ref::scratch(name);
    let source = root.join("kicad/9.0");
    profile(&source);
    (source, root.join("kelvin/10.0"))
}

fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![root.to_path_buf()];
    while let Some(folder) = open.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                found.insert(format!("{name}/"), Vec::new());
                open.push(path);
            } else {
                found.insert(name, fs::read(path).unwrap());
            }
        }
    }
    found
}

fn files(root: &Path) -> Vec<String> {
    tree(root).into_keys().filter(|name| !name.ends_with('/') && !name.starts_with("carry-over")).collect()
}

fn variables(folder: &Path) -> Vec<String> {
    let common: serde_json::Value = serde_json::from_str(&fs::read_to_string(folder.join("kicad_common.json")).unwrap()).unwrap();
    common.pointer("/environment/vars").and_then(serde_json::Value::as_object).map(|vars| vars.keys().cloned().collect()).unwrap_or_default()
}

fn clean(report: &Report) {
    assert!(report.failed.is_empty() && report.library_failures.is_empty(), "{report:?}");
}

#[test]
fn all_four_parts_write_what_kicads_migration_takes_plus_user_hotkeys() {
    let (source, target) = folders("carry-all");
    let report = bring_over(&target, &source, ALL);
    clean(&report);
    let taken = ["3d/lighting.json", "colors/Work.json", "design-block-lib-table", "eeschema.json", "fp-lib-table", "kicad.json", "kicad_common.json", "pcbnew.json", "sym-lib-table", "user.hotkeys"];
    assert_eq!(files(&target), taken);
    for name in taken {
        assert_eq!(fs::read(target.join(name)).unwrap(), fs::read(source.join(name)).unwrap(), "{name} is copied byte for byte");
    }
    assert_eq!(report.left, ["Plugins and packages stay in KiCad", "Custom toolbars stay in KiCad"]);
}

#[test]
fn without_libraries_kelvin_keeps_the_stock_tables_and_only_the_library_variables_are_dropped() {
    let (source, target) = folders("carry-no-libraries");
    clean(&bring_over(&target, &source, Parts { libraries: false, ..ALL }));
    for (name, table_type) in [("sym-lib-table", LibraryTableType::Symbol), ("fp-lib-table", LibraryTableType::Footprint)] {
        let table = LibraryTable::read(&target.join(name), table_type).unwrap();
        assert_eq!(table.rows.iter().map(|row| row.library_type.as_str()).collect::<Vec<_>>(), ["Table"], "{name} chains the stock libraries and holds none of KiCad's rows");
    }
    assert_eq!(variables(&target), ["MY_PARTS", "VENDOR"]);
}

#[test]
fn libraries_without_settings_bring_the_path_variables_that_the_tables_use() {
    let (source, target) = folders("carry-libraries-only");
    clean(&bring_over(&target, &source, Parts { libraries: true, ..Parts::default() }));
    assert_eq!(variables(&target), ["MY_PARTS", "VENDOR"]);
    assert!(!target.join("kicad.json").exists() && !target.join("pcbnew.json").exists());
    assert_eq!(fs::read(target.join("sym-lib-table")).unwrap(), fs::read(source.join("sym-lib-table")).unwrap());
}

#[test]
fn kicads_folder_is_byte_identical_after_a_scan_two_imports_and_an_undo() {
    let root = crate::test_ref::scratch("carry-source-untouched");
    let source = root.join("Library/Preferences/kicad/9.0");
    profile(&source);
    let before = tree(&source);
    let home = root.to_string_lossy().into_owned();
    assert_eq!(scan(Platform::Mac, &|name| (name == "HOME").then(|| home.clone())).found.len(), 1);
    let target = root.join("Library/Preferences/kelvin/10.0");
    bring_over(&target, &source, ALL);
    bring_over(&target, &source, Parts { settings: false, ..ALL });
    undo(&target).unwrap();
    assert_eq!(tree(&source), before);
}

#[test]
fn a_file_that_cannot_be_written_is_named_and_every_other_file_arrives() {
    let (source, target) = folders("carry-one-fails");
    fs::create_dir_all(target.join("pcbnew.json/in-the-way")).unwrap();
    let report = bring_over(&target, &source, ALL);
    assert_eq!(report.failed.iter().map(|failed| (failed.part, failed.path.clone())).collect::<Vec<_>>(), [(Part::Settings, source.join("pcbnew.json"))]);
    for name in ["eeschema.json", "kicad.json", "kicad_common.json", "sym-lib-table", "colors/Work.json", "user.hotkeys"] {
        assert!(target.join(name).is_file(), "{name}");
    }
}

#[test]
fn undo_puts_back_the_files_it_replaced_and_removes_only_the_ones_it_wrote() {
    let (source, target) = folders("carry-undo");
    for (name, text) in [("kicad_common.json", "{\"meta\":{\"version\":4}}"), ("pcbnew.json", "mine"), ("colors/Work.json", "my theme"), ("user.hotkeys", "my keys")] {
        write(&target.join(name), text);
    }
    for name in ["sym-lib-table", "fp-lib-table", "design-block-lib-table"] {
        write(&target.join(name), &fs::read_to_string(source.join("design-block-lib-table")).unwrap().replace("design_block_lib_table", &name.replace('-', "_")));
    }
    let before: Vec<(String, Vec<u8>)> = files(&target).into_iter().map(|name| (name.clone(), fs::read(target.join(name)).unwrap())).collect();
    clean(&bring_over(&target, &source, ALL));
    write(&target.join("notes.txt"), "written after the import");
    let report = undo(&target).unwrap();
    assert!(report.failed.is_empty(), "{report:?}");
    let after: Vec<(String, Vec<u8>)> = files(&target).into_iter().filter(|name| name != "notes.txt").map(|name| (name.clone(), fs::read(target.join(name)).unwrap())).collect();
    assert_eq!(after, before);
    assert!(target.join("notes.txt").is_file() && !target.join("carry-over.json").exists());
}

#[test]
fn undo_after_a_second_import_removes_both_and_gives_back_what_the_user_changed_between_them() {
    let (source, target) = folders("carry-again");
    clean(&bring_over(&target, &source, ALL));
    write(&target.join("colors/Work.json"), "changed in Kelvin");
    clean(&bring_over(&target, &source, Parts { colours: true, ..Parts::default() }));
    undo(&target).unwrap();
    assert_eq!(fs::read_to_string(target.join("colors/Work.json")).unwrap(), "changed in Kelvin");
    assert!(!target.join("eeschema.json").exists() && !target.join("user.hotkeys").exists(), "{:?}", files(&target));
}

#[test]
fn undo_after_a_retry_leaves_no_brought_file_behind() {
    let (source, target) = folders("carry-retry");
    clean(&bring_over(&target, &source, ALL));
    clean(&bring_over(&target, &source, ALL));
    undo(&target).unwrap();
    for name in ["eeschema.json", "kicad.json", "pcbnew.json", "colors/Work.json", "user.hotkeys"] {
        assert!(!target.join(name).exists(), "{name}");
    }
    assert!(target.join("kicad_common.json").is_file(), "Kelvin's own defaults keep the folder valid");
}

#[test]
fn a_record_that_names_a_file_outside_the_settings_folder_removes_nothing() {
    let (source, target) = folders("carry-tampered");
    clean(&bring_over(&target, &source, ALL));
    let record = target.join("carry-over.json");
    let mut ledger: Ledger = serde_json::from_str(&fs::read_to_string(&record).unwrap()).unwrap();
    let outside = target.parent().unwrap().join("outside.txt");
    write(&outside, "keep me");
    ledger.written.push(PathBuf::from("../outside.txt"));
    write(&record, &serde_json::to_string(&ledger).unwrap());
    assert!(undo(&target).is_err());
    assert!(outside.is_file() && target.join("eeschema.json").is_file());
}

#[test]
fn nothing_is_written_when_kelvins_folder_lies_inside_kicads() {
    let (source, _) = folders("carry-inside");
    let kicad = source.parent().unwrap().to_path_buf();
    let before = tree(&kicad);
    let report = bring_over(&kicad.join("10.0"), &source, ALL);
    assert_eq!(report.failed.len(), 4, "{report:?}");
    assert_eq!(tree(&kicad), before);
}

#[test]
fn scan_finds_the_profile_folders_of_each_platform_and_names_a_newer_one() {
    let root = crate::test_ref::scratch("carry-platforms");
    let home = root.join("home");
    let appdata = root.join("appdata");
    for folder in [
        appdata.join("kicad/9.0"),
        appdata.join("kicad/11.0"),
        appdata.join("kicad/5.0"),
        home.join(".config/kicad/8.0"),
        home.join(".var/app/org.kicad.KiCad/config/kicad/9.0"),
        home.join("snap/kicad/current/.config/kicad/7.0"),
        home.join("Library/Preferences/kicad/10.0"),
    ] {
        write(&folder.join("kicad_common.json"), "{}");
    }
    write(&appdata.join("kicad/8.0/only-this.txt"), "no settings here");
    let found = |platform: Platform| {
        let (home, appdata) = (home.to_string_lossy().into_owned(), appdata.to_string_lossy().into_owned());
        let scan = scan(platform, &|name| match name {
            "HOME" => Some(home.clone()),
            "APPDATA" => Some(appdata.clone()),
            _ => None,
        });
        (scan.found.into_iter().map(|found| found.path).collect::<Vec<_>>(), scan.too_new)
    };
    assert_eq!(found(Platform::Windows), (vec![appdata.join("kicad").join("9.0")], vec!["KiCad 11.0".to_owned()]));
    assert_eq!(found(Platform::Unix).0, [home.join(".var/app/org.kicad.KiCad/config/kicad").join("9.0"), home.join(".config/kicad").join("8.0"), home.join("snap/kicad/current/.config/kicad").join("7.0")]);
    assert_eq!(found(Platform::Mac).0, [home.join("Library/Preferences/kicad").join("10.0")]);
}

#[test]
fn scan_counts_what_comes_over_and_lists_the_libraries_that_will_not_load() {
    let root = crate::test_ref::scratch("carry-counts");
    let source = root.join(".config/kicad/9.0");
    profile(&source);
    let home = root.to_string_lossy().into_owned();
    let found = scan(Platform::Unix, &|name| (name == "HOME").then(|| home.clone())).found.remove(0);
    assert_eq!(found.keys.custom, 3);
    assert!(found.problems.contains(&Problem::UnknownKeys { count: 1 }), "{:?}", found.problems);
    assert_eq!((found.libraries.symbol, found.libraries.footprint), (2, 1));
    let missing: Vec<(&str, &Missing)> = found.libraries.missing.iter().map(|library| (library.nickname.as_str(), &library.because)).collect();
    assert_eq!(missing, [("Lost", &Missing::VariableUnset("NOT_SET_ANYWHERE".to_owned())), ("Gone", &Missing::NotFound)]);
    assert_eq!((found.colours.themes, found.colours.chosen.as_deref()), (vec!["Work".to_owned()], Some("Work")));
    assert_eq!(found.settings.variables.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["MY_PARTS", "VENDOR"]);
    assert_eq!(found.settings.files, 4);
    assert_eq!((found.recent.present.len(), found.recent.gone), (1, 1));
}
