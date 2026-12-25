use std::collections::BTreeSet;
use std::path::Path;

use super::*;
use crate::pcb::board_outline::board_polygon_outlines;
use crate::pcb::{parse_board, write_board};

fn sample(rounded: bool) -> Board {
    let edge = |from: &str, to: &str| format!("(gr_line (start {from}) (end {to}) (stroke (width 0.1) (type solid)) (layer \"Edge.Cuts\"))");
    let arc = |from: &str, mid: &str, to: &str| format!("(gr_arc (start {from}) (mid {mid}) (end {to}) (stroke (width 0.1) (type solid)) (layer \"Edge.Cuts\"))");
    let outline = if rounded {
        [edge("102 100", "128 100"), arc("128 100", "129.414214 100.585786", "130 102"), edge("130 102", "130 118"), arc("130 118", "129.414214 119.414214", "128 120"), edge("128 120", "102 120"), arc("102 120", "100.585786 119.414214", "100 118"), edge("100 118", "100 102"), arc("100 102", "100.585786 100.585786", "102 100")].concat()
    } else {
        [edge("100 100", "130 100"), edge("130 100", "130 120"), edge("130 120", "100 120"), edge("100 120", "100 100")].concat()
    };
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"pcbnew\") (generator_version \"10.0\") (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (19 \"Cmts.User\" user) (25 \"Edge.Cuts\" user)) {outline} (footprint \"lib:R\" (layer \"F.Cu\") (at 115 110) (property \"Reference\" \"R1\" (at 0 -2 0) (layer \"F.SilkS\")) (property \"Value\" \"1k\" (at 0 2 0) (layer \"F.Fab\")) (pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"F.Cu\") (net \"GND\")) (pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"F.Cu\") (net \"/SIG\"))) (segment (start 116 110) (end 120 110) (width 0.25) (layer \"F.Cu\") (net \"/SIG\")))"
    );
    parse_board(&text).expect("the sample parses")
}

fn pair() -> Board {
    let mut text = write_board(&sample(false));
    text.truncate(text.rfind(')').expect("a closed board"));
    for (net, y) in [("/USB_P", 113), ("/USB_N", 115)] {
        text.push_str(&format!("(segment (start 116 {y}) (end 120 {y}) (width 0.25) (layer \"F.Cu\") (net \"{net}\"))"));
    }
    parse_board(&format!("{text})")).expect("the pair parses")
}

fn one(board: &Board, copies: u32) -> [Source<'_>; 1] {
    [Source { name: "sample".to_string(), board, project: None, rules: None, copies }]
}

#[test]
fn tabbed_panel_holds_every_board_and_reads_back() {
    let board = sample(false);
    let sources = one(&board, 4);
    let spec = Spec::default();
    let plan = plan(&sources, &spec).expect("plans");
    assert_eq!(plan.placements.len(), 4);
    assert_eq!(plan.placements[0].turn.delta, V2::ZERO);
    assert_eq!(plan.material.outline_count(), 1);
    assert!(plan.problems.iter().all(|problem| problem.weight != Weight::Fail), "{:?}", plan.problems);
    assert_eq!((plan.fiducials.len(), plan.tooling.len()), (3, 4));
    let panel = build(&sources, &spec, &plan, Path::new("sample.kicad_pcb")).expect("builds");
    let back = parse_board(&write_board(&panel.board)).expect("the panel reads back");
    let references: BTreeSet<&str> = back.footprints.iter().map(|footprint| footprint.reference()).collect();
    assert!(["R1_1", "R1_2", "R1_3", "R1_4", "FID1", "TH4", "KB1"].iter().all(|name| references.contains(name)), "{references:?}");
    assert!(["B1-GND", "B4-/SIG"].iter().all(|net| back.nets.iter().any(|name| name == net)), "{:?}", back.nets);
    let part = back.footprints.iter().find(|footprint| footprint.reference() == "R1_2").expect("the second copy");
    assert!(part.drawings.iter().any(|drawing| matches!(drawing, crate::pcb::item::Drawing::Text(text) if text.base.text == "R1" && text.base.visible)), "silkscreen keeps the printed designator");
    let ids: BTreeSet<_> = back.footprints.iter().map(|footprint| footprint.uuid).collect();
    assert_eq!(ids.len(), back.footprints.len());
    let (closed, outline) = board_polygon_outlines(&back, false);
    assert!(closed);
    assert_eq!(outline.outline_count(), 1);
    assert!(outline.hole_count(0) >= 1, "the routed gaps stay open");
}

#[test]
fn a_panel_names_each_zone_the_filler_refused() {
    let mut text = write_board(&sample(false));
    text.truncate(text.rfind(')').expect("a closed board"));
    let board = parse_board(&format!("{text}(zone (net \"GND\") (layer \"F.Cu\") (uuid \"99999999-0000-4000-8000-000000000001\") (hatch edge 0.5) (connect_pads yes (clearance 0.2)) (min_thickness 0.2) (fill yes (mode hatch) (thermal_gap 0.5) (thermal_bridge_width 0.5) (hatch_thickness 0.3) (hatch_gap -0.3) (hatch_orientation 0)) (polygon (pts (xy 102 102) (xy 110 102) (xy 110 108) (xy 102 108)))))")).expect("the zone parses");
    let sources = one(&board, 2);
    let spec = Spec::default();
    let plan = plan(&sources, &spec).expect("plans");
    let panel = build(&sources, &spec, &plan, Path::new("sample.kicad_pcb")).expect("builds");
    let named = panel.notes.iter().filter(|note| crate::pcb::zone_fill::is_refused_zone_warning(note)).count();
    assert_eq!(named, 2, "one for each copy: {:?}", panel.notes);
}

#[test]
fn a_panel_whose_zones_cannot_be_refilled_for_rules_that_do_not_compile_is_refused() {
    let mut text = write_board(&sample(false));
    text.truncate(text.rfind(')').expect("a closed board"));
    let board = parse_board(&format!("{text}(zone (net \"GND\") (layer \"F.Cu\") (uuid \"99999999-0000-4000-8000-000000000001\") (hatch edge 0.5) (connect_pads yes (clearance 0.2)) (min_thickness 0.2) (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5)) (polygon (pts (xy 102 102) (xy 110 102) (xy 110 108) (xy 102 108)))))")).expect("the zone parses");
    let sources = one(&board, 2);
    let spec = Spec::default();
    let plan = plan(&sources, &spec).expect("plans");
    let dir = crate::test_ref::scratch("panel-broken-rules");
    let beside = dir.join("sample.kicad_pcb");
    assert!(build(&sources, &spec, &plan, &beside).is_ok(), "the same panel builds while the rules compile");
    std::fs::write(dir.join("sample.kicad_dru"), "(version 1)\n(rule \"broken\" (constraint clearance (min").unwrap();
    let refused = build(&sources, &spec, &plan, &beside).err().expect("the panel is refused").to_string();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(refused.contains("custom rules do not compile"), "{refused}");
}

#[test]
fn scored_panel_is_one_rectangle_with_a_line_between_boards() {
    let board = sample(false);
    let sources = one(&board, 4);
    let spec = Spec { separation: Separation::VScore, ..Spec::default() };
    let plan = plan(&sources, &spec).expect("plans");
    assert_eq!(plan.scores.len(), 1 + 3, "{:?}", plan.scores);
    assert_eq!((plan.material.outline_count(), plan.material.hole_count(0)), (1, 0));
    assert_eq!((plan.panel.width(), plan.panel.height()), (60_000_000, 50_000_000));
}

#[test]
fn rounded_boards_refuse_v_scores_and_keep_their_arcs_with_tabs() {
    let board = sample(true);
    let sources = one(&board, 2);
    let refused = plan(&sources, &Spec { separation: Separation::VScore, ..Spec::default() });
    assert!(refused.is_err_and(|error| error.to_string().contains("use tabs")));
    let spec = Spec { quarters: 1, ..Spec::default() };
    let plan = plan(&sources, &spec).expect("plans");
    let panel = build(&sources, &spec, &plan, Path::new("sample.kicad_pcb")).expect("builds");
    let text = write_board(&panel.board);
    assert_eq!(text.matches("(gr_arc").count(), 8);
    assert!(board_polygon_outlines(&parse_board(&text).expect("reads back"), false).0);
}

#[test]
fn a_mix_places_each_source_in_its_own_rows() {
    let first = sample(false);
    let second = sample(true);
    let sources = [Source { name: "a".to_string(), board: &first, project: None, rules: None, copies: 2 }, Source { name: "b".to_string(), board: &second, project: None, rules: None, copies: 1 }];
    let plan = plan(&sources, &Spec { rails: Rails::Frame, ..Spec::default() }).expect("plans");
    assert_eq!(plan.placements.iter().map(|placement| placement.source).collect::<Vec<_>>(), [0, 0, 1]);
    assert_eq!(plan.material.outline_count(), 1);
    assert!(plan.problems.iter().all(|problem| problem.weight != Weight::Fail), "{:?}", plan.problems);
}

fn carried(board: &Board, copies: u32, rules: &str) -> Result<String, String> {
    let sources = [Source { name: "sample".to_string(), board, project: None, rules: Some(rules), copies }];
    let spec = Spec::default();
    let found = plan(&sources, &spec).expect("plans");
    build(&sources, &spec, &found, Path::new("sample.kicad_pcb")).map(|panel| panel.rules.expect("rules are carried")).map_err(|error| error.to_string())
}

fn ruled(condition: &str) -> String {
    format!("(version 1)\n(rule \"r\"\n  (condition \"{condition}\")\n  (constraint track_width (min 1mm)))\n")
}

#[test]
fn rules_follow_the_renamed_nets_and_references() {
    let board = pair();
    let same = "(version 1)\n# keep me\n(rule \"all\" (constraint track_width (min 0.1mm)))\n";
    assert_eq!(carried(&board, 4, same), Ok(same.to_string()));
    for (before, after) in [
        ("A.NetName == 'GND'", "A.NetName == 'B*-GND'"),
        ("A.NetName != '/SIG' && A.Type == 'Track'", "A.NetName != 'B*-/SIG' && A.Type == 'Track'"),
        ("A.inDiffPair('/USB')", "A.inDiffPair('B*-/USB')"),
        ("!A.inDiffPair('*')", "!A.inDiffPair('*')"),
        ("A.memberOfFootprint('R1')", "A.memberOfFootprint('R1_*')"),
        ("A.fromTo('R1-1', 'R1-*')", "A.fromTo('R1_*-1', 'R1_*-*')"),
        ("A.NetName == 'nothing'", "A.NetName == 'nothing'"),
    ] {
        assert_eq!(carried(&board, 4, &ruled(before)), Ok(ruled(after)), "{before}");
    }
    let escaped = "(version 1)\n(rule \"r\" (condition \"A.NetName == 'a\\'b'\") (constraint track_width (min 1mm)))\n";
    assert_eq!(carried(&board, 2, escaped), Ok(escaped.to_string()), "KiCad keeps a lone backslash before a quote");
    assert_eq!(carried(&board, 4, &ruled("A.NetName == 'GND")), Ok(ruled("A.NetName == 'B*-GND'")), "an unfinished string runs to the end");
    for refused in ["A.Position_X > 10mm", "'GND' == A.NetName", "A.getField('Reference') == 'R1'", "A.newThing('x')"] {
        let error = carried(&board, 4, &ruled(refused)).expect_err(refused);
        assert!(error.contains("custom rule \"r\""), "{error}");
    }
}

#[test]
fn mixed_panels_merge_rules_that_stay_on_their_own_board() {
    let (first, second) = (pair(), sample(false));
    let sources = |a: &'static str, b: &'static str| {
        [Source { name: "first".to_string(), board: &first, project: None, rules: Some(a), copies: 2 }, Source { name: "second".to_string(), board: &second, project: None, rules: Some(b), copies: 1 }]
    };
    let carried = |sources: [Source; 2]| {
        let spec = Spec { columns: 3, ..Spec::default() };
        let found = plan(&sources, &spec).expect("plans");
        build(&sources, &spec, &found, Path::new("first.kicad_pcb")).map(|panel| panel.rules.expect("rules are carried")).map_err(|error| error.to_string())
    };
    let shared = "(rule \"both\" (constraint clearance (min 0.2mm)))";
    let one: &str = Box::leak(format!("(version 1)\n{shared}\n(rule \"a\" (condition \"A.NetName == 'GND'\") (constraint track_width (min 1mm)))\n").into_boxed_str());
    let two: &str = Box::leak(format!("(version 1)\n(rule \"b\" (condition \"A.NetName == 'GND'\") (constraint track_width (min 2mm)))\n{shared}\n").into_boxed_str());
    let merged = carried(sources(one, two)).expect("merges");
    let expected = "(version 1)\n(rule \"b\" (condition \"A.NetName == 'B3-GND'\") (constraint track_width (min 2mm)))\n(rule \"both\" (constraint clearance (min 0.2mm)))\n(rule \"a\" (condition \"(A.NetName == 'B1-GND' || A.NetName == 'B2-GND')\") (constraint track_width (min 1mm)))\n";
    assert_eq!(merged, expected);
    let error = carried(sources("(version 1)\n(rule \"wide\" (constraint track_width (min 1mm)))\n", "(version 1)\n")).expect_err("one board's general rule");
    assert!(error.contains("\"wide\"") && error.contains("first"), "{error}");
}

fn classed(conditions: &str) -> ProjectFile {
    ProjectFile::parse(&format!(
        "{{\"component_class_settings\":{{\"assignments\":[{{\"component_class\":\"RES\",\"conditions_operator\":\"ALL\",\"conditions\":{conditions}}}],\"meta\":{{\"version\":0}},\"sheet_component_classes\":{{\"enabled\":false}}}},\"net_settings\":{{\"netclass_patterns\":[{{\"netclass\":\"Wide\",\"pattern\":\"*G*\"}}]}}}}"
    ))
    .expect("the project parses")
}

#[test]
fn component_classes_assigned_by_reference_follow_the_renamed_footprints() {
    let board = sample(false);
    let rules = ruled("A.hasComponentClass('RES') && A.ComponentClass == 'RES' && A.memberOfFootprint('${Class:RES}')");
    let run = |project: &ProjectFile, quarters: u32| {
        let sources = [Source { name: "sample".to_string(), board: &board, project: Some(project), rules: Some(&rules), copies: 4 }];
        let spec = Spec { quarters, ..Spec::default() };
        let found = plan(&sources, &spec).expect("plans");
        build(&sources, &spec, &found, Path::new("sample.kicad_pcb")).map_err(|error| error.to_string())
    };
    let panel = run(&classed("{\"REFERENCE\":{\"primary\":\"R1\"}}"), 0).expect("builds");
    assert_eq!(panel.rules.as_deref(), Some(rules.as_str()));
    let assigned = panel.project.get("component_class_settings.assignments").expect("assignments");
    assert_eq!(assigned[0]["conditions"]["REFERENCE"]["primary"], "R1_*");
    assert_eq!(panel.project.get("net_settings.netclass_patterns"), Some(&serde_json::json!([])), "the panel's nets have their classes by name");
    assert!(panel.notes.iter().all(|note| !note.contains("component class")), "{:?}", panel.notes);
    let error = run(&classed("{\"ROTATION\":{\"primary\":\"0\"}}"), 1).err().expect("turned copies leave the class");
    assert!(error.contains("custom rule \"r\"") && error.contains("RES"), "{error}");
}

#[test]
fn a_panel_with_a_huge_drill_is_refused() {
    let board = sample(false);
    let sources = one(&board, 4);
    for (spec, text) in [
        (Spec { bite_drill: mm_to_iu(2147.0), ..Spec::default() }, "a drill is at most 10 mm"),
        (Spec { tooling_drill: mm_to_iu(2147.0), ..Spec::default() }, "a drill is at most 10 mm"),
        (Spec { bite_pitch: mm_to_iu(2147.0), ..Spec::default() }, "a bite pitch is at most 100 mm"),
        (Spec { tooling_drill: -1, ..Spec::default() }, "a tooling drill is not negative"),
    ] {
        let refusal = plan(&sources, &spec).err().expect("the spec is refused");
        assert_eq!(refusal.to_string(), text);
    }
    let usual = plan(&sources, &Spec::default()).expect("the usual spec still plans");
    assert_eq!(usual.placements.len(), 4);
}
