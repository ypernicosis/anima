use serde_json::json;

use super::pcb_tests::{board, call};

const FIRST: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const SECOND: &str = "aaaaaaaa-0000-4000-8000-000000000002";
const FIRST_PAD: &str = "aaaaaaaa-2000-4000-8000-000000000001";

fn part(uuid: &str, number: u32, at: (i32, i32)) -> String {
    format!(
        "(footprint \"R\" (layer \"F.Cu\") (uuid \"{uuid}\") (at {} {}) \
         (property \"Reference\" \"R{number}\" (at 0 -2 0) (layer \"F.Fab\") (uuid \"aaaaaaaa-1000-4000-8000-00000000000{number}\") (effects (font (size 1 1) (thickness 0.15)))) \
         (pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"F.Cu\") (net 1 \"N\") (uuid \"aaaaaaaa-2000-4000-8000-00000000000{number}\")))",
        at.0, at.1
    )
}

fn edge(start: (i32, i32), end: (i32, i32), number: u32) -> String {
    format!(
        "(gr_line (start {} {}) (end {} {}) (stroke (width 0.1) (type solid)) (layer \"Edge.Cuts\") (uuid \"aaaaaaaa-4000-4000-8000-00000000000{number}\"))",
        start.0, start.1, end.0, end.1
    )
}

fn text() -> String {
    let outline = [edge((0, 0), (40, 0), 1), edge((40, 0), (40, 30), 2), edge((40, 30), (0, 30), 3), edge((0, 30), (0, 0), 4)].join("\n");
    format!("{outline}\n{}\n{}", part(FIRST, 1, (10, 10)), part(SECOND, 2, (30, 10)))
}

#[test]
fn the_at_argument_routes_only_the_connection_that_starts_at_that_point() {
    let mut engine = board("autoroute-at", &text());
    let elsewhere = engine.apply_batch(&[call("board.autoroute_selected", json!({ "items": [FIRST_PAD], "at": [1_000_000, 1_000_000] }))]).unwrap();
    assert_eq!((elsewhere.output[0]["routed"].as_i64(), elsewhere.output[0]["failed"].as_array().map(Vec::len)), (Some(0), Some(0)));
    let there = engine.apply_batch(&[call("board.autoroute_selected", json!({ "items": [FIRST_PAD], "at": [9_000_000, 10_000_000] }))]).unwrap();
    assert_eq!(there.output[0]["routed"], 1, "{:?}", there.output);
}
