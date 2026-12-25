use serde_json::json;

use super::pcb_tests::{board_with_project, call, footprint};

#[test]
fn a_partial_ipc2581_bom_edit_keeps_the_left_out_columns_and_an_empty_text_clears_one() {
    let mut engine = board_with_project("ipc2581-bom-columns", &footprint(""));
    engine.apply_batch(&[call("project.set_ipc2581_bom", json!({ "mpn": "MPN", "mfg": "Manufacturer", "distpn": "LCSC", "dist": "LCSC", "bom_rev": "A" }))]).unwrap();
    engine.apply_batch(&[call("project.set_ipc2581_bom", json!({ "mpn": "PartNumber", "dist": "" }))]).unwrap();
    let file = &engine.project.as_ref().unwrap().file;
    let text = |path: &str| file.get(path).and_then(|value| value.as_str()).map(str::to_owned);
    assert_eq!(text("board.ipc2581.mpn").as_deref(), Some("PartNumber"));
    assert_eq!(text("board.ipc2581.mfg").as_deref(), Some("Manufacturer"));
    assert_eq!(text("board.ipc2581.distpn").as_deref(), Some("LCSC"));
    assert_eq!(text("board.ipc2581.bom_rev").as_deref(), Some("A"));
    assert_eq!(text("board.ipc2581.dist").as_deref(), Some(""));
}
