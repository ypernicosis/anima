// Port of KiCad 10.0.8 qa/tests/eeschema/test_eagle_plugin.cpp.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::geom::seg::Seg;
use crate::kiid::Kiid;
use crate::sch::format::mils_to_iu;
use crate::sch::items::LineLayer;
use crate::sch::label::LabelKind;
use crate::sch::lib_symbol::LibItem;
use crate::sch::screen::SchItem;

use super::super::common::wx_log::WxLog;
use super::sch_io_eagle::{load_schematic_file, EagleSchematic};

const IU_PER_MM: f64 = 10_000.0;

fn test_schematic(name: &str) -> PathBuf {
    let reference = std::env::var("KELVIN_REF").expect("KELVIN_REF names the reference directory");
    Path::new(&reference).join("kicad/qa/data/eeschema/io/eagle").join(name)
}

fn load(name: &str, project_stem: &str) -> EagleSchematic {
    let project_dir = crate::test_ref::scratch(&format!("{project_stem}-eagle-qa"));
    load_schematic_file(&test_schematic(name), &project_dir, project_stem, &mut WxLog::default())
        .unwrap_or_else(|error| panic!("loading {name}: {error}"))
}

fn screens_in_page_order(imported: &EagleSchematic) -> impl Iterator<Item = &crate::sch::Screen> {
    imported.schematic.hierarchy.iter().map(|path| &*imported.schematic.screens[path.screen].screen)
}

#[test]
fn import_hierarchy() {
    let imported = load("eagle-import-testfile.sch", "eagle_test");
    let schematic = &imported.schematic;
    assert_eq!(schematic.top_levels.len(), 2);
    for top in &schematic.top_levels {
        assert_ne!(top.uuid, Kiid::NIL);
        assert!(!schematic.screens[top.screen].file.as_os_str().is_empty());
    }
    assert_eq!(schematic.hierarchy.len(), 2);
    let paths: BTreeSet<_> = schematic.hierarchy.iter().map(|path| path.path.clone()).collect();
    let mut total = 0;
    let mut orphaned = 0;
    for screen in screens_in_page_order(&imported) {
        for item in &screen.items {
            let SchItem::Symbol(symbol) = item else { continue };
            total += 1;
            if !symbol.instances.iter().any(|instance| paths.contains(&instance.path)) {
                orphaned += 1;
            }
        }
    }
    assert!(total > 0);
    assert_eq!(orphaned, 0);
}

#[test]
fn labels_remain_global_for_flat_namespace() {
    let imported = load("eagle-import-testfile.sch", "eagle_label_kind");
    let mut global = BTreeSet::new();
    let mut local = BTreeSet::new();
    for screen in screens_in_page_order(&imported) {
        for item in &screen.items {
            let SchItem::Label(label) = item else { continue };
            match label.kind {
                LabelKind::Global => global.insert(label.text.text.clone()),
                LabelKind::Local => local.insert(label.text.text.clone()),
                _ => false,
            };
        }
    }
    for net in ["A1", "A2", "A3", "B1", "B2", "B3"] {
        assert!(global.contains(net), "missing global Eagle net label '{net}'");
        assert!(!local.contains(net), "found local label '{net}'");
    }
    for bus in ["A[1..3]", "B[1..3]"] {
        assert!(!global.contains(bus), "found global label '{bus}'");
    }
}

#[test]
fn pin_name_tag_stripped() {
    let imported = load("issue24483_pin_tag.sch", "eagle_pin_tag");
    let mut pins_by_lib_item = BTreeMap::new();
    for screen in screens_in_page_order(&imported) {
        for item in &screen.items {
            let SchItem::Symbol(symbol) = item else { continue };
            let lib = &screen.lib_symbols[&symbol.sch_symbol_library_name()];
            let pins: Vec<(String, String)> = lib
                .items
                .iter()
                .filter_map(|item| if let LibItem::Pin(pin) = item { Some((pin.number.clone(), pin.name.clone())) } else { None })
                .collect();
            pins_by_lib_item.insert(symbol.lib_id.item_name.clone(), pins);
        }
    }
    assert!(pins_by_lib_item.contains_key("MYDEV"));
    assert!(pins_by_lib_item.contains_key("MYDEV_NC"));
    for (lib_item, pins) in &pins_by_lib_item {
        for (_, name) in pins {
            assert!(!name.contains('@'), "{lib_item} pin kept Eagle tag '{name}'");
        }
    }
    let name_by_pad: BTreeMap<&str, &str> = pins_by_lib_item["MYDEV"].iter().map(|(n, name)| (n.as_str(), name.as_str())).collect();
    assert_eq!(name_by_pad["1"], "IN");
    assert_eq!(name_by_pad["2"], "IN");
    assert_eq!(name_by_pad["3"], "GND");
    assert_eq!(name_by_pad["4"], "NC");
    let count = |name: &str| pins_by_lib_item["MYDEV_NC"].iter().filter(|(_, pin)| pin == name).count();
    assert_eq!(count("IN"), 2);
    assert_eq!(count("GND"), 1);
    assert_eq!(count("NC"), 1);
}

#[test]
fn detached_label_projects_onto_wire() {
    let imported = load("eagle-import-testfile.sch", "eagle_detached_label");
    let (screen, label) = screens_in_page_order(&imported)
        .flat_map(|screen| screen.items.iter().map(move |item| (screen, item)))
        .find_map(|(screen, item)| match item {
            SchItem::Label(label) if label.kind == LabelKind::Global && label.text.text == "DETACHEDLABEL" => Some((screen, label)),
            _ => None,
        })
        .expect("DETACHEDLABEL global label imported");
    let position = label.text.pos;
    let (wire, distance) = screen
        .items
        .iter()
        .filter_map(|item| match item {
            SchItem::Line(line) if line.layer == LineLayer::Wire => Some(Seg::new(line.start, line.end)),
            _ => None,
        })
        .map(|seg| (seg, seg.distance(position)))
        .min_by_key(|&(_, distance)| distance)
        .expect("a wire");
    assert!(distance <= mils_to_iu(1.0), "label is {} mm from its wire", f64::from(distance) / IU_PER_MM);
    let left_end = if wire.a.x <= wire.b.x { wire.a } else { wire.b };
    let offset_mm = f64::from((position.x - left_end.x).abs()) / IU_PER_MM;
    assert!((offset_mm - 10.0).abs() < 1.0, "label projected to {offset_mm} mm from the wire's left end, expected 10 mm");
}
