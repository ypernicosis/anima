use serde_json::json;

use super::pcb_tests::{board, call, footprint};

#[test]
fn a_file_is_embedded_in_a_footprint_of_the_board_extracted_and_removed_and_undo_brings_it_back() {
    let mut engine = board("fp-embed", &footprint(""));
    let id = engine.design().pcb().footprints[0].uuid;
    let dir = crate::test_ref::scratch("fp-embed");
    std::fs::write(dir.join("fp-note.PDF"), b"footprint datasheet").unwrap();
    engine.apply_batch(&[call("board.add_footprint_embedded_file", json!({ "selection": [id.to_string()], "file": dir.join("fp-note.PDF").to_string_lossy() }))]).unwrap();
    assert!(engine.design().pcb().footprints[0].embedded_files.contains_key("fp-note.PDF"));
    let out = dir.join("fp-out.pdf");
    engine.extract_board_footprint_embedded_file(id, "fp-note.PDF", &out).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"footprint datasheet");
    assert!(engine.extract_board_footprint_embedded_file(id, "none", &out).is_err());
    engine.apply_batch(&[call("board.remove_footprint_embedded_file", json!({ "selection": [id.to_string()], "name": "fp-note.PDF" }))]).unwrap();
    assert!(engine.design().pcb().footprints[0].embedded_files.is_empty());
    engine.undo().unwrap();
    assert!(engine.design().pcb().footprints[0].embedded_files.contains_key("fp-note.PDF"));
    engine.apply_batch(&[call("board.set_footprint_embedded_fonts", json!({ "selection": [id.to_string()], "embed": true }))]).unwrap();
    assert!(engine.design().pcb().footprints[0].embedded_fonts, "the fonts are embedded");
    engine.undo().unwrap();
    assert!(!engine.design().pcb().footprints[0].embedded_fonts, "undo turns it off");
    let _ = std::fs::remove_dir_all(&dir);
}
