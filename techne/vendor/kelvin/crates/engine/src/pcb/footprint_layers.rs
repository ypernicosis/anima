// Port of KiCad 10.0.8 pcbnew/footprint.cpp (GetLayerBoundingBox, HitTestOnLayer for a point and for a rectangle) for the board editor.

use crate::geom::V2;
use crate::geom::box2::Box2I;

use super::board::Board;
use super::footprint::Footprint;
use super::item::Drawing;
use super::connectivity::items::zone_bbox;
use super::item_bbox::{drawing_bbox, pad_bbox, point_bbox};
use super::item_hit::{Area, drawing_hit_area, drawing_hit_point, pad_hit_area, zone_hit_area, zone_hit_point};
use super::layer::{Lset, PcbLayerId};

pub fn layer_bounding_box(board: &Board, footprint: &Footprint, layers: Lset) -> Option<Box2I> {
    let mut bbox: Option<Box2I> = None;
    let mut merge = |rect: Box2I| match &mut bbox {
        Some(bbox) => {
            bbox.merge(&rect);
        }
        None => bbox = Some(rect),
    };
    for drawing in &footprint.drawings {
        if drawing.layer().0 >= 0 && footprint.private_layers.contains(drawing.layer()) {
            continue;
        }
        if !layers.and(drawing.layer_set()).any() || matches!(drawing, Drawing::ReferenceImage(_)) {
            continue;
        }
        if let Some(rect) = drawing_bbox(board, Some(footprint), drawing) {
            merge(rect);
        }
    }
    for pad in &footprint.pads {
        if layers.and(pad.padstack.layer_set).any() {
            merge(pad_bbox(pad, board.design.max_error));
        }
    }
    for zone in &footprint.zones {
        if layers.and(zone.layers).any() {
            merge(zone_bbox(zone));
        }
    }
    for point in &footprint.points {
        if footprint.private_layers.contains(point.layer) || !layers.contains(point.layer) {
            continue;
        }
        merge(point_bbox(point));
    }
    bbox
}

pub fn hit_test_on_layer(board: &Board, footprint: &Footprint, position: V2, accuracy: i32, layer: PcbLayerId) -> bool {
    footprint.pads.iter().any(|pad| pad.padstack.layer_set.contains(layer) && pad.hit_test(position, accuracy, board.design.max_error))
        || footprint.zones.iter().any(|zone| zone.layers.contains(layer) && zone_hit_point(zone, position, accuracy))
        || footprint.drawings.iter().any(|drawing| {
            !matches!(drawing, Drawing::Text(_)) && drawing.layer_set().contains(layer) && drawing_hit_point(board, Some(footprint), drawing, position, accuracy).unwrap_or(false)
        })
}

pub fn hit_test_on_layer_rect(board: &Board, footprint: &Footprint, rect: Box2I, layer: PcbLayerId) -> bool {
    let area = Area { rect, contained: false };
    footprint.pads.iter().any(|pad| pad.padstack.layer_set.contains(layer) && pad_hit_area(pad, area, 0, board.design.max_error))
        || footprint.zones.iter().any(|zone| zone.layers.contains(layer) && zone_hit_area(zone, area, 0))
        || footprint.drawings.iter().any(|drawing| {
            !matches!(drawing, Drawing::Text(_)) && drawing.layer_set().contains(layer) && drawing_hit_area(board, Some(footprint), drawing, area, 0).unwrap_or(true)
        })
}
