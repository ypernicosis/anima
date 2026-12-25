use serde_json::json;

use super::pcb_tests::{call, project_with_library_and};
use super::*;

#[test]
fn a_second_place_with_the_same_reference_is_refused_and_names_the_first() {
    let mut engine = project_with_library_and("");
    let place = |engine: &mut Engine, at: [i64; 2]| engine.apply_batch(&[call("board.place_footprint", json!({ "footprint": "Test:R", "at": at, "reference": "C5" }))]);
    place(&mut engine, [12_000_000, 8_500_000]).unwrap();
    let refused = format!("{:?}", place(&mut engine, [20_000_000, 8_500_000]).unwrap_err());
    assert!(refused.contains("C5 is already on the board at (12, 8.5) mm") && refused.contains("item.move moves it"), "{refused}");
    assert_eq!(engine.design().pcb().footprints.len(), 1);
    for at in [[30_000_000, 8_500_000], [40_000_000, 8_500_000]] {
        engine.apply_batch(&[call("board.place_footprint", json!({ "footprint": "Test:R", "at": at, "reference": "R?" }))]).unwrap();
    }
}
