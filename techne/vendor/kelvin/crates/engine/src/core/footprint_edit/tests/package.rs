use serde_json::{Value, json};

use crate::geom::V2;
use crate::pcb::footprint::{FP_SMD, FP_THROUGH_HOLE, Footprint};
use crate::pcb::item::Drawing;
use crate::pcb::layer::{F_CU, F_FAB, F_SILKS, PcbLayerId};
use crate::pcb::pad::PadAttrib;
use crate::pcb::padstack::PadShape;
use crate::pcb::shape::{Shape, ShapeType};

use super::{apply, footprint, project, read, refused};

fn made(name: &str, package: Value) -> Value {
    json!({ "library": "Test", "name": name, "package": package })
}

fn drawn(footprint: &Footprint, layer: PcbLayerId, kind: ShapeType) -> Vec<&Shape> {
    footprint
        .drawings
        .iter()
        .filter_map(|drawing| match drawing {
            Drawing::Shape(shape) if shape.layer == layer && shape.base.shape == kind => Some(shape),
            _ => None,
        })
        .collect()
}

#[test]
fn a_through_hole_connector_counts_row_by_row_from_pin_1_at_the_origin_and_marks_it() {
    let (mut engine, library) = project("package-connector");
    apply(&mut engine, "footprint.new", made("J6", json!({ "type": "connector", "rows": 2, "columns": 3, "pitch": 2.54, "body": [7.62, 5.08], "pad": [1.7, 1.7], "drill": 1.0 })));
    engine.save().unwrap();
    let saved = read(&library.join("J6.kicad_mod"));
    let found: Vec<_> = saved.pads.iter().map(|pad| (pad.number.as_str(), pad.pos, pad.padstack.copper_layer(F_CU).shape.shape)).collect();
    let (round, step) = (PadShape::Circle, 2_540_000);
    assert_eq!(found, [
        ("1", V2::new(0, 0), PadShape::Rectangle),
        ("2", V2::new(step, 0), round),
        ("3", V2::new(2 * step, 0), round),
        ("4", V2::new(0, step), round),
        ("5", V2::new(step, step), round),
        ("6", V2::new(2 * step, step), round),
    ]);
    assert!(saved.pads.iter().all(|pad| pad.attribute == PadAttrib::Pth && pad.padstack.drill.size == V2::new(1_000_000, 1_000_000)));
    assert_eq!((saved.value(), saved.attributes & (FP_SMD | FP_THROUGH_HOLE)), ("J6", FP_THROUGH_HOLE));
    let ends: Vec<V2> = drawn(&saved, F_FAB, ShapeType::Segment).iter().flat_map(|line| [line.base.start, line.base.end]).collect();
    let (left, top, right, bottom) = (-1_270_000, -1_270_000, 6_350_000, 3_810_000);
    assert!(!ends.contains(&V2::new(left, top)), "the pin 1 corner of the body is cut");
    for corner in [V2::new(right, top), V2::new(right, bottom), V2::new(left, bottom)] {
        assert!(ends.contains(&corner), "{corner:?} is missing from {ends:?}");
    }
    let dots: Vec<V2> = drawn(&saved, F_SILKS, ShapeType::Circle).iter().map(|dot| dot.base.start).collect();
    assert_eq!(dots, [V2::new(-1_730_000, 0)]);
    let _ = std::fs::remove_dir_all(library.parent().unwrap());
}

#[test]
fn a_surface_connector_keeps_its_silkscreen_off_the_pads() {
    let (mut engine, library) = project("package-surface");
    apply(&mut engine, "footprint.new", made("J4", json!({ "type": "connector", "rows": 1, "columns": 4, "pitch": 1.25, "body": [6.0, 3.0], "pad": [0.7, 4.0] })));
    let found = footprint(&engine, "Test:J4");
    assert!(found.pads.iter().all(|pad| pad.attribute == PadAttrib::Smd && pad.padstack.drill.size == V2::default()));
    assert_eq!(found.pads.iter().map(|pad| pad.pos.x).collect::<Vec<_>>(), [0, 1_250_000, 2_500_000, 3_750_000]);
    let silk = drawn(found, F_SILKS, ShapeType::Segment);
    assert!(!silk.is_empty());
    for line in silk {
        let (low, high) = (line.base.start.x.min(line.base.end.x), line.base.start.x.max(line.base.end.x));
        for pad in &found.pads {
            let over = low < pad.pos.x + 350_000 && high > pad.pos.x - 350_000;
            assert!(!over || line.base.start.y.abs() >= 2_000_000, "silk {:?} to {:?} crosses pad {}", line.base.start, line.base.end, pad.number);
        }
    }
    let _ = std::fs::remove_dir_all(library.parent().unwrap());
}

#[test]
fn a_standard_package_takes_the_given_name_and_the_generated_pads() {
    let (mut engine, library) = project("package-standard");
    let qfn = json!({ "type": "qfn", "pins": 16, "pitch": 0.5, "span": [2.9, 3.1], "lead_length": [0.3, 0.5], "lead_width": [0.18, 0.3], "exposed_pad": [1.7, 1.7] });
    apply(&mut engine, "footprint.new", made("U_QFN", qfn));
    let found = footprint(&engine, "Test:U_QFN");
    let first = &found.pads[0];
    assert_eq!((first.number.as_str(), first.pos), ("1", V2::new(-1_462_500, -750_000)));
    let numbered: Vec<&str> = found.pads.iter().map(|pad| pad.number.as_str()).filter(|number| !number.is_empty()).collect();
    assert_eq!(numbered, (1..=17).map(|number| number.to_string()).collect::<Vec<_>>());
    assert_eq!(found.value(), "U_QFN");
    apply(&mut engine, "footprint.new", made("U_BGA", json!({ "type": "bga", "rows": 4, "columns": 4, "pitch": 0.8, "body": [4.0, 4.0], "ball": 0.4 })));
    let ball = &footprint(&engine, "Test:U_BGA").pads[0];
    assert_eq!((ball.number.as_str(), ball.pos, ball.size(F_CU)), ("A1", V2::new(-1_200_000, -1_200_000), V2::new(300_000, 300_000)));
    let _ = std::fs::remove_dir_all(library.parent().unwrap());
}

#[test]
fn a_package_that_cannot_be_drawn_is_refused_with_the_field_to_change() {
    let (mut engine, library) = project("package-refused");
    let connector = |change: Value| {
        let mut package = json!({ "type": "connector", "rows": 2, "columns": 2, "pitch": 2.54, "body": [5.0, 5.0], "pad": [1.7, 1.7], "drill": 1.0 });
        package.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
        package
    };
    let qfn = |change: Value| {
        let mut package = json!({ "type": "qfn", "pins": 16, "pitch": 0.5, "span": 3.0, "lead_length": 0.4, "lead_width": 0.25 });
        package.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
        package
    };
    for (package, reason) in [
        (connector(json!({ "rows": 0 })), "package.rows times package.columns"),
        (connector(json!({ "rows": usize::MAX })), "package.rows times package.columns"),
        (connector(json!({ "pad": [2.54, 1.7] })), "columns touch"),
        (connector(json!({ "row_pitch": 1.5 })), "rows touch"),
        (connector(json!({ "drill": 1.7 })), "leaves no copper"),
        (connector(json!({ "pitch": -2.54 })), "package.pitch must be a positive size"),
        (connector(json!({ "body": [1e12, 5.0] })), "package.body must be a positive size of at most 500"),
        (connector(json!({ "rows": 1, "columns": 400 })), "more than 500 mm from pin 1"),
        (connector(json!({ "colour": "black" })), "unknown field `colour`"),
        (qfn(json!({ "pins_x": usize::MAX })), "pins_x does not fit"),
        (qfn(json!({ "pins": 40_000_000_u64 })), "package.pins is at most 4096"),
        (qfn(json!({ "pitch": 200.0 })), "span more than 500 mm"),
        (qfn(json!({ "span": 1e12 })), "package.span"),
        (qfn(json!({ "span": "3mm" })), "a size in mm, or [min, max]"),
        (qfn(json!({ "exposed_pad": [1.0, -1.0] })), "package.exposed_pad"),
        (json!({ "type": "bga", "rows": 1, "columns": 1, "pitch": 0.8, "body": [2.0, 2.0], "ball": 0.4, "depopulated": ["A1"] }), "removes every ball"),
        (json!({ "type": "dip" }), "missing field `pins`"),
        (json!({ "type": "not_a_package" }), "unknown variant `not_a_package`"),
        (json!("qfn"), "package is an object with a type"),
    ] {
        let error = refused(&mut engine, "footprint.new", made("X", package.clone()));
        assert!(error.contains(reason), "{package}: {error}");
    }
    let mut both = made("X", connector(json!({})));
    both["pads"] = json!([{ "number": "1", "at_mm": [0, 0], "size_mm": [1, 1] }]);
    assert!(refused(&mut engine, "footprint.new", both).contains("either pads or package"));
    assert!(refused(&mut engine, "footprint.new", made("R", connector(json!({})))).contains("already exists"));
    assert!(engine.design().document("Test:X").is_err());
    assert!(engine.save().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(library.parent().unwrap());
}
