use serde_json::json;

use crate::pcb::model3d::resolver::FilenameResolver;
use crate::project::env_vars::{versioned_env_var_name, Environment};

use super::pcb_migrate_3d::missing_models;
use super::pcb_tests::{board, call, footprint};
use super::*;

const WANTED: &str = "Kelvin_Test.3dshapes/Unit_0603.wrl";
const LONE: &str = "Kelvin_Test.3dshapes/Unit_Lone.wrl";

fn shapes(name: &str) -> std::path::PathBuf {
    let dir = crate::test_ref::scratch(&format!("migrate-3d-{name}"));
    for relative in ["Kelvin_Test.3dshapes/Unit-0603.step", "Other.3dshapes/unit_0603.stp", "Kelvin_Test.3dshapes/Unit_0604.step", "Kelvin_Test.3dshapes/Zzzzzzzz.step", "Kelvin_Test.3dshapes/Unit_0603.txt"] {
        let path = dir.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }
    std::fs::write(dir.join("present.wrl"), b"").unwrap();
    dir
}

fn model(name: &str) -> String {
    format!("(model \"{name}\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))")
}

fn engine_with(name: &str, dir: &std::path::Path) -> Engine {
    let present = dir.join("present.wrl").to_string_lossy().replace('\\', "/");
    board(name, &footprint(&format!("{} {} {}", model(WANTED), model(LONE), model(&present))))
}

fn names(engine: &Engine) -> Vec<String> {
    engine.design().pcb().footprints[0].models.iter().map(|model| model.filename.clone()).collect()
}

#[test]
fn the_missing_models_are_the_vrml_names_no_path_resolves_sorted_with_candidates_ranked_by_name_and_folder() {
    let dir = shapes("rank");
    let engine = engine_with("migrate-rank", &dir);
    let resolver = FilenameResolver::new(Environment::new(), None);
    let list = missing_models(engine.design(), &resolver, &[dir.to_string_lossy().into_owned()]);
    assert_eq!(list.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(), [WANTED, LONE], "the model that exists is not missing");
    let candidates: Vec<(&str, i64)> = list[0].candidates.iter().map(|candidate| (candidate.display.as_str(), candidate.score)).collect();
    assert_eq!(
        candidates,
        [
            ("Unit-0603.step   \u{2014}   Kelvin_Test.3dshapes", 1000),
            ("unit_0603.stp   \u{2014}   Other.3dshapes", 800),
            ("Unit_0604.step   \u{2014}   Kelvin_Test.3dshapes", 490),
            ("(keep existing reference)", 0)
        ],
        "the same stem in the same folder first, the same stem elsewhere, then the names one edit away; the text file and the far name are no candidates"
    );
    assert!(list[0].chosen().unwrap().ends_with("Unit-0603.step"));
    assert_eq!(list[1].chosen(), None, "a name with no candidate keeps its reference");
    assert_eq!(list[1].candidates.len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn migrating_replaces_the_chosen_references_keeps_the_others_and_one_undo_takes_it_back() {
    let dir = shapes("apply");
    let mut engine = engine_with("migrate-apply", &dir);
    let before = engine.design().render(DocId::Board);
    let directories = json!([dir.to_string_lossy()]);
    let other = dir.join("Other.3dshapes/unit_0603.stp").to_string_lossy().into_owned();
    let outputs = engine.apply_batch(&[call("board.migrate_3d_models", json!({ "directories": directories, "choices": { WANTED: other } }))]).unwrap();
    let after = names(&engine);
    let reference = engine.design().pcb().footprints[0].reference().to_string();
    assert_eq!(outputs.output, [json!({ "replaced": 1, "names": 1, "changes": [{ "reference": reference, "old": WANTED, "new": after[0] }] })]);
    assert!(after[0].ends_with("/Other.3dshapes/unit_0603.stp") && !after[0].contains('\\'), "the choice wins over the best candidate: {after:?}");
    assert_eq!(after[1], LONE, "no candidate, no change");
    assert!(after[2].ends_with("present.wrl"));
    engine.undo().unwrap();
    assert_eq!(engine.design().render(DocId::Board), before);

    engine.apply_batch(&[call("board.migrate_3d_models", json!({ "directories": directories }))]).unwrap();
    assert!(names(&engine)[0].ends_with("/Kelvin_Test.3dshapes/Unit-0603.step"), "without a choice the best candidate is taken: {:?}", names(&engine));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_shortened_path_names_the_variable_of_the_search_path_that_holds_the_file() {
    let dir = shapes("shorten");
    let name = versioned_env_var_name("3DMODEL_DIR");
    let mut environment = Environment::from_process();
    environment.set(&name, &dir.to_string_lossy());
    let resolver = FilenameResolver::new(environment, None);
    let full = dir.join("Kelvin_Test.3dshapes").join("Unit-0603.step");
    assert_eq!(resolver.shorten_path(&full.to_string_lossy()), format!("${{{name}}}/Kelvin_Test.3dshapes/Unit-0603.step"));
    let outside = crate::test_ref::scratch("elsewhere-a").join("a.step");
    assert_eq!(resolver.shorten_path(&outside.to_string_lossy()), outside.to_string_lossy().replace('\\', "/"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_load_migration_rewrites_a_name_that_has_a_step_file_of_the_same_stem_and_counts_what_stays_unresolved() {
    let dir = shapes("auto");
    let mut engine = engine_with("migrate-auto", &dir);
    let directories = json!([dir.to_string_lossy()]);
    let counted = engine.query("board.unresolved_wrl_references", &json!({})).unwrap();
    assert_eq!((counted["count"].as_i64(), counted["has_unresolved"].as_bool()), (Some(2), Some(true)), "the model that exists is not counted");
    let before = engine.design().render(DocId::Board);
    let outputs = engine.apply_batch(&[call("board.auto_migrate_3d_models", json!({ "directories": directories }))]).unwrap();
    let after = names(&engine);
    let reference = engine.design().pcb().footprints[0].reference().to_string();
    assert_eq!(outputs.output, [json!({ "rewritten": 1, "changes": [{ "reference": reference, "old": WANTED, "new": after[0] }] })]);
    assert!(after[0].ends_with("/Kelvin_Test.3dshapes/Unit-0603.step") && !after[0].contains('\\'), "the file of the same folder name wins over the one of the other folder: {after:?}");
    assert_eq!(after[1], LONE, "a name with no STEP file of its stem stays");
    assert!(after[2].ends_with("present.wrl"));
    engine.undo().unwrap();
    assert_eq!(engine.design().render(DocId::Board), before, "one undo step");
    std::fs::remove_dir_all(&dir).unwrap();
}
