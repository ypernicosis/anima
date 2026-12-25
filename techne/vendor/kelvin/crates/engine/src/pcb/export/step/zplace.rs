// Port of KiCad 10.0.8 pcbnew/exporters/step/step_pcb_model.cpp (getLayerZPlacement, getCopperLayerZPlacement, getStackupBodyThickness, getBoardBodyZPlacement).

use crate::pcb::layer::*;
use crate::pcb::setup::{Stackup, StackupItemType};

const SILKSCREEN_ABOVE_COPPER: f64 = 0.04;
const SOLDERMASK_ABOVE_COPPER: f64 = 0.015;
pub const BOARD_THICKNESS_MIN_MM: f64 = 0.1;
pub const BOARD_THICKNESS_DEFAULT_MM: f64 = 1.6;

fn iu_to_mm(iu: i32) -> f64 {
    f64::from(iu) / 1e6
}

pub struct ZPlacement<'a> {
    pub stackup: &'a Stackup,
}

impl ZPlacement<'_> {
    pub fn layer(&self, layer: PcbLayerId) -> (f64, f64) {
        if layer.is_copper() {
            return self.copper_layer(layer);
        }
        if layer.is_front() {
            let (position, thickness) = self.copper_layer(F_CU);
            let top = position.max(position + thickness);
            let z = if layer == F_SILKS { top + SILKSCREEN_ABOVE_COPPER } else { top + SOLDERMASK_ABOVE_COPPER };
            return (z, 0.0);
        }
        let (position, thickness) = self.copper_layer(B_CU);
        let bottom = position.min(position + thickness);
        let z = if layer == B_SILKS { bottom - SILKSCREEN_ABOVE_COPPER } else { bottom - SOLDERMASK_ABOVE_COPPER };
        (z, -0.0)
    }

    fn copper_layer(&self, layer: PcbLayerId) -> (f64, f64) {
        let (mut z, mut thickness) = (0i32, 0i32);
        let mut was_prepreg = false;
        for item in self.stackup.items.iter().rev() {
            match item.item_type {
                StackupItemType::Copper => {
                    let item_thickness = item.sublayers[0].thickness;
                    if layer == B_CU {
                        thickness = -item_thickness;
                        break;
                    }
                    if was_prepreg && item.layer != F_CU {
                        z += item_thickness;
                        thickness = -item_thickness;
                    } else {
                        thickness = item_thickness;
                    }
                    if item.layer == layer {
                        break;
                    }
                    if !was_prepreg && item.layer != B_CU {
                        z += item_thickness;
                    }
                }
                StackupItemType::Dielectric => {
                    was_prepreg = item.type_name == "prepreg";
                    thickness = item.sublayers.iter().map(|sublayer| sublayer.thickness).sum();
                    z += thickness;
                }
                _ => {}
            }
        }
        (iu_to_mm(z), iu_to_mm(thickness))
    }

    fn stackup_body_thickness(&self) -> f64 {
        let mut thickness = 0;
        for item in &self.stackup.items {
            match item.item_type {
                StackupItemType::Dielectric => thickness += item.sublayers.iter().map(|sublayer| sublayer.thickness).sum::<i32>(),
                StackupItemType::Copper if item.layer.is_copper() && item.layer != F_CU && item.layer != B_CU => thickness += item.sublayers[0].thickness,
                _ => {}
            }
        }
        iu_to_mm(thickness)
    }

    pub fn board_body(&self) -> (f64, f64, Option<f64>) {
        let (front_position, front_thickness) = self.layer(F_CU);
        let (back_position, back_thickness) = self.layer(B_CU);
        let top = front_position.min(front_position + front_thickness);
        let bottom = back_position.max(back_position + back_thickness);
        let mut thickness = top - bottom;
        if thickness >= BOARD_THICKNESS_MIN_MM {
            return (bottom, thickness, None);
        }
        thickness = self.stackup_body_thickness();
        if thickness < BOARD_THICKNESS_MIN_MM {
            thickness = BOARD_THICKNESS_DEFAULT_MM;
        }
        (0.0, thickness, Some(thickness))
    }
}
