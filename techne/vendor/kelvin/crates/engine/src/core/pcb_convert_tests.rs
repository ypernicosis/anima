use serde_json::{Value, json};

use crate::pcb::item::Drawing;
use crate::pcb::layer::F_CU;
use crate::pcb::shape::{FillType, ShapeType};
use crate::pcb::track::BoardTrack;

use super::design::DocId;
use super::pcb_tests::{board, call};
use super::Engine;

fn uuid(n: u32) -> String {
    format!("dddddddd-0000-4000-8000-{n:012}")
}

fn line(n: u32, (x1, y1): (f64, f64), (x2, y2): (f64, f64)) -> String {
    format!("(gr_line (start {x1} {y1}) (end {x2} {y2}) (stroke (width 0.2) (type solid)) (layer \"F.SilkS\") (uuid \"{}\"))", uuid(n))
}

fn square(first: u32) -> Vec<String> {
    vec![
        line(first, (0.0, 0.0), (10.0, 0.0)),
        line(first + 1, (10.0, 0.0), (10.0, 10.0)),
        line(first + 2, (10.0, 10.0), (0.0, 10.0)),
        line(first + 3, (0.0, 10.0), (0.0, 0.0)),
    ]
}

fn run(engine: &mut Engine, command: &str, args: Value) -> Result<(), String> {
    engine.apply_batch(&[call(command, args)]).map(|_| ()).map_err(|error| format!("{error:?}"))
}

fn shapes(engine: &Engine) -> Vec<&crate::pcb::shape::Shape> {
    engine
        .design()
        .pcb()
        .drawings
        .iter()
        .filter_map(|drawing| match drawing {
            Drawing::Shape(shape) => Some(shape),
            _ => None,
        })
        .collect()
}

fn ids(range: std::ops::Range<u32>) -> Vec<String> {
    range.map(uuid).collect()
}

#[test]
fn four_lines_that_close_become_one_filled_polygon_and_the_lines_go_in_one_undo_step() {
    let mut engine = board("convert-chain", &square(1).join("\n"));
    let before = engine.design().render(DocId::Board);
    run(&mut engine, "board_item.convert_to_polygon", json!({ "ids": ids(1..5), "layer": "F.SilkS" })).unwrap();
    let all = shapes(&engine);
    assert_eq!(all.len(), 1);
    let poly = all[0];
    assert_eq!((poly.base.shape, poly.base.fill), (ShapeType::Poly, FillType::FilledShape));
    assert_eq!(poly.base.poly.len(), 1);
    assert_eq!(poly.base.poly[0][0].points.len(), 4);
    assert_eq!(poly.base.poly[0][0].points.iter().map(|p| (p.x, p.y)).min(), Some((0, 0)));
    engine.undo().unwrap();
    assert_eq!(engine.design().render(DocId::Board), before);
    run(&mut engine, "board_item.convert_to_polygon", json!({ "ids": ids(1..5), "layer": "F.SilkS", "delete_originals": false })).unwrap();
    assert_eq!(shapes(&engine).len(), 5);
}

#[test]
fn lines_that_do_not_close_are_refused_and_a_bounding_hull_takes_them() {
    let open = [line(1, (0.0, 0.0), (10.0, 0.0)), line(2, (10.0, 0.0), (10.0, 10.0))].join("\n");
    let mut engine = board("convert-open", &open);
    let args = json!({ "ids": ids(1..3), "layer": "F.SilkS" });
    let error = run(&mut engine, "board_item.convert_to_polygon", args).unwrap_err();
    assert!(error.contains("Objects must form a closed shape"), "{error}");
    assert_eq!(shapes(&engine).len(), 2);
    let hull = json!({ "ids": ids(1..3), "layer": "F.SilkS", "strategy": "bounding_hull", "gap": 500_000 });
    run(&mut engine, "board_item.convert_to_polygon", hull).unwrap();
    let all = shapes(&engine);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].base.fill, FillType::NoFill, "a hull is drawn as an outline");
    let width = all[0].base.stroke.width;
    let bbox = all[0].base.poly[0][0].points.iter().fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, p| (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y)));
    let reach = 500_000 + width / 2 + 100_000;
    assert!(bbox.0 <= -reach / 2 && bbox.2 >= 10_000_000 + reach / 2, "the hull stands outside the lines: {bbox:?}");
}

#[test]
fn a_circle_becomes_one_polygon_with_an_arc_and_a_zone_takes_the_same_outline() {
    let circle = format!("(gr_circle (center 5 5) (end 8 5) (stroke (width 0.2) (type solid)) (fill no) (layer \"F.SilkS\") (uuid \"{}\"))", uuid(1));
    let mut engine = board("convert-circle", &circle);
    run(&mut engine, "board_item.convert_to_polygon", json!({ "ids": ids(1..2), "layer": "F.SilkS", "delete_originals": false })).unwrap();
    let poly = shapes(&engine).into_iter().find(|shape| shape.base.shape == ShapeType::Poly).unwrap().clone();
    assert_eq!(poly.base.poly[0][0].arcs.len(), 1, "the outline keeps the circle as an arc");
    run(&mut engine, "board_item.convert_to_zone", json!({ "ids": ids(1..2), "layer": "F.Cu", "delete_originals": false })).unwrap();
    run(&mut engine, "board_item.convert_to_rule_area", json!({ "ids": ids(1..2), "layer": "F.Cu" })).unwrap();
    let zones = &engine.design().pcb().zones;
    assert_eq!(zones.len(), 2);
    assert!(!zones[0].is_rule_area && zones[0].layers.contains(F_CU) && zones[0].priority == 0 && zones[0].outline[0].arcs.len() == 1);
    assert!(zones[1].is_rule_area);
    assert!(shapes(&engine).iter().all(|shape| shape.base.shape == ShapeType::Poly), "the circle went with the last conversion");
}

#[test]
fn polygons_and_rectangles_become_tracks_on_a_copper_layer_and_graphic_lines_otherwise() {
    let poly = format!(
        "(gr_poly (pts (xy 0 0) (xy 10 0) (xy 5 8)) (stroke (width 0.3) (type solid)) (fill no) (layer \"F.SilkS\") (uuid \"{}\"))",
        uuid(1)
    );
    let rect = format!("(gr_rect (start 20 0) (end 30 5) (stroke (width 0.2) (type solid)) (fill no) (layer \"F.SilkS\") (uuid \"{}\"))", uuid(2));
    let mut engine = board("convert-lines", &[poly, rect].join("\n"));
    let before = engine.design().render(DocId::Board);
    let error = run(&mut engine, "board_item.convert_to_tracks", json!({ "ids": ids(1..3), "layer": "F.SilkS" })).unwrap_err();
    assert!(error.contains("copper"), "{error}");
    run(&mut engine, "board_item.convert_to_tracks", json!({ "ids": ids(1..3), "layer": "F.Cu" })).unwrap();
    assert!(shapes(&engine).is_empty());
    let tracks: Vec<_> = engine
        .design()
        .pcb()
        .tracks
        .iter()
        .filter_map(|track| match track {
            BoardTrack::Track(track) => Some(track),
            _ => None,
        })
        .collect();
    assert_eq!(tracks.len(), 7, "three sides of the triangle and four of the rectangle");
    assert!(tracks.iter().all(|track| track.layer == F_CU && track.mid.is_none()));
    assert_eq!(tracks.iter().filter(|track| track.width == 300_000).count(), 3, "the polygon keeps its line width");
    engine.undo().unwrap();
    assert_eq!(engine.design().render(DocId::Board), before);
    run(&mut engine, "board_item.convert_to_lines", json!({ "ids": ids(1..3), "layer": "F.Fab", "delete_originals": false })).unwrap();
    assert_eq!(shapes(&engine).iter().filter(|shape| shape.base.shape == ShapeType::Segment).count(), 7);
}

#[test]
fn tracks_and_an_arc_track_that_close_become_a_polygon_with_one_arc() {
    let track = |n: u32, a: (f64, f64), b: (f64, f64)| {
        format!("(segment (start {} {}) (end {} {}) (width 0.25) (layer \"F.Cu\") (net \"N1\") (uuid \"{}\"))", a.0, a.1, b.0, b.1, uuid(n))
    };
    let arc = format!("(arc (start 10 10) (mid 5 15) (end 0 10) (width 0.25) (layer \"F.Cu\") (net \"N1\") (uuid \"{}\"))", uuid(3));
    let items = [track(1, (0.0, 0.0), (10.0, 0.0)), track(2, (10.0, 0.0), (10.0, 10.0)), arc, track(4, (0.0, 10.0), (0.0, 0.0))].join("\n");
    let mut engine = board("convert-tracks", &items);
    run(&mut engine, "board_item.convert_to_polygon", json!({ "ids": ids(1..5), "layer": "F.SilkS" })).unwrap();
    assert!(engine.design().pcb().tracks.is_empty(), "the tracks that formed the outline are deleted");
    let all = shapes(&engine);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].base.poly[0][0].arcs.len(), 1);
    assert!(all[0].base.poly[0][0].points.len() > 4);
}

#[test]
fn an_item_of_a_footprint_converts_into_that_footprint_and_leaves_it() {
    let child = "cccccccc-0000-4000-8000-000000000030";
    let rect = format!("(fp_rect (start 0 0) (end 3 3) (stroke (width 0.1) (type solid)) (fill no) (layer \"F.SilkS\") (uuid \"{child}\"))");
    let mut engine = board("convert-child", &super::pcb_tests::footprint(&rect));
    let before = engine.design().render(DocId::Board);
    run(&mut engine, "board_item.convert_to_polygon", json!({ "ids": [child], "layer": "F.SilkS" })).unwrap();
    let footprint = &engine.design().pcb().footprints[0];
    let children: Vec<_> = footprint.drawings.iter().filter_map(|drawing| match drawing {
        Drawing::Shape(shape) => Some(shape.base.shape),
        _ => None,
    }).collect();
    assert_eq!(children, [ShapeType::Poly], "the rectangle is replaced by a polygon inside its footprint");
    assert!(shapes(&engine).is_empty(), "nothing lands on the board");
    engine.undo().unwrap();
    assert_eq!(engine.design().render(DocId::Board), before);
}

#[test]
fn a_polygon_with_an_arc_becomes_segments_and_one_arc() {
    let poly = format!(
        "(gr_poly (pts (xy 0 0) (xy 10 0) (arc (start 10 0) (mid 12 5) (end 10 10)) (xy 0 10)) (stroke (width 0.2) (type solid)) (fill no) (layer \"F.SilkS\") (uuid \"{}\"))",
        uuid(1)
    );
    let mut engine = board("convert-poly-arc", &poly);
    run(&mut engine, "board_item.convert_to_lines", json!({ "ids": ids(1..2), "layer": "F.Fab" })).unwrap();
    let all = shapes(&engine);
    assert_eq!(all.iter().filter(|shape| shape.base.shape == ShapeType::Segment).count(), 3);
    assert_eq!(all.iter().filter(|shape| shape.base.shape == ShapeType::Arc).count(), 1);
    assert!(all.iter().all(|shape| shape.base.shape != ShapeType::Poly), "the polygon went with the conversion");
}
