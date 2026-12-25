// Port of KiCad 10.0.8 pcbnew/length_delay_calculation/length_delay_calculation_item.h and length_delay_calculation_item.cpp.

use std::collections::BTreeMap;

use crate::geom::shape_circle::ShapeCircle;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::V2;
use crate::pcb::layer::{Lset, PcbLayerId, UNDEFINED_LAYER};
use crate::pcb::pad::PadAttrib;
use crate::pcb::track::is_copper_layer_lower_than;
use crate::project::project_file::NetClass;

#[derive(Clone, Debug)]
pub struct LengthPad {
    pub position: V2,
    pub effective_polygons: BTreeMap<PcbLayerId, ShapePolySet>,
    pub flashed_layers: Lset,
    pub layer_set: Lset,
    pub attribute: PadAttrib,
    pub footprint_layer: PcbLayerId,
    pub pad_to_die_length: i32,
    pub pad_to_die_delay: i32,
}

impl LengthPad {
    pub fn get_position(&self) -> V2 {
        self.position
    }

    pub fn get_effective_polygon(&self, layer: PcbLayerId) -> Option<&ShapePolySet> {
        self.effective_polygons.get(&layer)
    }

    pub fn flash_layer(&self, layer: PcbLayerId) -> bool {
        self.flashed_layers.contains(layer)
    }
}

#[derive(Clone, Debug)]
pub struct LengthVia {
    pub position: V2,
    pub layer: PcbLayerId,
    pub start_layer: PcbLayerId,
    pub end_layer: PcbLayerId,
    pub top_layer: PcbLayerId,
    pub bottom_layer: PcbLayerId,
    pub flashed_shapes: BTreeMap<PcbLayerId, ShapeCircle>,
    pub unique_layer_widths: Vec<i32>,
    pub connected_pad: Option<LengthPad>,
}

impl LengthVia {
    pub fn get_position(&self) -> V2 {
        self.position
    }

    pub fn get_effective_shape(&self, layer: PcbLayerId) -> Option<&ShapeCircle> {
        self.flashed_shapes.get(&layer)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemType {
    Unknown,
    Pad,
    Line,
    Via,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeStatus {
    Unmerged,
    MergedInUse,
    MergedRetired,
}

#[derive(Clone, Debug)]
pub struct LengthDelayCalculationItem<'a> {
    pub pad: Option<&'a LengthPad>,
    pub line: ShapeLineChain,
    pub via: Option<&'a LengthVia>,
    pub layer_start: PcbLayerId,
    pub layer_end: PcbLayerId,
    pub merge_status: MergeStatus,
    pub type_: ItemType,
    pub net_class: Option<&'a NetClass>,
}

impl Default for LengthDelayCalculationItem<'_> {
    fn default() -> Self {
        LengthDelayCalculationItem {
            pad: None,
            line: ShapeLineChain::new(),
            via: None,
            layer_start: UNDEFINED_LAYER,
            layer_end: UNDEFINED_LAYER,
            merge_status: MergeStatus::Unmerged,
            type_: ItemType::Unknown,
            net_class: None,
        }
    }
}

impl<'a> LengthDelayCalculationItem<'a> {
    pub fn type_(&self) -> ItemType {
        self.type_
    }

    pub fn set_pad(&mut self, pad: &'a LengthPad) {
        self.type_ = ItemType::Pad;
        self.pad = Some(pad);
    }

    pub fn get_pad(&self) -> &'a LengthPad {
        self.pad.expect("item proxies no pad")
    }

    pub fn set_line(&mut self, line: ShapeLineChain) {
        self.type_ = ItemType::Line;
        self.line = line;
    }

    pub fn get_line(&self) -> &ShapeLineChain {
        &self.line
    }

    pub fn set_via(&mut self, via: &'a LengthVia) {
        self.type_ = ItemType::Via;
        self.via = Some(via);
    }

    pub fn get_via(&self) -> &'a LengthVia {
        self.via.expect("item proxies no via")
    }

    pub fn set_layers(&mut self, start: PcbLayerId, end: PcbLayerId) {
        if end != UNDEFINED_LAYER && is_copper_layer_lower_than(start, end) {
            self.layer_start = end;
            self.layer_end = start;
        } else {
            self.layer_start = start;
            self.layer_end = end;
        }
    }

    pub fn set_merge_status(&mut self, status: MergeStatus) {
        self.merge_status = status;
    }

    pub fn get_merge_status(&self) -> MergeStatus {
        self.merge_status
    }

    pub fn get_layers(&self) -> (PcbLayerId, PcbLayerId) {
        (self.layer_start, self.layer_end)
    }

    pub fn get_start_layer(&self) -> PcbLayerId {
        self.layer_start
    }

    pub fn get_end_layer(&self) -> PcbLayerId {
        self.layer_end
    }

    pub fn calculate_via_layers(&mut self, enabled_layers: Lset, is_connected_on_layer: impl Fn(PcbLayerId) -> bool) {
        let mut top_layer = UNDEFINED_LAYER;
        let mut bottom_layer = UNDEFINED_LAYER;

        for layer in enabled_layers.cu_stack() {
            if is_connected_on_layer(layer) {
                if top_layer == UNDEFINED_LAYER {
                    top_layer = layer;
                } else {
                    bottom_layer = layer;
                }
            }
        }

        let via = self.get_via();
        if top_layer == UNDEFINED_LAYER {
            top_layer = via.top_layer;
        }
        if bottom_layer == UNDEFINED_LAYER {
            bottom_layer = via.bottom_layer;
        }
        self.set_layers(top_layer, bottom_layer);
    }

    pub fn set_effective_net_class(&mut self, net_class: Option<&'a NetClass>) {
        self.net_class = net_class;
    }

    pub fn get_effective_net_class(&self) -> Option<&'a NetClass> {
        self.net_class
    }
}
