use serde_json::json;

use super::Engine;
use super::pcb_tests::call;
use crate::pcb::zone_fill::REFILL_PHASES;
use crate::progress_reporter::ProgressReporter;

fn board(name: &str) -> (std::path::PathBuf, Engine) {
    let reference = std::env::var("KELVIN_REF").expect("KELVIN_REF names the reference directory");
    let directory = crate::test_ref::scratch(&format!("stamp-{name}"));
    let file = directory.join(name);
    std::fs::write(&file, std::fs::read(std::path::Path::new(&reference).join("kicad/qa/data/pcbnew").join(name)).unwrap()).unwrap();
    (directory, Engine::open(&file).unwrap())
}

#[test]
fn the_fills_of_one_engine_are_not_taken_by_another_at_the_same_revision() {
    let (first, a) = board("issue18142.kicad_pcb");
    let (second, mut b) = board("teardrop_spike.kicad_pcb");
    assert_eq!(a.revision(), b.revision());
    assert!(a.stamp() != b.stamp() && a.stamp() == a.stamp());
    let input = a.zone_fill_input().unwrap();
    let of = input.stamp().clone();
    let filled = input.run(&ProgressReporter::new(REFILL_PHASES)).unwrap().unwrap().0;
    assert!(!b.hand_over_filled_board(filled, &of), "engine B refuses the fills of engine A");
    assert!(b.apply_batch(&[call("zone.merge_filled", json!({}))]).is_err(), "and has none to merge");
    let _ = std::fs::remove_dir_all(&first);
    let _ = std::fs::remove_dir_all(&second);
}
