// Port of KiCad 10.0.8 pcbnew/plot_brditems_plotter.cpp (the PCB_TABLE_T cases of PlotBoardGraphicItem and
// PlotFootprintGraphicItems, PlotTableBorders) with pcbnew/pcb_table.cpp (DrawBorders).

use crate::geom::shape::Shape as GeomShape;
use crate::geom::shape_segment::ShapeSegment;
use crate::pcb::shape::LineStyle;
use crate::pcb::table::Table;
use crate::pcb::table_geom::draw_borders;
use crate::pcb::text_vars::table_cell_shown_text;
use crate::plot::gerber_metadata::{GbrMetadata, GBR_NETINFO_CMP};
use crate::plot::plotter::PlotTextMode;

use super::brditems::{metadata, BrdItemsPlotter};
use super::stroke::stroke;

impl BrdItemsPlotter<'_> {
    pub fn plot_table(&mut self, table: &Table, footprint: Option<usize>) {
        self.out.p().set_text_mode(PlotTextMode::Stroke);
        let board = self.board;
        for (index, cell) in table.cells.iter().enumerate() {
            let shown = table_cell_shown_text(board, footprint.map(|i| &*board.footprints[i]), table, index, 0);
            self.plot_textbox_text(&cell.textbox, &shown);
        }
        self.plot_table_borders(table, footprint);
        self.out.p().set_text_mode(self.opts.text_mode);
    }

    fn plot_table_borders(&mut self, table: &Table, footprint: Option<usize>) {
        if !self.layer_mask.contains(table.layer) {
            return;
        }
        let board = self.board;
        let mut gbr_metadata = GbrMetadata::default();
        if let Some(index) = footprint {
            gbr_metadata.set_cmp_reference(board.footprints[index].reference());
            gbr_metadata.set_net_attrib_type(GBR_NETINFO_CMP);
        }
        let md = metadata(self.format, &gbr_metadata);
        let settings = self.out.p().render_settings().clone();
        let out = &mut *self.out;
        for (a, b, line) in draw_borders(board, table) {
            let width = line.width;
            if matches!(line.style, LineStyle::Default | LineStyle::Solid) {
                out.p().thick_segment(a, b, width, md);
            } else {
                let segment = GeomShape::Segment(ShapeSegment::new(a, b, 0));
                stroke(&segment, line.style, width, &settings, &mut |p, q| out.p().thick_segment(p, q, width, md));
            }
        }
    }
}
