use kelvin_engine::core::Engine;
use kelvin_engine::geom::shape::ErrorLoc;
use kelvin_engine::kiid::Kiid;
use kelvin_engine::pcb::item_polygons::merge_primitives_as_polygon;
use kelvin_engine::pcb::polyline::file_poly;

use super::{board, resolve_item, ItemRef, PcbHandler};
use crate::enums::layer_from_proto;
use crate::kiapi::board::commands as bc;
use crate::kiapi::common::ApiResponseStatus;
use crate::server::{bad_request, unhandled};
use crate::utils::pack_poly_set;

impl PcbHandler {
    pub(super) fn handle_merge_primitives(&mut self, engine: &mut Engine, request: &bc::KelvinMergePrimitives) -> Result<bc::KelvinMergePrimitivesResponse, ApiResponseStatus> {
        if Self::validate_item_header_document(engine, request.header.as_ref()).is_err() {
            return Err(unhandled());
        }
        let id = request.pad.as_ref().and_then(|pad| Kiid::parse(&pad.value));
        let (_, board) = board(engine)?;
        let Some(ItemRef::Pad(pad, _)) = id.and_then(|id| resolve_item(board, self.board_uuid, id)) else {
            return Err(bad_request("the item is not a pad of the board"));
        };
        let error_location = if request.error_outside { ErrorLoc::Outside } else { ErrorLoc::Inside };
        let merged = merge_primitives_as_polygon(pad, layer_from_proto(request.layer), board.design.max_error, error_location);
        Ok(bc::KelvinMergePrimitivesResponse { header: request.header.clone(), merged: Some(pack_poly_set(&file_poly(&merged))) })
    }
}
