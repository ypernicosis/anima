// Port of KiCad 10.0.8 pcbnew/pcb_barcode.cpp: AssembleBarcode, ComputeBarcode, ComputeTextPoly, SetRect, GetBoundingBox,
// TransformShapeToPolygon, GetEffectiveShape, GetBoundingHull, HitTest, Move, Rotate, Flip, and the polygons of
// BRDITEMS_PLOTTER::PlotBarCode (pcbnew/plot_brditems_plotter.cpp).

use crate::geom::box2::Box2I;
use crate::geom::corner_strategy::CornerStrategy;
use crate::geom::shape::{ErrorLoc, FlipDirection};
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::util::ki_round;
use crate::geom::V2;
use crate::zint::{encode_vector, Symbology};

use super::barcode::{Barcode, BarcodeKind};
use super::board::Board;
use super::footprint::Footprint;
use super::footprint_flip::{flip_layer, side_specific_mask};
use super::item_polygons::geom_angle;
use super::layer::{LayerType, PcbLayerId, UNDEFINED_LAYER};
use super::text::Text;
use super::text_polygons::simplified_text_shape;
use super::text_vars::shown_text;
use super::trigo::{rotate_point_about, EdaAngle, ANGLE_0, ANGLE_180};
use super::units::mm_to_iu;

const ECI_UTF8: i32 = 26;

#[derive(Debug, Clone, Default)]
pub struct BarcodeShape {
    pub poly: ShapePolySet,
    pub symbol_poly: ShapePolySet,
    pub text_poly: ShapePolySet,
    pub bbox: Box2I,
    pub last_error: String,
    pub width: i32,
    pub height: i32,
}

fn chain(points: [V2; 4]) -> ShapeLineChain {
    ShapeLineChain::from_points(&points, true)
}

fn symbology(kind: BarcodeKind) -> Symbology {
    match kind {
        BarcodeKind::Code39 => Symbology::Code39,
        BarcodeKind::Code128 => Symbology::Code128,
        BarcodeKind::DataMatrix => Symbology::DataMatrix,
        BarcodeKind::QrCode => Symbology::QrCode,
        BarcodeKind::MicroQrCode => Symbology::MicroQrCode,
    }
}

fn compute_barcode(barcode: &Barcode, shown: &str) -> (ShapePolySet, String) {
    let mut symbol_poly = ShapePolySet::new();
    if shown.is_empty() {
        return (symbol_poly, String::new());
    }
    let qr = matches!(barcode.kind, BarcodeKind::QrCode | BarcodeKind::MicroQrCode);
    let option_1 = qr.then_some(barcode.error_correction as i32);
    let unicode = !shown.is_ascii();
    let eci = if matches!(barcode.kind, BarcodeKind::QrCode | BarcodeKind::DataMatrix) && unicode { ECI_UTF8 } else { 0 };
    let rects = match encode_vector(symbology(barcode.kind), option_1, shown.as_bytes(), eci) {
        Ok(rects) => rects,
        Err(error) => {
            let message = if unicode {
                "This barcode type does not support international characters. Use QR Code or Data Matrix instead.".to_string()
            } else {
                error.to_string()
            };
            return (symbol_poly, message);
        }
    };
    for rect in rects {
        let x1 = ki_round(f64::from(rect.x));
        let x2 = ki_round(f64::from(rect.x + rect.width));
        let y1 = ki_round(f64::from(rect.y));
        let y2 = ki_round(f64::from(rect.y + rect.height));
        symbol_poly.add_outline(&chain([V2::new(x1, y1), V2::new(x2, y1), V2::new(x2, y2), V2::new(x1, y2)]));
    }
    if symbol_poly.outline_count() > 0 {
        let centre = symbol_poly.bbox(0).center();
        symbol_poly.move_by(V2::new(-centre.x, -centre.y));
    }
    (symbol_poly, String::new())
}

fn is_side_specific(board: &Board, layer: PcbLayerId) -> bool {
    side_specific_mask().contains(layer) || matches!(board.layer_type(layer), LayerType::Front | LayerType::Back)
}

impl Barcode {
    fn text_item(&self, text_position: V2) -> Text {
        let mut text = Text::new_on_board();
        text.layer = self.layer;
        text.base.text = self.text.clone();
        text.base.pos = text_position;
        text.base.set_text_size(V2::new(self.text_size.max(1), self.text_size.max(1)));
        text.base.visible = self.show_text;
        text
    }

    pub fn shown_text(&self, board: &Board, footprint: Option<&Footprint>) -> String {
        shown_text(board, footprint, &self.text_item(self.pos), 0)
    }

    pub fn compute_symbol(&self, board: &Board, footprint: Option<&Footprint>) -> (ShapePolySet, String) {
        compute_barcode(self, &self.shown_text(board, footprint))
    }

    pub fn set_rect(&self, symbol_poly: &mut ShapePolySet, top_left: V2, bottom_right: V2) -> (V2, i32, i32) {
        let bbox = symbol_poly.bbox(0);
        let (old_w, old_h) = (bbox.width(), bbox.height());
        let new_position = V2::new(ki_round(f64::from(top_left.x.wrapping_add(bottom_right.x)) / 2.0), ki_round(f64::from(top_left.y.wrapping_add(bottom_right.y)) / 2.0));
        symbol_poly.move_by(new_position - self.pos);
        let min_iu = mm_to_iu(0.01).max(1);
        let new_w = bottom_right.x.wrapping_sub(top_left.x).max(min_iu);
        let new_h = bottom_right.y.wrapping_sub(top_left.y).max(min_iu);
        let scale_x = if old_w != 0 { f64::from(new_w) / old_w as f64 } else { 1.0 };
        let scale_y = if old_h != 0 { f64::from(new_h) / old_h as f64 } else { 1.0 };
        symbol_poly.scale(scale_x, scale_y, bbox.center());
        let delta = new_position - symbol_poly.bbox(0).center();
        if delta != V2::new(0, 0) {
            symbol_poly.move_by(delta);
        }
        (new_position, new_w, new_h)
    }

    pub fn compute_text_poly(&self, board: &Board, footprint: Option<&Footprint>, symbol_poly: &ShapePolySet, text_position: V2) -> ShapePolySet {
        let text = self.text_item(text_position);
        let shown = shown_text(board, footprint, &text, 0);
        if !self.show_text {
            return ShapePolySet::new();
        }
        let mut shape = simplified_text_shape(&text.base, &shown, ANGLE_0, board.design.max_error);
        if shape.outline_count() == 0 || symbol_poly.outline_count() == 0 {
            return ShapePolySet::new();
        }
        let text_bbox = shape.bbox(0);
        let symbol_bbox = symbol_poly.bbox(0);
        let text_offset = mm_to_iu(1.0);
        shape.move_by(V2::new(symbol_bbox.center().x - text_bbox.center().x, symbol_bbox.bottom() - text_bbox.top() + text_offset));
        shape
    }

    pub fn assemble(&self, board: &Board, footprint: Option<&Footprint>) -> BarcodeShape {
        self.assemble_with_text_at(board, footprint, self.pos)
    }

    pub fn assemble_with_text_at(&self, board: &Board, footprint: Option<&Footprint>, text_position: V2) -> BarcodeShape {
        let (mut symbol_poly, last_error) = self.compute_symbol(board, footprint);
        let half = V2::new(self.width / 2, self.height / 2);
        let (_, new_w, new_h) = self.set_rect(&mut symbol_poly, self.pos - half, self.pos + half);
        let text_poly = self.compute_text_poly(board, footprint, &symbol_poly, text_position);

        let mut poly = ShapePolySet::new();
        poly.append_set(&symbol_poly);
        if self.show_text && text_poly.outline_count() != 0 {
            poly.append_set(&text_poly);
        }
        poly.fracture(true);

        if self.knockout {
            let min_side = new_w.min(new_h);
            let ten_percent = (min_side + 9) / 10;
            let step_01mm = mm_to_iu(0.1).max(1);
            let ten_percent_rounded = ((ten_percent + step_01mm - 1) / step_01mm) * step_01mm;
            let mut bbox = poly.bbox(0);
            bbox.inflate(self.margin.x.max(ten_percent_rounded), self.margin.y.max(ten_percent_rounded));
            let rect = chain([
                V2::new(bbox.left(), bbox.top()),
                V2::new(bbox.right(), bbox.top()),
                V2::new(bbox.right(), bbox.bottom()),
                V2::new(bbox.left(), bbox.bottom()),
            ]);
            let mut knockout = ShapePolySet::new();
            knockout.add_outline(&rect);
            knockout.boolean_subtract(&poly);
            knockout.fracture(true);
            poly = knockout;
        }

        if is_side_specific(board, self.layer) && self.layer.is_back() {
            poly.mirror(self.pos, FlipDirection::LeftRight);
        }
        if !self.angle.is_zero() {
            poly.rotate(geom_angle(self.angle), self.pos);
        }
        let bbox = poly.bbox(0);
        BarcodeShape { poly, symbol_poly, text_poly, bbox, last_error, width: new_w, height: new_h }
    }

    pub fn transform_shape_to_polygon(
        &self,
        board: &Board,
        footprint: Option<&Footprint>,
        buffer: &mut ShapePolySet,
        layer: PcbLayerId,
        clearance: i32,
        max_error: i32,
        error_loc: ErrorLoc,
    ) {
        if layer != self.layer && layer != UNDEFINED_LAYER {
            return;
        }
        let mut poly = self.assemble(board, footprint).poly;
        if clearance != 0 {
            poly.inflate(clearance, CornerStrategy::ChamferAcuteCorners, max_error, error_loc == ErrorLoc::Inside);
        }
        buffer.append_set(&poly);
    }

    pub fn plot_polygons(&self, board: &Board, footprint: Option<&Footprint>) -> ShapePolySet {
        let mut buffer = ShapePolySet::new();
        self.transform_shape_to_polygon(board, footprint, &mut buffer, self.layer, 0, 0, ErrorLoc::Inside);
        buffer
    }

    pub fn effective_shape(&self, board: &Board, footprint: Option<&Footprint>, layer: PcbLayerId) -> ShapePolySet {
        let mut poly = ShapePolySet::new();
        self.transform_shape_to_polygon(board, footprint, &mut poly, layer, 0, 0, ErrorLoc::Inside);
        poly
    }

    pub fn bounding_box(&self, board: &Board, footprint: Option<&Footprint>) -> Box2I {
        self.assemble(board, footprint).bbox
    }

    pub fn bounding_hull(&self, shape: &BarcodeShape, buffer: &mut ShapePolySet, layer: PcbLayerId, clearance: i32) {
        if layer != self.layer && layer != UNDEFINED_LAYER {
            return;
        }
        for source in [&shape.symbol_poly, &shape.text_poly] {
            let rect = source.bbox(clearance);
            let origin = rect.origin();
            let corners = [origin, V2::new(rect.right(), origin.y), V2::new(rect.right(), rect.bottom()), V2::new(origin.x, rect.bottom())];
            let outline = buffer.new_outline();
            for corner in corners {
                let corner = rotate_point_about(corner, self.pos, self.angle);
                buffer.append(corner, outline, -1);
            }
        }
    }

    pub fn hit_test_point(&self, board: &Board, footprint: Option<&Footprint>, position: V2, accuracy: i32) -> bool {
        let shape = self.assemble(board, footprint);
        if !shape.bbox.contains(position) {
            return false;
        }
        let mut hulls = ShapePolySet::new();
        self.bounding_hull(&shape, &mut hulls, UNDEFINED_LAYER, accuracy);
        hulls.collide_point(position, 0, None, None)
    }

    pub fn hit_test_rect(&self, board: &Board, footprint: Option<&Footprint>, rect: &Box2I, contained: bool, accuracy: i32) -> bool {
        let mut arect = *rect;
        arect.inflate_by(accuracy);
        let mut own = self.bounding_box(board, footprint);
        if accuracy != 0 {
            own.inflate_by(accuracy);
        }
        if contained {
            arect.contains_box(&own)
        } else {
            arect.intersects(&own)
        }
    }

    pub fn move_by(&mut self, offset: V2) {
        self.pos = self.pos + offset;
    }

    pub fn rotate(&mut self, centre: V2, angle: EdaAngle) {
        self.pos = rotate_point_about(self.pos, centre, angle);
        self.angle = self.angle + angle;
    }

    pub fn flip(&mut self, board: &Board, centre: V2, direction: FlipDirection) {
        match direction {
            FlipDirection::LeftRight => self.pos.x = -(self.pos.x - centre.x) + centre.x,
            FlipDirection::TopBottom => {
                self.pos.y = -(self.pos.y - centre.y) + centre.y;
                self.angle = self.angle + ANGLE_180;
            }
        }
        self.layer = flip_layer(board, self.layer);
    }
}
