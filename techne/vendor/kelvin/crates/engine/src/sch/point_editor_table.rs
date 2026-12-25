// Port of KiCad 10.0.8 common/tool/point_editor_behavior.cpp (EDA_TABLECELL_POINT_EDIT_BEHAVIOR) and eeschema/tools/sch_point_editor.cpp (SCH_TABLECELL_POINT_EDIT_BEHAVIOR).

use crate::geom::V2;
use crate::geom::eda_angle::EdaAngle;
use crate::pcb::point_editor::{EditPoints, Edited};

use super::items::Table;

const COL_WIDTH: usize = 0;
const ROW_HEIGHT: usize = 1;

pub fn table_cell_points(table: &Table, cell: usize) -> EditPoints {
    let (start, end) = (table.cells[cell].start, table.cells[cell].end);
    let mut points = EditPoints::default();
    points.add_point(end - V2::new(0, (end.y - start.y) / 2));
    points.add_point(end - V2::new((end.x - start.x) / 2, 0));
    points
}

pub fn move_table_cell_point(table: &mut Table, cell: usize, edited: Edited, to: V2) -> bool {
    if !matches!(edited, Edited::Point(COL_WIDTH | ROW_HEIGHT)) {
        return false;
    }
    let columns = table.column_count.max(1) as usize;
    let (column, row) = ((cell % columns) as i32, (cell / columns) as i32);
    let (col_span, row_span) = table.cells[cell].span.unwrap_or((1, 1));
    let rotated = !EdaAngle::degrees(table.cells[cell].text.angle).is_horizontal();
    let (start, end) = (table.cells[cell].start, &mut table.cells[cell].end);
    let sets_column = (edited == Edited::Point(ROW_HEIGHT)) == rotated;
    if edited == Edited::Point(COL_WIDTH) {
        end.x = to.x;
    } else {
        end.y = to.y;
    }
    let end = *end;
    if sets_column {
        let mut width = if rotated { (end.y - start.y).abs() } else { end.x - start.x };
        for offset in 0..col_span - 1 {
            width -= table.column_width(column + offset);
        }
        table.column_widths.insert(column + col_span - 1, width);
    } else {
        let mut height = if rotated { end.x - start.x } else { end.y - start.y };
        for offset in 0..row_span - 1 {
            height -= table.row_height(row + offset);
        }
        table.row_heights.insert(row + row_span - 1, height);
    }
    table.normalize();
    true
}
