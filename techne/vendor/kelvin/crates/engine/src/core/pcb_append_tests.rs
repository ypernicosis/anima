use serde_json::json;

use super::design::DocId;
use super::pcb_tests::{FOOTPRINT, PAD, board, call, footprint};

const SEGMENT: &str = "dddddddd-0000-4000-8000-000000000301";

fn source_file() -> std::path::PathBuf {
    let pad = format!("(pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (uuid \"{PAD}\"))");
    let segment = format!("(segment (start 0 5) (end 10 5) (width 0.25) (layer \"F.Cu\") (uuid \"{SEGMENT}\"))");
    let source = board("append-source", &format!("{}\n{segment}", footprint(&pad)));
    let path = crate::test_ref::scratch("append-source").join("source.kicad_pcb");
    std::fs::write(&path, source.design().render(DocId::Board)).unwrap();
    path
}

#[test]
fn append_board_adds_the_items_of_the_file_with_new_ids_and_refuses_a_file_that_does_not_load() {
    let file = source_file();
    let mut engine = board("append-target", "");
    let before = (engine.design().pcb().footprints.len(), engine.design().pcb().tracks.len());
    engine.apply_batch(&[call("board.append_board", json!({ "file": file.to_string_lossy() }))]).unwrap();
    let appended = engine.design().pcb();
    assert_eq!((appended.footprints.len(), appended.tracks.len()), (before.0 + 1, before.1 + 1));
    assert_ne!(appended.footprints[0].uuid.to_string(), FOOTPRINT, "the footprint has a new id");
    assert!(appended.tracks.iter().all(|track| track.uuid().to_string() != SEGMENT), "so has the track");
    let missing = engine.apply_batch(&[call("board.append_board", json!({ "file": "no-such-file.kicad_pcb" }))]);
    assert!(format!("{missing:?}").contains("could not be loaded"), "{missing:?}");
    let _ = std::fs::remove_file(file);
}
