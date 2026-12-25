use rayon::prelude::*;

use crate::geom::shape_poly_set::ShapePolySet;
use crate::pcb::layer::*;
use crate::settings::layer_ids::{LAYER_3D_SOLDERMASK_BOTTOM, LAYER_3D_SOLDERMASK_TOP};

use super::board_adapter::{BoardAdapter, LayerFlags};
use super::layer_items::Layers;
use super::ViewerError;

const OUTER_TECH_LAYERS: [PcbLayerId; 6] = [B_PASTE, F_PASTE, B_SILKS, F_SILKS, B_MASK, F_MASK];

struct Copper {
    layer: PcbLayerId,
    all: ShapePolySet,
    plated: ShapePolySet,
}

impl BoardAdapter {
    pub(super) fn create_outer_polygons(&mut self) -> Result<(), ViewerError> {
        let visible = self.visible_layers();
        let differentiate = self.differentiate_plated_copper();
        let mut enabled = visible.clone();
        if self.cfg.render_subtract_mask_from_silk || differentiate {
            enabled.set(LAYER_3D_SOLDERMASK_TOP, true);
            enabled.set(LAYER_3D_SOLDERMASK_BOTTOM, true);
        }
        let (tech, copper) = rayon::join(
            || OUTER_TECH_LAYERS.par_iter().filter(|layer| self.is_3d_layer_enabled(**layer, &enabled)).map(|&layer| Ok((layer, self.tech_layer_polygon(layer, &visible)?))).collect::<Result<Vec<_>, ViewerError>>(),
            || [F_CU, B_CU].par_iter().filter(|layer| self.is_3d_layer_enabled(**layer, &visible)).map(|&layer| self.outer_copper(layer, &visible, differentiate)).collect::<Result<Vec<_>, ViewerError>>(),
        );
        let mut layers = Layers { layers_poly: tech?.into_iter().collect(), ..Layers::default() };
        let mut plated = Vec::new();
        for copper in copper? {
            layers.layers_poly.insert(copper.layer, copper.all);
            plated.push((copper.layer, copper.plated));
        }
        if self.cfg.render_show_zones {
            for zone in &self.board.zones {
                for layer in zone.layers.seq() {
                    if let Some(poly) = layers.layers_poly.get_mut(&layer) {
                        poly.append_set(&zone.fill_poly_set(layer));
                    }
                }
            }
        }
        if differentiate {
            for (layer, mut exposed) in plated {
                let (mask, slot) = if layer == F_CU { (F_MASK, &mut layers.front_plated_copper_polys) } else { (B_MASK, &mut layers.back_plated_copper_polys) };
                if let Some(mask) = layers.layers_poly.get(&mask) {
                    exposed.boolean_intersection(mask);
                }
                if let Some(copper) = layers.layers_poly.get_mut(&layer) {
                    copper.boolean_subtract(&exposed);
                }
                *slot = Some(exposed);
            }
        } else {
            for layer in [F_CU, B_CU] {
                if let Some(copper) = layers.layers_poly.get_mut(&layer) {
                    copper.clear_arcs();
                    copper.simplify();
                }
            }
        }
        self.layers = layers;
        Ok(())
    }

    fn outer_copper(&self, layer: PcbLayerId, visible: &LayerFlags, differentiate: bool) -> Result<Copper, ViewerError> {
        let max_error = self.max_error();
        let (mut all, mut plated) = (ShapePolySet::new(), ShapePolySet::new());
        for (index, track) in self.board.tracks.iter().enumerate() {
            if let crate::pcb::track::BoardTrack::Track(segment) = track {
                if !self.is_3d_layer_enabled(segment.layer, visible) {
                    continue;
                }
            }
            if !self.track_is_on_layer(track, layer) {
                continue;
            }
            if differentiate {
                self.track_to_polygon(track, &mut plated, layer, 0);
            }
            if !matches!(track, crate::pcb::track::BoardTrack::Via(_)) || self.via_flash_layer(index, layer) {
                self.track_to_polygon(track, &mut all, layer, 0);
            }
        }
        for footprint in 0..self.board.footprints.len() {
            if differentiate {
                self.footprint_contours(footprint, layer, visible, &mut plated)?;
            }
            self.footprint_contours(footprint, layer, visible, &mut all)?;
        }
        for (index, item) in self.board.drawings.iter().enumerate() {
            if !self.drawing_is_on_layer(index, layer) {
                continue;
            }
            if differentiate {
                self.drawing_contours(item, layer, 0, max_error, &mut plated)?;
            }
            self.drawing_contours(item, layer, 0, 0, &mut all)?;
        }
        if differentiate && self.cfg.render_show_zones {
            for zone in &self.board.zones {
                if zone.layers.contains(layer) && zone.fills.contains_key(&layer) {
                    plated.append_set(&zone.fill_poly_set(layer));
                }
            }
        }
        Ok(Copper { layer, all, plated })
    }
}
