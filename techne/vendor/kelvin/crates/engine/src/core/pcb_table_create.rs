// Port of KiCad 10.0.8 pcbnew/tools/drawing_tool.cpp (DrawTable: the first click, the cell grid that follows the
// cursor, the second click), pcbnew/pcb_table.cpp (PCB_TABLE( parent, lineWidth ), Normalize), pcbnew/pcb_tablecell.cpp
// (PCB_TABLECELL( parent )) and pcbnew/dialogs/dialog_table_properties.cpp (TransferDataFromWindow with the dialog's
// own values).

use crate::geom::V2;
use crate::geom::util::ki_round;
use crate::pcb::item::Drawing;
use crate::pcb::layer::PcbLayerId;
use crate::pcb::shape::{LineStyle, Stroke};
use crate::pcb::table::{Table, TableCell};
use crate::pcb::textbox::TextBox;
use crate::project::Project;

use super::args::{ArgDef, ArgKind, Args};
use super::commands::CommandDef;
use super::commit::Commit;
use super::design::Design;
use super::pcb_draw::{DOCUMENT, add_drawing, drawing_layer_of, line_thickness, point, target_board};
use super::pcb_text::{is_back_layer, text_defaults};
use super::CommandError;

pub(super) const ADD_TABLE: CommandDef = CommandDef {
    name: "board.add_table",
    effects: &[],
    title: "Draw a table",
    description: "Draws a table with empty cells as KiCad's Draw Tables tool commits it when the dialog closes with OK \
                  and nothing changed: the first corner is the top left corner, the columns are 15 text widths wide and \
                  the rows 3 text heights high as far as the second corner allows (at least one of each, a cell is at \
                  least 5 text widths wide and 3 text heights high), the cell size is rounded to the grid when one is \
                  given, the border, the header separator and the separators are solid lines of the layer's line width.",
    args: &[
        ArgDef::new("layer", ArgKind::Text, "The layer of the table: a layer name of the board, such as F.SilkS.").required(),
        ArgDef::new("start", ArgKind::Point, "The top left corner, [x, y] in nanometres.").required(),
        ArgDef::new("end", ArgKind::Point, "The corner that sets the size of the table, [x, y] in nanometres.").required(),
        ArgDef::new("grid", ArgKind::Point, "The grid size [x, y] in nanometres that the cell size is rounded to; without it no rounding."),
        DOCUMENT,
    ],
    kicad_actions: &["pcbnew.InteractiveDrawing.drawTable"],
    run: add_table,
};

pub fn table_preview(design: &Design, project: Option<&Project>, json: &serde_json::Value) -> Result<Table, CommandError> {
    let args = Args::parse(ADD_TABLE.args, json)?;
    build_table(design, project, &args)
}

fn add_table(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let table = build_table(commit.design(), commit.project(), args)?;
    add_drawing(commit, args, Drawing::Table(Box::new(table)))
}

pub(super) fn empty_table(col_count: i32, width: i32, layer: PcbLayerId) -> Table {
    Table {
        col_count,
        col_widths: Vec::new(),
        row_heights: Vec::new(),
        cells: Vec::new(),
        stroke_external: true,
        stroke_header_separator: true,
        border_stroke: Stroke::new(width, LineStyle::Default),
        stroke_rows: true,
        stroke_columns: true,
        separators_stroke: Stroke::new(width, LineStyle::Default),
        layer,
        locked: false,
        uuid: crate::kiid::Kiid::random(),
    }
}

fn build_table(design: &Design, project: Option<&Project>, args: &Args) -> Result<Table, CommandError> {
    let layer = drawing_layer_of(design, args)?;
    let (origin, end) = (point(args, "start")?, point(args, "end")?);
    let font_size = text_defaults(project, layer).size;
    let requested = end - origin;
    let col_count = (requested.x / (font_size.x * 15)).max(1);
    let row_count = (requested.y / (font_size.y * 3)).max(1);
    let mut cell_size = V2::new((font_size.x * 5).max(requested.x / col_count), (font_size.y * 3).max(requested.y / row_count));
    if let Some([grid_x, grid_y]) = args.opt_point("grid") {
        let (grid_x, grid_y) = (i32::try_from(grid_x).unwrap_or(0), i32::try_from(grid_y).unwrap_or(0));
        if grid_x > 0 && grid_y > 0 {
            cell_size = V2::new(ki_round(f64::from(cell_size.x) / f64::from(grid_x)) * grid_x, ki_round(f64::from(cell_size.y) / f64::from(grid_y)) * grid_y);
        }
    }
    let mut table = empty_table(col_count, line_thickness(project, layer), layer);
    let mirrored = is_back_layer(&*target_board(design, args)?, layer);
    for col in 0..col_count as usize {
        table.set_col_width(col, cell_size.x);
    }
    for row in 0..row_count as usize {
        table.set_row_height(row, cell_size.y);
        for col in 0..col_count {
            let mut textbox = TextBox::default();
            textbox.layer = layer;
            textbox.text.mirrored = mirrored;
            textbox.shape.start = origin + V2::new(col * cell_size.x, row as i32 * cell_size.y);
            textbox.shape.end = textbox.shape.start + cell_size;
            table.cells.push(TableCell { textbox, col_span: 1, row_span: 1 });
        }
    }
    table.normalize();
    Ok(table)
}
