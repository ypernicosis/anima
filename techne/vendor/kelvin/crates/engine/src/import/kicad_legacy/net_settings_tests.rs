// Port of KiCad 10.0.8 pcbnew/pcb_io/kicad_legacy/pcb_io_kicad_legacy.cpp (loadSETUP and loadNETCLASS), with a corpus board as the case.

use std::path::{Path, PathBuf};

use super::board::load_board_file;
use crate::import::common::wx_log::WxLog;
use crate::pcb::net_settings::NetSettings;

fn board_file() -> PathBuf {
    let reference = std::env::var("KELVIN_REF").expect("KELVIN_REF names the reference directory");
    Path::new(&reference).join("kicad/qa/data/cli/artwork_generation_regressions/ZoneFill-Legacy.brd")
}

#[test]
fn the_setup_and_net_classes_of_a_legacy_board_reach_the_net_settings_of_the_board() {
    let board = load_board_file(&board_file(), &mut WxLog::default()).expect("the board loads");
    let legacy = &board.legacy;
    assert!(legacy.design_settings_loaded);
    assert_eq!(
        (legacy.track_min_width, legacy.vias_min_size, legacy.micro_vias_min_size, legacy.min_through_drill, legacy.micro_vias_min_drill),
        (Some(127_000), Some(546_100), Some(500_380), Some(381_000), Some(149_860))
    );
    let loaded = legacy.loaded_net_settings.clone().expect("the SETUP section sets the flag of the loaded net classes");
    let values = |class: &crate::pcb::netclass::NetClass| {
        [&class.clearance, &class.track_width, &class.via_diameter, &class.via_drill, &class.uvia_diameter, &class.uvia_drill].map(|param| param.value)
    };
    let expected = [Some(127_000), Some(127_000), Some(546_100), Some(381_000), Some(500_380), Some(149_860)];
    assert_eq!(values(&loaded.default_net_class), expected);
    assert_eq!(loaded.net_classes.keys().map(String::as_str).collect::<Vec<_>>(), ["Default", "GND", "VBUS", "VDD"]);
    assert_eq!(values(&loaded.net_classes["Default"]), expected);
    assert_eq!(values(&loaded.net_classes["GND"]), [Some(200_660), Some(200_660), Some(546_100), Some(381_000), Some(500_380), Some(149_860)]);
    assert_eq!(values(&loaded.net_classes["VBUS"]), [Some(200_660), Some(200_660), Some(800_100), Some(599_440), Some(500_380), Some(149_860)]);
    assert_eq!(values(&loaded.net_classes["VDD"]), [Some(152_400), Some(152_400), Some(546_100), Some(381_000), Some(500_380), Some(149_860)]);
    for (net, class) in [("/BOOT0", "Default"), ("/D+", "Default"), ("N-0000020", "Default"), ("GND", "GND")] {
        assert!(loaded.pattern_assignments.contains(&(net.to_string(), class.to_string())), "{net}");
    }
    assert_eq!(NetSettings::load(None, &board.legacy).loaded(), loaded);
}
