use kelvin_engine::core::Engine;
use kelvin_engine::pcb::item::Drawing;
use kelvin_engine::pcb::shape::ShapeType;

use super::{board, PcbHandler};
use crate::kiapi::board::commands as bc;
use crate::kiapi::common::types as ct;
use crate::kiapi::common::ApiResponseStatus;
use crate::server::unhandled;
use crate::utils::pack_vector2;

impl PcbHandler {
    pub(super) fn handle_get_arc_centers(&mut self, engine: &mut Engine, request: &bc::KelvinGetArcCenters) -> Result<bc::KelvinArcCentersResponse, ApiResponseStatus> {
        if Self::validate_item_header_document(engine, request.header.as_ref()).is_err() {
            return Err(unhandled());
        }
        let (_, board) = board(engine)?;
        let drawings = board.drawings.iter().chain(board.footprints.iter().flat_map(|footprint| footprint.drawings.iter()));
        let arcs = drawings
            .filter_map(|drawing| match drawing {
                Drawing::Shape(shape) if shape.base.shape == ShapeType::Arc => {
                    Some(bc::KelvinArcCenter { id: Some(ct::Kiid { value: shape.uuid.to_string() }), center: pack_vector2(shape.base.arc_center) })
                }
                _ => None,
            })
            .collect();
        Ok(bc::KelvinArcCentersResponse { header: request.header.clone(), arcs })
    }
}
