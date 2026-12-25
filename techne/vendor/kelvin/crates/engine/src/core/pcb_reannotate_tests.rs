use serde_json::{Value, json};

use super::Engine;
use super::pcb_tests::{board, call};

fn uuid(n: u32) -> String {
    format!("eeeeeeee-0000-4000-8000-{n:012}")
}

fn part(n: u32, reference: &str, (x, y): (f64, f64), layer: &str, locked: bool) -> String {
    format!(
        "(footprint \"R\" (layer \"{layer}\") (uuid \"{}\") (at {x} {y}) {} \
         (property \"Reference\" \"{reference}\" (at 0 -2 0) (layer \"F.Fab\") (uuid \"eeeeeeff-0000-4000-8000-{n:012}\") (effects (font (size 1 1) (thickness 0.15)))) \
         (property \"Value\" \"10k\" (at 0 2 0) (layer \"F.Fab\") (uuid \"eeeeeeee-1111-4000-8000-{n:012}\") (effects (font (size 1 1) (thickness 0.15)))))",
        uuid(n),
        if locked { "(locked yes)" } else { "" }
    )
}

fn references(engine: &Engine) -> Vec<String> {
    engine.design().pcb().footprints.iter().map(|footprint| footprint.reference().to_owned()).collect()
}

fn reannotate(engine: &mut Engine, args: Value) -> Value {
    engine.apply_batch(&[call("board.reannotate", args)]).unwrap().output[0].clone()
}

#[test]
fn reannotate_numbers_the_footprints_by_row_and_column_and_the_back_mirrors_left_and_right_in_one_undo_step() {
    let items = [
        part(1, "R9", (30.0, 10.0), "F.Cu", false),
        part(2, "R5", (10.0, 10.0), "F.Cu", false),
        part(3, "R7", (20.0, 20.0), "F.Cu", false),
        part(4, "C3", (10.0, 20.0), "F.Cu", false),
        part(5, "R8", (10.0, 10.0), "B.Cu", false),
        part(6, "R4", (30.0, 10.0), "B.Cu", false),
    ]
    .join("\n");
    let mut engine = board("reannotate", &items);
    let before = references(&engine);
    let refused = reannotate(&mut engine, json!({ "sort": 0 }));
    assert_eq!((refused["applied"].clone(), references(&engine)), (json!(false), before.clone()), "the front and the back both start at 1: duplicate references stop the command");
    assert!(refused["report"].as_array().unwrap().iter().any(|row| row["message"] == "Duplicate instances of R2"));
    reannotate(&mut engine, json!({ "sort": 0, "back_start": 100 }));
    assert_eq!(references(&engine), ["R2", "R1", "R3", "C1", "R101", "R100"], "rows from the top, left to right on the front; right to left on the back");
    engine.undo().unwrap();
    assert_eq!(references(&engine), before, "one undo step");

    reannotate(&mut engine, json!({ "sort": 4, "front_start": 100, "back_start": 0 }));
    assert_eq!(references(&engine), ["R102", "R100", "R101", "C100", "R104", "R103"], "columns from the left; a start of 0 on the back continues the front");
}

#[test]
fn reannotate_keeps_locked_and_excluded_footprints_and_skips_their_numbers() {
    let items = [part(1, "R2", (10.0, 10.0), "F.Cu", true), part(2, "R7", (30.0, 10.0), "F.Cu", false), part(3, "R4", (10.0, 20.0), "F.Cu", false), part(4, "U1", (30.0, 20.0), "F.Cu", false), part(5, "C6", (50.0, 20.0), "F.Cu", false)].join("\n");
    let mut engine = board("reannotate-exclude", &items);
    let output = reannotate(&mut engine, json!({ "exclude_locked": true, "exclude_list": "U, C", "dry_run": true }));
    assert_eq!(references(&engine), ["R2", "R7", "R4", "U1", "C6"], "a dry run changes nothing");
    let log: Vec<&str> = output["report"].as_array().unwrap().iter().map(|row| row["message"].as_str().unwrap()).collect();
    assert!(log.contains(&"R7 -> R1") && log.contains(&"R4 -> R3") && log.contains(&"R2  (excluded)"), "{log:?}");
    reannotate(&mut engine, json!({ "exclude_locked": true, "exclude_list": "U, C" }));
    assert_eq!(references(&engine), ["R2", "R1", "R3", "U1", "C6"]);
    engine.undo().unwrap();
    reannotate(&mut engine, json!({ "exclude_list": "R*" }));
    assert_eq!(references(&engine), ["R2", "R7", "R4", "U1", "C1"], "a pattern with * keeps every match");
}

#[test]
fn reannotate_stops_at_an_invalid_reference_unless_it_is_accepted_and_adds_and_removes_a_prefix() {
    let items = [part(1, "TP", (10.0, 10.0), "F.Cu", false), part(2, "R9", (30.0, 10.0), "F.Cu", false), part(3, "R3", (50.0, 10.0), "F.Cu", false)].join("\n");
    let mut engine = board("reannotate-invalid", &items);
    let output = reannotate(&mut engine, json!({}));
    assert_eq!(output["applied"], json!(false));
    assert_eq!(references(&engine), ["TP", "R9", "R3"]);
    reannotate(&mut engine, json!({ "accept_invalid": true, "front_prefix": "F_" }));
    assert_eq!(references(&engine), ["TP", "F_R1", "F_R2"], "an unnumbered reference stays, the prefix is added once");
    reannotate(&mut engine, json!({ "accept_invalid": true, "front_prefix": "F_", "remove_front_prefix": true }));
    assert_eq!(references(&engine), ["TP", "R1", "R2"], "the prefix is removed");
}
