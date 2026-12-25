use serde_json::json;

use crate::pcb::item::Drawing;
use crate::pcb::shape::LineStyle;
use crate::pcb::table::Table;
use crate::pcb::text_cross_refs::{convert_cross_references_to_kiids, convert_kiids_to_cross_references};

use super::pcb_tests::{board, call, footprint};

fn tables(engine: &super::Engine) -> Vec<Table> {
    engine.design().pcb().drawings.iter().filter_map(|drawing| if let Drawing::Table(table) = drawing { Some(crate::pcb::table::Table::clone(table)) } else { None }).collect()
}

fn add(engine: &mut super::Engine, layer: &str) -> Table {
    engine.apply_batch(&[call("board.add_table", json!({ "layer": layer, "start": [0, 0], "end": [60_000_000, 12_000_000] }))]).unwrap();
    tables(engine).pop().unwrap()
}

fn texts(table: &Table) -> Vec<String> {
    table.cells.iter().map(|cell| cell.textbox.text.text.clone()).collect()
}

#[test]
fn the_table_properties_set_texts_borders_and_separators_as_the_dialog_does() {
    let mut engine = board("edit-table", &footprint(""));
    let table = add(&mut engine, "F.SilkS");
    let count = table.cells.len();
    assert_eq!((table.col_count, count), (4, 16));
    let cells: Vec<String> = (0..count).map(|at| format!("c{at}")).collect();
    engine
        .apply_batch(&[call(
            "board.edit_table",
            json!({ "id": table.uuid.to_string(), "cells": cells, "external_border": false, "header_border": false, "row_lines": true, "separators_width": 300_000, "separators_style": "dash", "locked": true }),
        )])
        .unwrap();
    let edited = tables(&engine).pop().unwrap();
    assert_eq!(texts(&edited)[5], "c5");
    assert_eq!(edited.border_stroke.width, -1);
    assert_eq!((edited.separators_stroke.width, edited.separators_stroke.style), (300_000, LineStyle::Dash));
    assert!(edited.locked && edited.stroke_rows && edited.stroke_columns && !edited.stroke_external);

    engine.undo().unwrap();
    assert!(texts(&tables(&engine).pop().unwrap()).iter().all(String::is_empty));
}

#[test]
fn a_table_on_a_back_layer_shows_its_columns_in_the_opposite_order() {
    let mut engine = board("edit-table-back", &footprint(""));
    let table = add(&mut engine, "B.SilkS");
    let cells: Vec<String> = (0..table.cells.len()).map(|at| format!("c{at}")).collect();
    engine.apply_batch(&[call("board.edit_table", json!({ "id": table.uuid.to_string(), "cells": cells }))]).unwrap();
    let stored = texts(&tables(&engine).pop().unwrap());
    assert_eq!(&stored[..4], ["c3", "c2", "c1", "c0"]);
}

#[test]
fn a_wrong_number_of_texts_and_a_wrong_layer_are_refused() {
    let mut engine = board("edit-table-refused", &footprint(""));
    let table = add(&mut engine, "F.SilkS");
    let id = table.uuid.to_string();
    for (args, word) in [(json!({ "id": id, "cells": ["a"] }), "texts are needed"), (json!({ "id": id, "layer": "Nowhere" }), "not an enabled layer")] {
        let error = engine.apply_batch(&[call("board.edit_table", args)]).unwrap_err().to_string();
        assert!(error.contains(word), "{error}");
    }
}

#[test]
fn cross_references_go_to_the_footprint_id_and_back_and_an_escaped_one_stays() {
    let engine = board("edit-table-refs", &footprint(""));
    let board = engine.design().pcb();
    let id = board.footprints[0].uuid;
    let stored = convert_cross_references_to_kiids(board, "a ${R1:VALUE} \\${R1:VALUE} ${ZZ:VALUE}");
    assert_eq!(stored, format!("a ${{{id}:VALUE}} \\${{R1:VALUE}} ${{ZZ:VALUE}}"));
    assert_eq!(convert_kiids_to_cross_references(board, &stored), "a ${R1:VALUE} \\${R1:VALUE} ${ZZ:VALUE}");
}

#[test]
fn a_cell_that_another_cell_covers_is_saved_empty_whatever_text_it_held_or_is_given() {
    let cell = |text: &str, start: i32, span: (i32, i32), uuid: u32| {
        format!(
            "(table_cell \"{text}\" (start {start} 0) (end {} 4) (margins 1 1 1 1) (span {} {}) (layer \"Dwgs.User\") (uuid \"00000000-0000-4000-8000-{uuid:012}\") (effects (font (size 1.27 1.27)) (justify left)))",
            start + 16,
            span.0,
            span.1
        )
    };
    let table = format!(
        "(table (column_count 2) (uuid \"00000000-0000-4000-8000-0000000000aa\") (layer \"Dwgs.User\") (border (external yes) (header yes) (stroke (width 0.15) (type dash))) \
         (separators (rows no) (cols yes) (stroke (width 0.24) (type dash))) (column_widths 16 16) (row_heights 4) (cells {} {}))",
        cell("kept", 0, (2, 1), 1),
        cell("stale", 16, (0, 1), 2)
    );
    let mut engine = board("edit-table-covered", &table);
    let loaded = tables(&engine).pop().unwrap();
    assert_eq!((loaded.cells[1].col_span, texts(&loaded)[1].as_str()), (0, "stale"), "the file holds text in the covered cell");
    engine
        .apply_batch(&[call("board.edit_table", json!({ "id": loaded.uuid.to_string(), "cells": ["new first", "new second"] }))])
        .unwrap();
    let saved = engine.design().render(crate::core::design::DocId::Board);
    assert!(saved.contains("(table_cell \"new first\""), "{saved}");
    assert!(saved.contains("(table_cell \"\""), "the covered cell is written with the empty text: {saved}");
    assert!(!saved.contains("stale") && !saved.contains("new second"), "{saved}");
    assert_eq!(texts(&tables(&engine).pop().unwrap()), ["new first", ""]);
}
