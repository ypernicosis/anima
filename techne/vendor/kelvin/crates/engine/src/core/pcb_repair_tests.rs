use std::collections::HashSet;

use serde_json::json;

use super::Engine;
use super::pcb_tests::{FOOTPRINT, PAD, call, footprint};

const SHARED: &str = "dddddddd-0000-4000-8000-000000000401";

fn segment(id: &str, y: i32) -> String {
    format!("(segment (start 0 {y}) (end 10 {y}) (width 0.25) (layer \"F.Cu\") (uuid \"{id}\"))")
}

fn board_with_the_items_in_the_file(items: &str) -> Engine {
    let dir = crate::test_ref::scratch("pcb-repair");
    let file = dir.join("b.kicad_pcb");
    let empty = crate::pcb::write_board(&crate::pcb::board::Board::default());
    let end = empty.trim_end().rfind(')').expect("a board file ends with a parenthesis");
    std::fs::write(&file, format!("{}
{items}
)
", &empty[..end])).unwrap();
    let engine = Engine::open(&file).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    engine
}

fn all_ids(engine: &super::Engine) -> Vec<crate::kiid::Kiid> {
    let design = engine.design();
    let mut ids: Vec<_> = design.pcb().footprints.iter().flat_map(|footprint| super::pcb_item::ids(super::pcb_item::BoardRef::Footprint(footprint))).collect();
    ids.extend(design.pcb().tracks.iter().map(|track| track.uuid()));
    ids
}

#[test]
fn repair_board_replaces_the_ids_that_items_share_footprints_pads_and_tracks_claiming_first_and_one_undo_takes_it_back() {
    let pad = format!("(pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (uuid \"{PAD}\"))");
    let text = format!("{}\n{}\n{}\n{}", footprint(&pad), segment(PAD, 5), segment(SHARED, 6), segment(SHARED, 7));
    let mut engine = board_with_the_items_in_the_file(&text);
    let before = all_ids(&engine);
    assert_eq!(before.iter().collect::<HashSet<_>>().len(), before.len() - 2, "the board holds two shared ids");

    let applied = engine.apply_batch(&[call("board.repair_board", json!({}))]).unwrap();
    assert_eq!(applied.output, vec![json!({ "duplicates": 2 })]);
    let after = all_ids(&engine);
    assert_eq!(after.iter().collect::<HashSet<_>>().len(), after.len(), "every id is its own");
    let pcb = engine.design().pcb();
    assert_eq!(pcb.footprints[0].pads[0].uuid.to_string(), PAD, "the pad kept the id that the track also had");
    assert_eq!(pcb.footprints[0].uuid.to_string(), FOOTPRINT);
    let track_ids: Vec<String> = pcb.tracks.iter().map(|track| track.uuid().to_string()).collect();
    assert_ne!(track_ids[0], PAD);
    assert_eq!(track_ids[1], SHARED, "the first of two tracks keeps the id");
    assert_ne!(track_ids[2], SHARED);

    engine.undo().unwrap();
    assert_eq!(all_ids(&engine), before, "one undo gives the shared ids back");

    engine.apply_batch(&[call("board.repair_board", json!({}))]).unwrap();
    let again = engine.apply_batch(&[call("board.repair_board", json!({}))]).unwrap();
    assert_eq!(again.output, vec![json!({ "duplicates": 0 })], "a repaired board has nothing left to repair");
}
