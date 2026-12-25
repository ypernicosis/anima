use serde_json::json;

use super::pcb_tests::{FOOTPRINT, PAD, board, call, footprint, line, line_id};

const REFERENCE: &str = "cccccccc-0000-4000-8000-000000000004";

fn pad() -> String {
    format!("(pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"F.Cu\") (uuid \"{PAD}\"))")
}

#[test]
fn delete_hides_a_field_and_refuses_a_pad_or_a_locked_item() {
    let text = footprint(&pad()) + &line(1, 0.0, 5.0, 0.0).replace("(layer", "(locked yes) (layer");
    let mut engine = board("delete", &text);
    engine.apply_batch(&[call("board_item.delete", json!({ "ids": [REFERENCE] }))]).unwrap();
    let footprint = &engine.design().pcb().footprints[0];
    assert!(!footprint.fields[0].text.base.visible);
    assert!(engine.apply_batch(&[call("board_item.delete", json!({ "ids": [PAD] }))]).is_err());
    assert!(engine.apply_batch(&[call("board_item.delete", json!({ "ids": [line_id(1)] }))]).is_err());
    engine.apply_batch(&[call("board_item.delete", json!({ "ids": [FOOTPRINT, PAD] }))]).unwrap();
    assert!(engine.design().pcb().footprints.is_empty());
}

#[test]
fn delete_of_a_group_member_takes_the_group() {
    let mut engine = board("delete-group", &(line(1, 0.0, 5.0, 0.0) + &line(2, 0.0, 5.0, 1.0)));
    engine.apply_batch(&[call("board_item.group", json!({ "ids": [line_id(1), line_id(2)] }))]).unwrap();
    engine.apply_batch(&[call("board_item.delete", json!({ "ids": [line_id(1)] }))]).unwrap();
    let board = engine.design().pcb();
    assert!(board.drawings.is_empty() && board.groups.is_empty());
}
