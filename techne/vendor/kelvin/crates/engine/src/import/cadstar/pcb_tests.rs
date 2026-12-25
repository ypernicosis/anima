// Port of KiCad 10.0.8 pcbnew/pcb_io/cadstar/cadstar_pcb_archive_loader.cpp (loadDesignRules and the net class of each net), with a corpus board as the case.

use std::path::{Path, PathBuf};

use super::pcb_io::load_board;
use crate::import::common::wx_log::WxLog;
use crate::pcb::net_settings::NetSettings;
use crate::pcb::netclass::DEFAULT;

fn board_file() -> PathBuf {
    let reference = std::env::var("KELVIN_REF").expect("KELVIN_REF names the reference directory");
    Path::new(&reference).join("kicad/qa/data/pcbnew/plugins/cadstar/route_offset/minimal_route_offset_curved_track.cpa")
}

#[test]
fn the_design_rules_and_net_classes_of_a_cadstar_board_reach_the_net_settings_of_the_board() {
    let board = load_board(&board_file(), &mut WxLog::default()).expect("the board loads");
    let legacy = &board.legacy;
    assert!(legacy.design_settings_loaded);
    assert_eq!(
        (legacy.min_clearance, legacy.copper_edge_clearance, legacy.hole_to_hole_min, legacy.hole_clearance),
        (Some(304_800), Some(304_800), Some(508_000), Some(0))
    );
    assert_eq!(
        (legacy.track_min_width, legacy.vias_min_size, legacy.vias_min_annular_width, legacy.min_through_drill),
        (Some(127_000), Some(127_000), Some(63_500), Some(50_800))
    );
    let loaded = legacy.loaded_net_settings.clone().expect("the importer sets the flag of the loaded net classes");
    assert_eq!(loaded.default_net_class.clearance.value, Some(304_800));
    assert_eq!(loaded.net_classes.keys().map(String::as_str).collect::<Vec<_>>(), ["Route code: Signal"]);
    assert_eq!(loaded.net_classes["Route code: Signal"].track_width.value, Some(254_000));
    let net = board.nets.iter().find(|net| !net.is_empty()).expect("the board has a net");
    assert_eq!(loaded.pattern_assignments, [(net.clone(), "Route code: Signal".to_string())]);
    assert_ne!(loaded.pattern_assignments[0].1, DEFAULT);
    assert_eq!(NetSettings::load(None, &board.legacy).loaded(), loaded);
}
