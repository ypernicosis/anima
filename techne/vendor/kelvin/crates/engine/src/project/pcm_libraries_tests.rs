use std::path::Path;

use super::env_vars::Environment;
use super::library_table::{LibraryTable, LibraryTableRow, LibraryTableType};
use super::pcm_libraries::{is_pcm_managed_row, update_global_tables};


fn row(uri: &str) -> LibraryTableRow {
    LibraryTableRow { uri: uri.to_string(), ..LibraryTableRow::default() }
}

fn write_table(settings: &Path, file: &str, table_type: LibraryTableType, rows: Vec<LibraryTableRow>) {
    std::fs::write(settings.join(file), LibraryTable { table_type, version: Some(7), rows }.write()).unwrap();
}

fn read(settings: &Path, file: &str, table_type: LibraryTableType) -> LibraryTable {
    LibraryTable::read(&settings.join(file), table_type).unwrap()
}

fn environment(third_party: &Path) -> Environment {
    let mut environment = Environment::new();
    environment.set("KICAD10_3RD_PARTY", &third_party.to_string_lossy());
    environment
}

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "").unwrap();
}

#[test]
fn the_uri_template_of_a_pcm_row_is_matched_in_all_20_cases_of_the_kicad_test() {
    let cases = [
        ("${KICAD10_3RD_PARTY}/symbols/foo/foo.kicad_sym", true),
        ("${KICAD9_3RD_PARTY}/symbols/legacy/legacy.kicad_sym", true),
        ("${KICAD10_3RD_PARTY}/footprints/bar/bar.pretty", true),
        ("${KICAD10_3RD_PARTY}/design_blocks/baz/baz.kicad_blocks", true),
        ("${KICAD_USER_LIB}/symbols/test.kicad_sym", false),
        ("${KIPRJMOD}/libs/local.kicad_sym", false),
        ("/abs/path/to/lib.kicad_sym", false),
        ("${}", false),
        ("${KICAD10_3RD_PARTY_EXTRA}/foo", false),
        ("${KICAD10_3RD_PARTY}/mylib.kicad_sym", false),
        ("${KICAD10_3RD_PARTY}/MyLibs/mylib.kicad_sym", false),
        ("${KICAD10_3RD_PARTY}/eagle/imported.pretty", false),
        ("${KICAD10_3RD_PARTY}/symbols", false),
        ("${KICAD10_3RD_PARTY}/symbols/mylib.kicad_sym", false),
        ("${KICAD10_3RD_PARTY}symbols/foo/foo.kicad_sym", false),
        ("${KICAD10_3RD_PARTY}/design_blocks/baz/baz.kicad_dbl", false),
        ("${KICAD10_3RD_PARTY}/symbols/foo/foo.txt", false),
        ("${KICAD10_3RD_PARTY}\\symbols\\foo\\foo.kicad_sym", false),
        ("${KICAD10_3RD_PARTY}/symbols//foo.kicad_sym", false),
        ("${KICAD10_3RD_PARTY}/symbols/foo/.kicad_sym", false),
    ];
    assert_eq!(cases.len(), 20);
    for (uri, expected) in cases {
        assert_eq!(is_pcm_managed_row(&row(uri)), expected, "{uri}");
    }
}

#[test]
fn an_installed_package_adds_its_libraries_to_the_global_tables_once_and_a_design_block_table_may_be_missing() {
    let dir = crate::test_ref::scratch("add");
    let (settings, packages) = (dir.join("settings"), dir.join("3rdparty"));
    std::fs::create_dir_all(&settings).unwrap();
    touch(&packages.join("symbols/pkg_a/foo.kicad_sym"));
    touch(&packages.join("symbols/mylib.kicad_sym"));
    touch(&packages.join("symbols/pkg_a/readme.txt"));
    std::fs::create_dir_all(packages.join("footprints/pkg_a/bar.pretty")).unwrap();
    std::fs::create_dir_all(packages.join("footprints/loose.pretty")).unwrap();
    std::fs::create_dir_all(packages.join("design_blocks/test/block.kicad_blocks")).unwrap();
    let taken = LibraryTableRow { nickname: "PCM_foo".to_string(), library_type: "KiCad".to_string(), uri: "${KIPRJMOD}/own.kicad_sym".to_string(), ..LibraryTableRow::default() };
    write_table(&settings, "sym-lib-table", LibraryTableType::Symbol, vec![taken]);
    write_table(&settings, "fp-lib-table", LibraryTableType::Footprint, Vec::new());
    let environment = environment(&packages);

    assert!(update_global_tables(&settings, &environment, true, true, "PCM_").is_empty());
    let symbols = read(&settings, "sym-lib-table", LibraryTableType::Symbol);
    assert_eq!(symbols.rows.len(), 2);
    let added = &symbols.rows[1];
    assert_eq!((added.nickname.as_str(), added.library_type.as_str(), added.uri.as_str()), ("PCM_foo_1", "KiCad", "${KICAD10_3RD_PARTY}/symbols/pkg_a/foo.kicad_sym"));
    assert_eq!(added.description, "Added by Plugin and Content Manager");
    let footprints = read(&settings, "fp-lib-table", LibraryTableType::Footprint);
    assert_eq!(footprints.rows.len(), 1);
    assert_eq!((footprints.rows[0].nickname.as_str(), footprints.rows[0].uri.as_str()), ("PCM_bar", "${KICAD10_3RD_PARTY}/footprints/pkg_a/bar.pretty"));
    assert!(!settings.join("design-block-lib-table").exists());

    let before = std::fs::read(settings.join("sym-lib-table")).unwrap();
    update_global_tables(&settings, &environment, true, true, "PCM_");
    assert_eq!(std::fs::read(settings.join("sym-lib-table")).unwrap(), before, "a second load adds nothing");

    write_table(&settings, "design-block-lib-table", LibraryTableType::DesignBlock, Vec::new());
    update_global_tables(&settings, &environment, true, true, "PCM_");
    let blocks = read(&settings, "design-block-lib-table", LibraryTableType::DesignBlock);
    assert_eq!((blocks.rows[0].nickname.as_str(), blocks.rows[0].uri.as_str()), ("PCM_block", "${KICAD10_3RD_PARTY}/design_blocks/test/block.kicad_blocks"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_uninstalled_package_loses_its_rows_and_a_row_of_the_user_stays_and_the_settings_switch_each_scan_off() {
    let dir = crate::test_ref::scratch("remove");
    let (settings, packages) = (dir.join("settings"), dir.join("3rdparty"));
    std::fs::create_dir_all(&settings).unwrap();
    touch(&packages.join("symbols/pkg_a/foo.kicad_sym"));
    write_table(&settings, "sym-lib-table", LibraryTableType::Symbol, Vec::new());
    let environment = environment(&packages);
    update_global_tables(&settings, &environment, true, true, "PCM_");
    let user = LibraryTableRow { nickname: "mine".to_string(), library_type: "KiCad".to_string(), uri: "${KICAD10_3RD_PARTY}/mylib.kicad_sym".to_string(), ..LibraryTableRow::default() };
    let mut table = read(&settings, "sym-lib-table", LibraryTableType::Symbol);
    table.rows.push(user);
    std::fs::write(settings.join("sym-lib-table"), table.write()).unwrap();

    std::fs::remove_dir_all(packages.join("symbols/pkg_a")).unwrap();
    update_global_tables(&settings, &environment, false, false, "PCM_");
    assert_eq!(read(&settings, "sym-lib-table", LibraryTableType::Symbol).rows.len(), 2, "both switches off: nothing changes");
    update_global_tables(&settings, &environment, false, true, "PCM_");
    let rows = read(&settings, "sym-lib-table", LibraryTableType::Symbol).rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].nickname, "mine");

    touch(&packages.join("symbols/pkg_b/baz.kicad_sym"));
    update_global_tables(&settings, &environment, false, true, "PCM_");
    assert_eq!(read(&settings, "sym-lib-table", LibraryTableType::Symbol).rows.len(), 1, "auto-add off adds no row");
    let _ = std::fs::remove_dir_all(&dir);
}
