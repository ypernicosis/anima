use serde_json::json;

use crate::jobs::SchNetlistFormat;
use crate::sch::netlist::export_file;

use super::sch_import_tests::{call, project};

#[test]
fn a_symbol_inside_a_rule_area_that_is_excluded_from_simulation_leaves_the_spice_netlist() {
    let (dir, mut engine) = project("rule-area-sim");
    let place = |x: i64| call("symbol.place", json!({ "document": "p.kicad_sch", "lib_id": "Device:R", "at": [x, 25_400_000] }));
    engine.apply_batch(&[place(25_400_000), place(101_600_000)]).unwrap();
    engine.save().unwrap();
    let file = dir.join("p.kicad_sch");
    let spice = |engine_file: &std::path::Path| export_file(engine_file, SchNetlistFormat::Spice, &[]).unwrap();
    let before = spice(&file);
    assert!(before.contains("R1 ") && before.contains("R2 "), "{before}");

    let area = "(rule_area (exclude_from_sim yes) (in_bom yes) (on_board yes) (dnp no) (polyline (pts (xy 88.9 12.7) (xy 114.3 12.7) (xy 114.3 38.1) (xy 88.9 38.1)) \
                (stroke (width 0) (type dash)) (fill (type none)) (uuid \"eeeeeeee-0000-4000-8000-0000000000b1\")))";
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replacen("(sheet_instances", &format!("{area} (sheet_instances"), 1)).unwrap();
    let after = spice(&file);
    assert!(after.contains("R1 ") && !after.contains("R2 "), "the resistor in the area is left out:\n{after}");
}


fn wire_text(from: (f64, f64), to: (f64, f64), n: usize) -> String {
    format!("(wire (pts (xy {} {}) (xy {} {})) (stroke (width 0) (type default)) (uuid \"dddddddd-0000-4000-8000-{n:012}\"))", from.0, from.1, to.0, to.1)
}

fn nets_of(file: &std::path::Path) -> String {
    let xml = export_file(file, SchNetlistFormat::KicadXml, &[]).unwrap();
    let start = xml.find("<nets>").expect("the XML has nets");
    xml[start..xml.find("</nets>").unwrap()].to_owned()
}

#[test]
fn the_cleanup_that_kicad_runs_when_it_loads_a_schematic_leaves_the_nets_of_the_netlist_as_they_are() {
    let (dir, mut engine) = project("cleanup-nets");
    let place = |x: i64| call("symbol.place", json!({ "document": "p.kicad_sch", "lib_id": "Device:R", "at": [x, 25_400_000] }));
    engine.apply_batch(&[place(25_400_000), place(101_600_000)]).unwrap();
    engine.save().unwrap();
    let file = dir.join("p.kicad_sch");
    let messy = [
        wire_text((25.4, 29.21), (25.4, 35.56), 1),
        wire_text((25.4, 29.21), (25.4, 35.56), 2),
        wire_text((25.4, 35.56), (63.5, 35.56), 3),
        wire_text((50.8, 35.56), (101.6, 35.56), 4),
        wire_text((101.6, 35.56), (101.6, 29.21), 5),
        wire_text((63.5, 35.56), (63.5, 35.56), 6),
        "(junction (at 50.8 35.56) (diameter 0) (color 0 0 0 0) (uuid \"dddddddd-0000-4000-8001-000000000001\"))".to_owned(),
        "(junction (at 50.8 35.56) (diameter 0) (color 0 0 0 0) (uuid \"dddddddd-0000-4000-8001-000000000002\"))".to_owned(),
        "(junction (at 25.4 32.5) (diameter 0) (color 0 0 0 0) (uuid \"dddddddd-0000-4000-8001-000000000003\"))".to_owned(),
        "(no_connect (at 25.4 21.59) (uuid \"dddddddd-0000-4000-8002-000000000001\"))".to_owned(),
        "(no_connect (at 25.4 21.59) (uuid \"dddddddd-0000-4000-8002-000000000002\"))".to_owned(),
    ]
    .join(" ");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replacen("(sheet_instances", &format!("{messy} (sheet_instances"), 1)).unwrap();
    let before = nets_of(&file);
    assert!(before.contains("R1") && before.contains("R2"), "{before}");
    let mut messy_engine = crate::core::Engine::open(&dir.join("p.kicad_pro")).unwrap();
    messy_engine.apply_batch(&[call("wire.add", json!({ "document": "p.kicad_sch", "points": [[200_000_000, 100_000_000], [210_000_000, 100_000_000]] }))]).unwrap();
    messy_engine.save().unwrap();
    let cleaned = std::fs::read_to_string(&file).unwrap();
    assert_eq!(cleaned.matches("(wire").count(), 4, "the copy, the null wire and the overlap are gone and the stray wire is new");
    assert_eq!((cleaned.matches("(junction").count(), cleaned.matches("(no_connect").count()), (0, 1), "the junctions that no connection needs and the second no-connect are gone");
    assert_eq!(nets_of(&file), before, "the nets are the same before and after the cleanup");
}
