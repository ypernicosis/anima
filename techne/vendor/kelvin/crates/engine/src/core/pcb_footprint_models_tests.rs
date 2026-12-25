use serde_json::json;

use super::pcb_tests::{board, call, footprint};
use super::*;

#[test]
fn set_footprint_models_replaces_the_list_with_the_defaults_of_a_new_model_in_one_undo_step() {
    let first = "(model \"${KICAD10_3DMODEL_DIR}/a.step\" (offset (xyz 1 2 3)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 90)))";
    let mut engine = board("set-models", &footprint(first));
    let id = engine.design().pcb().footprints[0].uuid.to_string();
    let before = engine.design().render(DocId::Board);
    engine
        .apply_batch(&[call(
            "board.set_footprint_models",
            json!({ "selection": [id], "models": [{ "filename": "lib\\b.wrl\n" }, { "filename": "c.step", "show": false, "scale": [2, 2, 2], "rotation": [0, 0, 45], "offset": [0.5, -1, 0], "opacity": 0.5 }] }),
        )])
        .unwrap();
    let models = &engine.design().pcb().footprints[0].models;
    assert_eq!(models.len(), 2, "the models of the footprint are replaced");
    assert_eq!((models[0].filename.as_str(), models[0].show, models[0].scale, models[0].opacity), ("lib/b.wrl", true, [1.0; 3], 1.0));
    assert_eq!((models[1].show, models[1].scale, models[1].rotation, models[1].offset, models[1].opacity), (false, [2.0; 3], [0.0, 0.0, 45.0], [0.5, -1.0, 0.0], 0.5));
    let refused = engine.apply_batch(&[call("board.set_footprint_models", json!({ "selection": [id], "models": [{ "filename": "d.step", "opacity": 2 }] }))]);
    assert!(format!("{refused:?}").contains("opacity"), "{refused:?}");
    engine.undo().unwrap();
    assert_eq!(engine.design().render(DocId::Board), before);
}

#[test]
fn set_footprint_models_refuses_two_footprints_instead_of_editing_one_of_them() {
    let mut engine = board("set-models-two", &footprint(""));
    let second = footprint("").replace("cccccccc-", "dddddddd-");
    engine.apply_batch(&[call("item.add", json!({ "document": "b.kicad_pcb", "text": second }))]).unwrap();
    let ids: Vec<String> = engine.design().pcb().footprints.iter().map(|footprint| footprint.uuid.to_string()).collect();
    let refused = engine.apply_batch(&[call("board.set_footprint_models", json!({ "selection": ids, "models": [{ "filename": "a.step" }] }))]);
    assert!(format!("{refused:?}").contains("more than one footprint"), "{refused:?}");
    assert!(engine.design().pcb().footprints.iter().all(|footprint| footprint.models.is_empty()));
}
