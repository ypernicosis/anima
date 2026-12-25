use super::*;

#[test]
fn a_nickname_is_a_plain_file_stem_and_never_the_parts_library() {
    for good in ["Local", "my-lib_2", "A"] {
        assert!(check_nickname(good).is_ok(), "{good}");
    }
    assert!(check_nickname(&"x".repeat(MOST_NICKNAME_BYTES)).is_ok());
    for refused in ["", "..", ".", "a/b", "a\\b", "a b", "a.b", "a:b", "kelvin-parts", "Kelvin-Parts", "\u{e9}"] {
        assert!(check_nickname(refused).is_err(), "{refused:?}");
    }
    assert!(check_nickname(&"x".repeat(MOST_NICKNAME_BYTES + 1)).is_err());
}

#[test]
fn a_footprint_name_that_the_file_system_would_change_is_refused_and_never_cleaned() {
    for good in ["HDR_1x02_P2.54mm", "SOIC-8(3.9)", "R+C,1", "a"] {
        assert!(check_file_name("footprint name", good).is_ok(), "{good}");
    }
    for refused in ["", "a b", "a/b", "a\\b", "..", "../x", ".hidden", "a.", "CON", "a:b", "x\ny"] {
        assert!(check_file_name("footprint name", refused).is_err(), "{refused:?}");
    }
    assert!(check_file_name("footprint name", &"x".repeat(NAME_BYTES + 1)).is_err());
}

#[test]
fn a_folder_that_was_left_empty_is_free_and_anything_else_is_not() {
    let root = std::env::temp_dir().join(format!("kelvin-named-free-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    assert!(free_folder(&root.join("missing")));
    let empty = root.join("empty.pretty");
    std::fs::create_dir(&empty).unwrap();
    assert!(free_folder(&empty));
    std::fs::write(empty.join("a.kicad_mod"), "x").unwrap();
    assert!(!free_folder(&empty));
    let file = root.join("file.pretty");
    std::fs::write(&file, "x").unwrap();
    assert!(!free_folder(&file));
    std::fs::remove_dir_all(&root).unwrap();
}
