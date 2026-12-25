// Port of KiCad 10.0.8 pcbnew/tools/edit_tool.cpp (EDIT_TOOL::copyToClipboardAsText: the shown text of a text, a field, a dimension, a text box, a table cell or a table).

use crate::kiid::Kiid;
use crate::pcb::board::Board;
use crate::pcb::footprint::Footprint;
use crate::pcb::item::Drawing;
use crate::pcb::table::Table;
use crate::pcb::text_vars::{field_shown_text, shown_text, table_cell_shown_text, textbox_shown_text};

use super::design::Design;
use super::footprint_edit::child_document;
use super::pcb_clipboard::holds;

fn table_text(board: &Board, footprint: Option<&Footprint>, table: &Table) -> String {
    let columns = usize::try_from(table.col_count).unwrap_or(0).max(1);
    let rows: Vec<String> = (0..table.row_count())
        .map(|row| (0..columns).filter(|column| row * columns + column < table.cells.len()).map(|column| table_cell_shown_text(board, footprint, table, row * columns + column, 0)).collect::<Vec<_>>().join("\t"))
        .collect();
    rows.join("\n")
}

fn drawing_text(board: &Board, footprint: Option<&Footprint>, drawing: &Drawing, id: Kiid) -> Option<String> {
    match drawing {
        Drawing::Text(text) if text.uuid == id => Some(shown_text(board, footprint, text, 0)),
        Drawing::Dimension(dimension) if dimension.text.uuid == id => Some(shown_text(board, footprint, &dimension.text, 0)),
        Drawing::TextBox(text_box) if text_box.uuid == id => Some(textbox_shown_text(board, footprint, text_box, 0)),
        Drawing::Table(table) if table.uuid == id => Some(table_text(board, footprint, table)),
        Drawing::Table(table) => table.cells.iter().position(|cell| cell.textbox.uuid == id).map(|index| table_cell_shown_text(board, footprint, table, index, 0)),
        _ => None,
    }
}

fn footprint_text(board: &Board, footprint: &Footprint, id: Kiid) -> Option<String> {
    if let Some(field) = footprint.fields.iter().find(|field| field.text.uuid == id) {
        return Some(field_shown_text(board, footprint, field, 0));
    }
    footprint.drawings.iter().find_map(|drawing| drawing_text(board, Some(footprint), drawing, id))
}

pub(super) fn board_text(design: &Design, id: Kiid) -> Option<String> {
    if let Ok(doc) = child_document(design, id) {
        let footprint = design.footprint(doc);
        return Some(footprint_text(&Board::default(), footprint, id).unwrap_or_default());
    }
    if design.board.is_none() {
        return None;
    }
    let board = design.pcb();
    if let Some(text) = board.drawings.iter().find_map(|drawing| drawing_text(board, None, drawing, id)) {
        return Some(text);
    }
    if let Some(text) = board.footprints.iter().find_map(|footprint| footprint_text(board, footprint, id)) {
        return Some(text);
    }
    holds(design, id).then(String::new)
}
