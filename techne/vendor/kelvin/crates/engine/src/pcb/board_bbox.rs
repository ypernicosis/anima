// Port of KiCad 10.0.8 pcbnew/board.cpp (ComputeBoundingBox( true )), pcbnew/zone.cpp (GetBoundingBox) and
// pcbnew/pcb_base_frame.cpp (GetBoardBoundingBox, GetDocumentExtents( false )). The full ComputeBoundingBox is in
// footprint_bbox.rs.

use crate::geom::V2;
use crate::geom::box2::Box2I;

use super::board::Board;
use super::footprint_bbox::{BoardVisibility, compute_bounding_box};
use super::item::Drawing;
use super::layer::EDGE_CUTS;
use super::shape::EdaShape;
use super::units::{IU_PER_MILS, ki_round};
use super::zone::Zone;

pub fn zone_bbox(zone: &Zone) -> Box2I {
    let mut bbox = Box2I::default();
    for chain in &zone.outline {
        for &p in &chain.points {
            bbox.merge_point(p);
        }
    }
    bbox
}

fn edge_shapes(drawings: &[Drawing]) -> impl Iterator<Item = &EdaShape> {
    drawings.iter().filter_map(|drawing| match drawing {
        Drawing::Shape(shape) if shape.layer == EDGE_CUTS => Some(&shape.base),
        _ => None,
    })
}

pub fn document_extents(board: &Board, visibility: &BoardVisibility) -> Box2I {
    let edges_only = visibility.visible_layers.contains(EDGE_CUTS);
    let area = compute_bounding_box(board, visibility, edges_only, edges_only);
    if area.width() != 0 || area.height() != 0 {
        return area;
    }
    let iu = |mils: f64| ki_round(mils * IU_PER_MILS);
    let mut page = Box2I::default();
    page.set_origin(V2::ZERO);
    page.set_end(V2::new(iu(board.page.width_mils), iu(board.page.height_mils)));
    page
}

pub fn board_edges_bbox(board: &Board) -> Box2I {
    let max_error = board.design.max_error;
    let mut bbox = Box2I::default();
    for shape in edge_shapes(&board.drawings).chain(board.footprints.iter().flat_map(|fp| edge_shapes(&fp.drawings))) {
        bbox.merge(&shape.bounding_box(max_error));
    }
    bbox
}
