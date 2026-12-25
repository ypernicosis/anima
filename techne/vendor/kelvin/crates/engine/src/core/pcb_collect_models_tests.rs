use serde_json::json;

use crate::import::common::embedded_files::decompress_and_decode;
use crate::pcb::embedded::EmbeddedFileType;

use super::pcb_tests::{board, call, footprint};
use super::*;

fn model(path: &std::path::Path) -> String {
    format!("(model \"{}\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))", path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"))
}

#[test]
fn collect_and_embed_copies_each_model_file_and_the_step_file_next_to_a_vrml_model() {
    let dir = crate::test_ref::scratch("collect-models");
    std::fs::write(dir.join("box.wrl"), b"#VRML V2.0 utf8\n").unwrap();
    std::fs::write(dir.join("box.step"), b"ISO-10303-21;\n").unwrap();
    let text = format!("{} {}", model(&dir.join("box.wrl")), model(&dir.join("missing.step")));
    let mut engine = board("collect-models", &footprint(&text));
    let before = engine.design().render(DocId::Board);

    let outputs = engine.apply_batch(&[call("board.collect_3d_models", json!({}))]).unwrap();
    assert!(format!("{outputs:?}").contains("1 3D models embedded."), "{outputs:?}");
    let board = engine.design().pcb();
    let names: Vec<(&str, EmbeddedFileType)> = board.embedded_files.values().map(|file| (file.name.as_str(), file.file_type)).collect();
    assert_eq!(names, [("box.step", EmbeddedFileType::Model), ("box.wrl", EmbeddedFileType::Model)]);
    let wrl = &board.embedded_files["box.wrl"];
    assert_eq!(decompress_and_decode(&wrl.compressed_encoded_data, &wrl.data_hash, false).unwrap().0, b"#VRML V2.0 utf8\n");
    let filenames: Vec<&str> = board.footprints[0].models.iter().map(|model| model.filename.as_str()).collect();
    assert_eq!(filenames[0], "kicad-embed://box.wrl");
    assert!(filenames[1].ends_with("missing.step"), "a model that is not found stays as it is: {filenames:?}");

    let again = engine.apply_batch(&[call("board.collect_3d_models", json!({}))]).unwrap();
    assert!(!format!("{again:?}").contains("3D models embedded."), "an embedded model is left alone: {again:?}");
    engine.undo().unwrap();
    assert_eq!(engine.design().render(DocId::Board), before);
    std::fs::remove_dir_all(&dir).unwrap();
}
