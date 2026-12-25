use serde_json::json;

use crate::geom::V2;
use crate::kiid::Kiid;
use crate::pcb::item::Drawing;

use super::pcb_tests::{FOOTPRINT, board, call, footprint, line, line_id};

#[test]
fn grid_array_moves_the_original_last_and_reannotates_the_copies() {
    let mut engine = board("array-grid", &footprint(""));
    let grid = json!({ "ids": [FOOTPRINT], "nx": 3, "ny": 1, "dx": 2_000_000, "centred": false });
    engine.apply_batch(&[call("board_item.create_array", grid)]).unwrap();
    let mut placed: Vec<(String, V2, bool)> = engine
        .design()
        .pcb()
        .footprints
        .iter()
        .map(|footprint| (footprint.reference().to_string(), footprint.pos, footprint.uuid == Kiid::parse(FOOTPRINT).unwrap()))
        .collect();
    placed.sort_by_key(|(_, pos, _)| pos.x);
    let expected = [("R1", 10_000_000, false), ("R2", 12_000_000, false), ("R3", 14_000_000, true)];
    let expected: Vec<(String, V2, bool)> =
        expected.iter().map(|(reference, x, original)| (reference.to_string(), V2::new(*x, 10_000_000), *original)).collect();
    assert_eq!(placed, expected);
}

#[test]
fn circular_array_steps_clockwise_about_the_centre() {
    let mut engine = board("array-circle", &line(1, 10.0, 12.0, 0.0));
    let circle = json!({ "ids": [line_id(1)], "kind": "circular", "centre": [0, 0], "count": 4 });
    engine.apply_batch(&[call("board_item.create_array", circle)]).unwrap();
    let starts: Vec<(V2, bool)> = engine
        .design()
        .pcb()
        .drawings
        .iter()
        .filter_map(|drawing| match drawing {
            Drawing::Shape(shape) => Some((shape.base.start, shape.uuid == Kiid::parse(&line_id(1)).unwrap())),
            _ => None,
        })
        .collect();
    assert_eq!(starts.len(), 4, "{starts:?}");
    for place in [(V2::new(10_000_000, 0), false), (V2::new(0, 10_000_000), false), (V2::new(-10_000_000, 0), false), (V2::new(0, -10_000_000), true)] {
        assert!(starts.contains(&place), "{starts:?}");
    }
}
