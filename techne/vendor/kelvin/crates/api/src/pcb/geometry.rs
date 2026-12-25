// Port of KiCad 10.0.8 pcbnew/api/api_handler_pcb.cpp (handleGetBoundingBox, handleGetPadShapeAsPolygon,
// handleCheckPadstackPresenceOnLayers) and common/api/api_handler_editor.cpp (handleHitTest).

use kelvin_engine::core::Engine;
use kelvin_engine::core::pcb_item_reads::{self, item_bounding_box, pad_outline};
use kelvin_engine::geom::V2;
use kelvin_engine::kiid::Kiid;
use kelvin_engine::pcb::design_settings::BoardDesignSettings;
use kelvin_engine::pcb::expr::item::ItemId;
use kelvin_engine::pcb::expr::ExprBoard;
use kelvin_engine::properties::ItemRef as ExprItem;
use kelvin_engine::pcb::item_hit::{drawing_hit_point, footprint_hit_point, pad_hit_point, point_hit_point, text_hit_point, track_hit_point, zone_hit_point};
use kelvin_engine::pcb::layer::Lset;

use super::info::validate_document;
use super::{board, PcbHandler};
use crate::enums::{layer_from_proto, layer_to_proto};
use crate::kiapi::board::commands as bc;
use crate::kiapi::common::commands as cmd;
use crate::kiapi::common::types as ct;
use crate::kiapi::common::{ApiResponseStatus, ApiStatusCode};
use crate::server::{bad_request, status, unhandled};
use crate::utils::{pack_box2, pack_poly_line, unpack_vector2};

pub(super) fn with_expr_board<R>(engine: &Engine, look: impl FnOnce(&ExprBoard, &BoardDesignSettings) -> R) -> Result<R, ApiResponseStatus> {
    board(engine)?;
    pcb_item_reads::with_expr_board(engine, look).ok_or_else(|| bad_request("the board has no connectivity data"))
}

impl PcbHandler {
    pub(super) fn handle_get_bounding_box(&self, engine: &Engine, request: &cmd::GetBoundingBox) -> Result<cmd::GetBoundingBoxResponse, ApiResponseStatus> {
        if Self::validate_item_header_document(engine, request.header.as_ref()).is_err() {
            return Err(unhandled());
        }
        let include_text = request.mode() == cmd::BoundingBoxMode::BbmItemAndChildText;
        with_expr_board(engine, |expr, _| {
            let mut response = cmd::GetBoundingBoxResponse::default();
            for id in &request.items {
                let Some(item) = Kiid::parse(&id.value).and_then(|uuid| expr.item_by_uuid(&uuid)) else { continue };
                let bbox = item_bounding_box(expr, item, include_text);
                response.items.push(ct::Kiid { value: id.value.clone() });
                response.boxes.push(pack_box2(bbox.position(), V2::new(bbox.size().x as i32, bbox.size().y as i32)));
            }
            response
        })
    }

    pub(super) fn handle_hit_test(&self, engine: &Engine, request: &cmd::HitTest) -> Result<cmd::HitTestResponse, ApiResponseStatus> {
        if Self::validate_item_header_document(engine, request.header.as_ref()).is_err() {
            return Err(unhandled());
        }
        let position = unpack_vector2(request.position.as_ref(), "position")?;
        let accuracy = request.tolerance;
        let hit = with_expr_board(engine, |expr, _| {
            let board = expr.board;
            let Some(item) = request.id.as_ref().and_then(|id| Kiid::parse(&id.value)).and_then(|uuid| expr.item_by_uuid(&uuid)) else {
                return Err(bad_request("the requested item ID is not present in the given document"));
            };
            let max_error = board.design.max_error;
            let hit = match item {
                ItemId::Track(index) => Some(track_hit_point(&board.tracks[index as usize], position, accuracy)),
                ItemId::Drawing(index) => drawing_hit_point(board, None, &board.drawings[index as usize], position, accuracy),
                ItemId::Zone(index) => Some(zone_hit_point(&board.zones[index as usize], position, accuracy)),
                ItemId::Footprint(index) => footprint_hit_point(board, &board.footprints[index as usize], position, accuracy),
                ItemId::Field { footprint, field } => {
                    let footprint = &board.footprints[footprint as usize];
                    Some(text_hit_point(board, Some(footprint), &footprint.fields[field as usize].text, position, accuracy))
                }
                ItemId::Pad { footprint, pad } => Some(pad_hit_point(&board.footprints[footprint as usize].pads[pad as usize], position, accuracy, max_error)),
                ItemId::FpDrawing { footprint, drawing } => {
                    let footprint = &board.footprints[footprint as usize];
                    drawing_hit_point(board, Some(footprint), &footprint.drawings[drawing as usize], position, accuracy)
                }
                ItemId::FpZone { footprint, zone } => Some(zone_hit_point(&board.footprints[footprint as usize].zones[zone as usize], position, accuracy)),
                ItemId::Point(index) => Some(point_hit_point(&board.points[index as usize], position, accuracy)),
                ItemId::FpPoint { footprint, point } => Some(point_hit_point(&board.footprints[footprint as usize].points[point as usize], position, accuracy)),
                ItemId::Group(_) | ItemId::FpGroup { .. } => Some(false),
                ItemId::TableCell { .. } | ItemId::FpTableCell { .. } => Some(expr.bounding_box(item).inflated_by(accuracy).contains(position)),
                ItemId::Generator(index) => {
                    let generator = &board.generators[index as usize];
                    Some(
                        kelvin_engine::router::pcb_tuning_pattern::outline_hit_test(generator, position, accuracy)
                            || generator.members.iter().any(|member| board.tracks.iter().find(|track| track.uuid() == *member).is_some_and(|track| track_hit_point(track, position, accuracy))),
                    )
                }
            };
            Ok(hit)
        })??;
        let Some(hit) = hit else {
            return Err(status(ApiStatusCode::AsUnimplemented, "Kelvin does not hit test this kind of item yet"));
        };
        Ok(cmd::HitTestResponse { result: if hit { cmd::HitTestResult::HtrHit } else { cmd::HitTestResult::HtrNoHit } as i32 })
    }

    pub(super) fn handle_get_pad_shape_as_polygon(&self, engine: &Engine, request: &bc::GetPadShapeAsPolygon) -> Result<bc::PadShapeAsPolygonResponse, ApiResponseStatus> {
        validate_document(engine, request.board.as_ref())?;
        let layer = layer_from_proto(request.layer);
        with_expr_board(engine, |expr, settings| {
            let mut response = bc::PadShapeAsPolygonResponse::default();
            for id in &request.pads {
                let Some(item) = Kiid::parse(&id.value).and_then(|uuid| expr.item_by_uuid(&uuid)) else { continue };
                let ExprItem::Pad(pad) = item.view(expr.board) else { continue };
                response.pads.push(ct::Kiid { value: id.value.clone() });
                let outline = pad_outline(pad, layer, settings.max_error);
                response.polygons.push(ct::PolygonWithHoles { outline: Some(pack_poly_line(&outline)), holes: Vec::new() });
            }
            response
        })
    }

    pub(super) fn handle_check_padstack_presence(
        &self,
        engine: &Engine,
        request: &bc::CheckPadstackPresenceOnLayers,
    ) -> Result<bc::PadstackPresenceResponse, ApiResponseStatus> {
        validate_document(engine, request.board.as_ref())?;
        let mut layers = Lset::default();
        for &layer in &request.layers {
            layers.set(layer_from_proto(layer));
        }
        with_expr_board(engine, |expr, _| {
            let mut response = bc::PadstackPresenceResponse::default();
            for id in &request.items {
                let Some(item) = Kiid::parse(&id.value).and_then(|uuid| expr.item_by_uuid(&uuid)) else { continue };
                if !matches!(item.view(expr.board), ExprItem::Pad(_) | ExprItem::Via(_)) {
                    continue;
                }
                let uuid = item.uuid(expr.board).to_string();
                for layer in layers.seq() {
                    let flashed = kelvin_engine::pcb::drc::geometry::flash_layer(expr, item, layer);
                    let presence = if flashed { bc::PadstackPresence::PspPresent } else { bc::PadstackPresence::PspNotPresent };
                    response.entries.push(bc::PadstackPresenceEntry { item: Some(ct::Kiid { value: uuid.clone() }), layer: layer_to_proto(layer), presence: presence as i32 });
                }
            }
            response
        })
    }
}
