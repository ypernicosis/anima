// Port of KiCad 10.0.8 common/tool/point_editor_behavior.cpp (EDA_TABLECELL_POINT_EDIT_BEHAVIOR) and pcbnew/tools/pcb_point_editor.cpp (PCB_TABLECELL_POINT_EDIT_BEHAVIOR).

use crate::geom::V2;
use super::trigo::rotate_point_about;

use super::point_editor::{EditPoints, Edited};
use super::shape::ShapeType;
use super::table::Table;

const COL_WIDTH: usize = 0;
const ROW_HEIGHT: usize = 1;

fn midpoint(a: V2, b: V2) -> V2 {
    V2::new((a.x + b.x) / 2, (a.y + b.y) / 2)
}

fn corners(table: &Table, cell: usize) -> [V2; 4] {
    let shape = &table.cells[cell].textbox.shape;
    let (start, end) = (shape.start, shape.end);
    [start, V2::new(end.x, start.y), end, V2::new(start.x, end.y)]
}

fn edge_midpoint(table: &Table, cell: usize, point: usize) -> V2 {
    let corners = corners(table, cell);
    if point == COL_WIDTH { midpoint(corners[1], corners[2]) } else { midpoint(corners[2], corners[3]) }
}

pub fn make_table_cell_points(table: &Table, cell: usize) -> Option<EditPoints> {
    if table.cells.get(cell)?.textbox.shape.shape != ShapeType::Rectangle {
        return None;
    }
    let mut points = EditPoints::default();
    points.add_point(edge_midpoint(table, cell, COL_WIDTH));
    points.add_point(edge_midpoint(table, cell, ROW_HEIGHT));
    Some(points)
}

fn unturned(table: &Table, cell: usize, point: V2) -> V2 {
    let textbox = &table.cells[cell].textbox;
    let (start, end) = (textbox.shape.start, textbox.shape.end);
    let low = V2::new(start.x.min(end.x), start.y.min(end.y));
    let high = V2::new(start.x.max(end.x), start.y.max(end.y));
    let centre = V2::new(low.x + (high.x - low.x) / 2, low.y + (high.y - low.y) / 2);
    rotate_point_about(point, centre, -textbox.text.angle)
}

pub fn update_table_cell(table: &mut Table, cell: usize, edited: Edited, to: V2) {
    let columns = usize::try_from(table.col_count).unwrap_or(0).max(1);
    let (column, row) = (cell % columns, cell / columns);
    let (col_span, row_span) = (table.cells[cell].col_span.max(1) as usize, table.cells[cell].row_span.max(1) as usize);
    let target = unturned(table, cell, to);
    match edited {
        Edited::Point(COL_WIDTH) => {
            let shape = &mut table.cells[cell].textbox.shape;
            shape.end.x = target.x;
            let mut width = shape.end.x - shape.start.x;
            for offset in 0..col_span - 1 {
                width -= table.col_width(column + offset);
            }
            table.set_col_width(column + col_span - 1, width);
        }
        Edited::Point(ROW_HEIGHT) => {
            let shape = &mut table.cells[cell].textbox.shape;
            shape.end.y = target.y;
            let mut height = shape.end.y - shape.start.y;
            for offset in 0..row_span - 1 {
                height -= table.row_height(row + offset);
            }
            table.set_row_height(row + row_span - 1, height);
        }
        _ => return,
    }
    table.normalize();
}
