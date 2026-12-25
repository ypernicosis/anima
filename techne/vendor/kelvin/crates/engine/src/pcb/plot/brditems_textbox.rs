// Port of KiCad 10.0.8 pcbnew/plot_brditems_plotter.cpp (the PCB_TEXTBOX_T cases of PlotBoardGraphicItem and
// PlotFootprintGraphicItems) and pcbnew/pcb_textbox.cpp (TransformTextToPolySet).

use crate::geom::shape::ErrorLoc;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::pcb::board::Board;
use crate::pcb::shape::Shape;
use crate::pcb::text::Text;
use crate::pcb::textbox::TextBox;
use crate::pcb::textbox_geom::{textbox_draw_pos, textbox_shape_to_polygon};
use crate::pcb::text_vars::textbox_shown_text;
use crate::plot::plotter::PlotTextMode;

use super::brditems::BrdItemsPlotter;
use super::brditems_text::text_to_poly_set;

impl BrdItemsPlotter<'_> {
    pub fn plot_textbox(&mut self, textbox: &TextBox, footprint: Option<usize>) {
        self.out.p().set_text_mode(PlotTextMode::Stroke);
        let board = self.board;
        let shown = textbox_shown_text(board, footprint.map(|index| &*board.footprints[index]), textbox, 0);
        self.plot_textbox_text(textbox, &shown);
        if textbox.border_enabled {
            let mut shape = Shape::new(textbox.shape.shape);
            shape.base = textbox.shape.clone();
            shape.layer = textbox.layer;
            self.plot_shape(&shape, footprint);
        }
        self.out.p().set_text_mode(self.opts.text_mode);
    }

    pub(super) fn plot_textbox_text(&mut self, textbox: &TextBox, shown: &str) {
        let text = textbox_text(self.board, textbox);
        let knockout_box = textbox.knockout.then_some(textbox);
        self.plot_shown_text(&text, knockout_box, shown, textbox.text.angle, textbox.layer, textbox.knockout, false);
    }
}

pub(crate) fn textbox_text(board: &Board, textbox: &TextBox) -> Text {
    let mut text = Text { base: textbox.text.clone(), layer: textbox.layer, knockout: false, locked: textbox.locked, uuid: textbox.uuid };
    text.base.pos = textbox_draw_pos(board, textbox, false);
    text.base.multiline = true;
    text
}

pub(crate) fn textbox_text_to_poly_set(board: &Board, textbox: &TextBox, shown: &str, max_error: i32) -> ShapePolySet {
    let text_shape = text_to_poly_set(&textbox_text(board, textbox), shown, textbox.text.angle, 0, max_error, ErrorLoc::Inside);
    if !textbox.knockout {
        return text_shape;
    }
    let mut final_poly = ShapePolySet::new();
    textbox_shape_to_polygon(textbox, &mut final_poly, 0, max_error, ErrorLoc::Inside);
    final_poly.boolean_subtract(&text_shape);
    final_poly
}
