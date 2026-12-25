// Port of KiCad 10.0.8 pcbnew/pcb_painter.cpp (PCB_PAINTER::draw( const PCB_BARCODE* )) and pcbnew/pcb_barcode.cpp (ViewGetLOD).

use kelvin_engine::geom::shape::ErrorLoc;
use kelvin_engine::geom::shape_poly_set::ShapePolySet;
use kelvin_engine::pcb::barcode::Barcode;
use kelvin_engine::pcb::footprint::Footprint;
use kelvin_engine::pcb::layer::Lset;
use kelvin_engine::settings::layer_ids::*;

use super::{deps, Painter, LOD_SHOW};
use crate::pcb::color::ItemClass;

impl Painter<'_> {
    pub fn paint_barcode(&mut self, barcode: &Barcode, fp: Option<&Footprint>) {
        self.class = ItemClass::Other;
        self.deps |= deps::VISIBILITY | deps::ACTIVE_LAYER;
        let mut layers = vec![barcode.layer.0];
        if barcode.locked || fp.is_some_and(|f| f.locked) {
            layers.push(LAYER_LOCKED_ITEM_SHADOW);
        }
        for view_layer in layers {
            if self.private_layer_hides(fp, Lset::of(&[barcode.layer]), view_layer) {
                continue;
            }
            if view_layer == LAYER_LOCKED_ITEM_SHADOW && !self.is_layer_visible(barcode.layer.0) {
                continue;
            }
            self.on(view_layer, view_layer, LOD_SHOW);
            self.set_fill(true, false);
            let board = self.st.board;
            let mut shape = ShapePolySet::new();
            if view_layer == LAYER_LOCKED_ITEM_SHADOW {
                let assembled = barcode.assemble(board, fp);
                barcode.bounding_hull(&assembled, &mut shape, barcode.layer, self.locked_shadow_margin);
            } else {
                barcode.transform_shape_to_polygon(board, fp, &mut shape, barcode.layer, 0, self.max_error, ErrorLoc::Inside);
            }
            if shape.outline_count() != 0 {
                self.gal.draw_poly_set(&shape);
            }
        }
    }
}
