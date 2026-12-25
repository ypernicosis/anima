// Port of KiCad 10.0.8 gerbview/export_to_pcbnew.cpp, with D_CODE::ConvertShapeToPolygon of gerbview/dcode.cpp, APERTURE_MACRO::GetApertureMacroShape of gerbview/aperture_macro.cpp and GERBER_DRAW_ITEM::ConvertSegmentToPolygon of gerbview/gerber_draw_item.cpp.

use std::fmt::Write;

use super::image::{Aperture, ApertureKind, DrawItem, GerberImage, HoleKind, Shape};
use super::macros::Part;
use super::math::rotate_point;
use crate::geom::V2;
use crate::geom::box2::Box2I;
use crate::geom::convert_basic_shapes_to_polygon::{
    transform_arc_to_polygon, transform_circle_to_polygon, transform_oval_to_polygon, transform_ring_to_polygon,
};
use crate::geom::eda_angle::{ANGLE_90, EdaAngle};
use crate::geom::shape::{ErrorLoc, FlipDirection};
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::trigo::get_rotated_around;
use crate::pcb::layer::{B_CU, F_CU, F_FAB, F_MASK, PCB_LAYER_ID_COUNT, PcbLayerId, copper_stack};
use crate::pcb::units::format_double2str;

const GERB_IU_PER_MM: f64 = 1e5;
const MAX_ERROR: i32 = 500;
const SEGS_CNT: i32 = 64;
const MAX_COORD_CNT: i32 = 4;
const GERBVIEW_VERSION: &str = "10.0";

pub const UNDEFINED_LAYER: i32 = -1;
pub const UNSELECTED_LAYER: i32 = -2;

pub struct ExportLayer<'a> {
    pub image: &'a GerberImage,
    pub excellon: bool,
    pub pcb_layer: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShapeType {
    Segment,
    Arc,
    Polygon,
    SpotCircle,
    SpotRect,
    SpotOval,
    SpotPoly,
    SpotMacro,
}

struct Via {
    pos: V2,
    size: i32,
    drill: i32,
}

struct Slot {
    start: V2,
    end: V2,
    width: i32,
}

struct ClearShape {
    index: usize,
    bbox: Box2I,
    shape: ShapePolySet,
}

fn map_to_pcb_units(value: f64) -> String {
    format_double2str(value / GERB_IU_PER_MM)
}

fn mm(value: i32) -> String {
    map_to_pcb_units(f64::from(value))
}

fn is_pcb_layer(layer: i32) -> bool {
    (F_CU.0..PCB_LAYER_ID_COUNT).contains(&layer)
}

fn layer_name(layer: i32) -> String {
    PcbLayerId(layer).name()
}

fn default_dcode() -> Aperture {
    Aperture::new(0)
}

fn dcode_of<'a>(image: &'a GerberImage, item: &DrawItem) -> Option<&'a Aperture> {
    image.apertures.get(&item.dcode)
}

fn shape_type(image: &GerberImage, item: &DrawItem) -> ShapeType {
    match item.shape {
        Shape::Line { .. } => ShapeType::Segment,
        Shape::Arc { .. } => ShapeType::Arc,
        Shape::Region { .. } => ShapeType::Polygon,
        Shape::Flash { .. } => match dcode_of(image, item).map_or(ApertureKind::Circle, |a| a.kind) {
            ApertureKind::Circle => ShapeType::SpotCircle,
            ApertureKind::Rect => ShapeType::SpotRect,
            ApertureKind::Oval => ShapeType::SpotOval,
            ApertureKind::Polygon => ShapeType::SpotPoly,
            ApertureKind::Macro => ShapeType::SpotMacro,
        },
    }
}

fn start_end(item: &DrawItem) -> (V2, V2) {
    match &item.shape {
        Shape::Line { start, end } | Shape::Arc { start, end, .. } => (*start, *end),
        Shape::Flash { position } => (*position, *position),
        Shape::Region { outline } => {
            let first = outline.first().copied().unwrap_or(V2::ZERO);
            (first, first)
        }
    }
}

fn ab_position(image: &GerberImage, item: &DrawItem, point: V2) -> V2 {
    image.ab_position(&image.params_of(item), point)
}

fn outline_of(points: impl IntoIterator<Item = V2>) -> ShapePolySet {
    let mut set = ShapePolySet::new();
    let outline = set.new_outline();
    for point in points {
        set.append(point, outline, -1);
    }
    set
}

fn region_polygon(item: &DrawItem) -> ShapePolySet {
    match &item.shape {
        Shape::Region { outline } => outline_of(outline.iter().copied()),
        _ => ShapePolySet::new(),
    }
}

fn segment_polygon(item: &DrawItem) -> ShapePolySet {
    let (start, end) = start_end(item);
    let mut points = super::raster::rectangle_stroke(start, end, item.size);
    if let Some(&first) = points.first() {
        points.push(first);
    }
    outline_of(points)
}

fn add_hole_to_polygon(polygon: &mut ShapePolySet, hole: HoleKind, size: V2) {
    let mut hole_buffer = ShapePolySet::new();
    match hole {
        HoleKind::Round => transform_circle_to_polygon(&mut hole_buffer, V2::ZERO, size.x / 2, MAX_ERROR, ErrorLoc::Inside),
        HoleKind::Rect => {
            let half = V2::new(size.x / 2, size.y / 2);
            hole_buffer = outline_of([half, V2::new(half.x - size.x, half.y), V2::new(half.x - size.x, half.y - size.y), V2::new(half.x, half.y - size.y), half]);
        }
        HoleKind::None => {}
    }
    polygon.boolean_subtract(&hole_buffer);
    polygon.fracture(true);
}

fn macro_shape(image: &GerberImage, item: &DrawItem, dcode: &Aperture, shape_pos: V2) -> Option<ShapePolySet> {
    let owner = image.macros.get(dcode.macro_index?)?;
    let mut shape = ShapePolySet::new();
    for part in owner.shape(&dcode.macro_params) {
        let mut buffer = ShapePolySet::new();
        let target = if part.exposure { &mut shape } else { &mut buffer };
        match part.shape {
            Part::Polygon(points) => {
                if points.len() > 1 {
                    let outline = target.new_outline();
                    for point in &points {
                        target.append(*point, outline, -1);
                    }
                    target.append(points[0], outline, -1);
                }
            }
            Part::Disc { center, radius } => transform_circle_to_polygon(target, center, radius, MAX_ERROR, ErrorLoc::Inside),
            Part::Annulus { center, inner, outer } => {
                let width = outer - inner;
                transform_ring_to_polygon(target, center, inner + width / 2, width, MAX_ERROR, ErrorLoc::Inside);
            }
        }
        if !part.exposure && buffer.outline_count() > 0 {
            shape.boolean_subtract(&buffer);
        }
    }
    shape.simplify();
    shape.fracture(true);
    for index in 0..shape.outline_count() {
        let outline = shape.outline_mut(index);
        for jj in 0..outline.point_count() {
            let point = outline.cpoint(jj);
            outline.set_point(jj, ab_position(image, item, V2::new(point.x + shape_pos.x, point.y + shape_pos.y)));
        }
    }
    Some(shape)
}

fn dcode_polygon(image: &GerberImage, item: &DrawItem, dcode: &Aperture) -> ShapePolySet {
    let size = dcode.size;
    match dcode.kind {
        ApertureKind::Circle => {
            let mut polygon = ShapePolySet::new();
            transform_circle_to_polygon(&mut polygon, V2::ZERO, size.x >> 1, MAX_ERROR, ErrorLoc::Inside);
            add_hole_to_polygon(&mut polygon, dcode.hole, dcode.drill);
            polygon
        }
        ApertureKind::Rect => {
            let initial = V2::new(size.x / 2, size.y / 2);
            let mut polygon = outline_of([
                initial,
                V2::new(initial.x - size.x, initial.y),
                V2::new(initial.x - size.x, initial.y - size.y),
                V2::new(initial.x, initial.y - size.y),
                initial,
                initial,
            ]);
            add_hole_to_polygon(&mut polygon, dcode.hole, dcode.drill);
            polygon
        }
        ApertureKind::Oval => {
            let (delta, radius) = if size.x > size.y { ((size.x - size.y) / 2, size.y / 2) } else { ((size.y - size.x) / 2, size.x / 2) };
            let initial = V2::new(0, radius);
            let mut points = vec![initial];
            for ii in 0..=SEGS_CNT / 2 {
                let point = rotate_point(initial, 360.0 * f64::from(ii) / f64::from(SEGS_CNT));
                points.push(V2::new(point.x + delta, point.y));
            }
            for ii in SEGS_CNT / 2..=SEGS_CNT {
                let point = rotate_point(initial, 360.0 * f64::from(ii) / f64::from(SEGS_CNT));
                points.push(V2::new(point.x - delta, point.y));
            }
            points.push(initial);
            let mut polygon = outline_of(points);
            if size.y > size.x {
                polygon.rotate(ANGLE_90, V2::ZERO);
            }
            add_hole_to_polygon(&mut polygon, dcode.hole, dcode.drill);
            polygon
        }
        ApertureKind::Polygon => {
            let edges = dcode.edge_count.clamp(3, 12);
            let initial = V2::new(size.x >> 1, 0);
            let mut polygon = outline_of((0..edges).map(|ii| rotate_point(initial, 360.0 * f64::from(ii) / f64::from(edges))));
            add_hole_to_polygon(&mut polygon, dcode.hole, dcode.drill);
            if dcode.rotation != 0.0 {
                polygon.rotate(-EdaAngle::degrees(dcode.rotation), V2::ZERO);
            }
            polygon
        }
        ApertureKind::Macro => macro_shape(image, item, dcode, V2::ZERO).unwrap_or_default(),
    }
}

fn arc_middle(start: V2, end: V2, center: V2) -> V2 {
    let a = f64::from(start.y - center.y).atan2(f64::from(start.x - center.x));
    let mut b = f64::from(end.y - center.y).atan2(f64::from(end.x - center.x));
    if a > b {
        b += 2.0 * std::f64::consts::PI;
    }
    get_rotated_around(start, center, -EdaAngle::radians((b - a) / 2.0))
}

fn arc_points(item: &DrawItem) -> (V2, V2, V2) {
    match item.shape {
        Shape::Arc { start, end, center } => (start, end, center),
        _ => (V2::ZERO, V2::ZERO, V2::ZERO),
    }
}

struct Exporter {
    out: String,
    copper_layers: i32,
    vias: Vec<Via>,
    slots: Vec<Slot>,
    clear_shapes: Vec<ClearShape>,
}

impl Exporter {
    fn write_pcb_header(&mut self) {
        self.out.push_str("(kicad_pcb (version 20240928)\n");
        let _ = write!(self.out, "\t(generator \"gerbview\")\n\t(generator_version \"{GERBVIEW_VERSION}\")\n\n");
        self.out.push_str("\t(layers \n");
        for layer in copper_stack(self.copper_layers) {
            let _ = writeln!(self.out, "\t\t({} {} signal)", layer.0, layer.name());
        }
        for layer in (F_MASK.0..=F_FAB.0).step_by(2).map(PcbLayerId) {
            let _ = writeln!(self.out, "\t\t({} {} user)", layer.0, layer.name());
        }
        self.out.push_str("\t)\n\n");
    }

    fn export_stroke_info(&mut self, width: f64) {
        let _ = writeln!(self.out, "\t\t(stroke (width {}) (type solid))", map_to_pcb_units(width));
    }

    fn write_pcb_filled_circle(&mut self, center: V2, radius: i32, layer: i32) {
        let _ = writeln!(self.out, "\t(gr_circle\n\t\t(center {} {}) (end {} {})", mm(center.x), mm(center.y), mm(center.x + radius), mm(center.y));
        self.export_stroke_info(0.0);
        let _ = write!(self.out, "\t\t(fill yes) (layer {})", layer_name(layer));
        self.out.push_str("\n\t)\n");
    }

    fn write_pcb_polygon(&mut self, polys: &ShapePolySet, layer: i32, offset: V2) {
        if polys.outline_count() < 1 {
            return;
        }
        let poly = polys.coutline(0);
        self.out.push_str("\t(gr_poly\n\t\t(pts\n\t\t\t");
        let mut jj = MAX_COORD_CNT;
        let mut cnt_max = poly.point_count() - 1;
        if poly.cpoint(0) == poly.cpoint(cnt_max) {
            cnt_max -= 1;
        }
        for ii in 0..=cnt_max {
            jj -= 1;
            if jj == 0 {
                jj = MAX_COORD_CNT;
                self.out.push_str("\n\t\t\t");
            }
            let point = poly.cpoint(ii);
            let _ = write!(self.out, " (xy {} {})", mm(point.x + offset.x), mm(-point.y + offset.y));
        }
        self.out.push(')');
        self.out.push('\n');
        self.export_stroke_info(0.0);
        let _ = write!(self.out, "\t\t(fill yes) (layer {})", layer_name(layer));
        self.out.push_str("\n\t)\n");
    }

    fn collect_hole(&mut self, image: &GerberImage, item: &DrawItem) {
        let (start, end) = start_end(item);
        match shape_type(image, item) {
            ShapeType::SpotCircle => self.vias.push(Via { pos: start, size: item.size.x + 1, drill: item.size.x }),
            ShapeType::Segment => self.slots.push(Slot { start, end, width: item.size.x }),
            _ => {}
        }
    }

    fn collect_clear_shapes(&mut self, image: &GerberImage) {
        self.clear_shapes.clear();
        for (ii, item) in image.items.iter().enumerate() {
            if !item.clear {
                continue;
            }
            let code = dcode_of(image, item);
            let mut shape = ShapePolySet::new();
            match shape_type(image, item) {
                ShapeType::Polygon => shape = region_polygon(item),
                ShapeType::Segment => {
                    if code.is_some_and(|c| c.kind == ApertureKind::Rect) {
                        shape = segment_polygon(item);
                    } else {
                        let (start, end) = start_end(item);
                        transform_oval_to_polygon(&mut shape, start, end, item.size.x, MAX_ERROR, ErrorLoc::Outside, 0);
                    }
                }
                ShapeType::Arc => {
                    let (start, end, centre) = arc_points(item);
                    if start == end {
                        let radius = super::math::kiround(super::math::distance(start, centre));
                        transform_ring_to_polygon(&mut shape, centre, radius, item.size.x, MAX_ERROR, ErrorLoc::Outside);
                    } else {
                        let mid = arc_middle(start, end, centre);
                        transform_arc_to_polygon(&mut shape, start, mid, end, item.size.x, MAX_ERROR, ErrorLoc::Outside);
                    }
                }
                _ => {
                    if let Some(code) = code {
                        shape = dcode_polygon(image, item, code);
                        shape.move_by(start_end(item).0);
                    }
                }
            }
            if shape.is_empty() {
                continue;
            }
            let bbox = shape.bbox(0);
            self.clear_shapes.push(ClearShape { index: ii, bbox, shape });
        }
    }

    fn write_trimmed_polygon(&mut self, item: &DrawItem, index: usize, layer: i32) {
        let mut polygon = region_polygon(item);
        let bbox = polygon.bbox(0);
        let mut clear_mask = ShapePolySet::new();
        for clear in &self.clear_shapes {
            if clear.index > index && clear.bbox.intersects(&bbox) {
                clear_mask.append_set(&clear.shape);
            }
        }
        if clear_mask.is_empty() {
            self.write_pcb_polygon(&polygon, layer, V2::ZERO);
            return;
        }
        polygon.boolean_subtract(&clear_mask);
        polygon.fracture(true);
        for ii in 0..polygon.outline_count() {
            let single = ShapePolySet::from_outline(polygon.coutline(ii));
            self.write_pcb_polygon(&single, layer, V2::ZERO);
        }
    }

    fn export_non_copper_item(&mut self, image: &GerberImage, item: &DrawItem, index: usize, layer: i32) {
        if item.clear {
            return;
        }
        let dummy = default_dcode();
        let dcode = dcode_of(image, item).unwrap_or(&dummy);
        let (mut seg_start, mut seg_end) = start_end(item);
        match shape_type(image, item) {
            ShapeType::Polygon => self.write_trimmed_polygon(item, index, layer),
            ShapeType::SpotCircle => {
                let center = ab_position(image, item, seg_start);
                self.write_pcb_filled_circle(center, dcode.size.x / 2, layer);
            }
            ShapeType::SpotRect | ShapeType::SpotOval | ShapeType::SpotPoly | ShapeType::SpotMacro => {
                let mut polyshape = dcode_polygon(image, item, dcode);
                if polyshape.outline_count() == 0 {
                    return;
                }
                polyshape.outline_mut(0).mirror(V2::ZERO, FlipDirection::TopBottom);
                self.write_pcb_polygon(&polyshape, layer, ab_position(image, item, seg_start));
            }
            ShapeType::Arc => self.export_non_copper_arc(item, layer),
            ShapeType::Segment => {
                if dcode.kind == ApertureKind::Rect {
                    self.write_pcb_polygon(&segment_polygon(item), layer, V2::ZERO);
                } else {
                    seg_start.y = -seg_start.y;
                    seg_end.y = -seg_end.y;
                    let _ = writeln!(
                        self.out,
                        "\t(gr_line\n\t\t(start {} {}) (end {} {}) (layer {})",
                        mm(seg_start.x),
                        mm(seg_start.y),
                        mm(seg_end.x),
                        mm(seg_end.y),
                        layer_name(layer)
                    );
                    self.export_stroke_info(f64::from(item.size.x));
                    self.out.push_str("\t)\n");
                }
            }
        }
    }

    fn export_non_copper_arc(&mut self, item: &DrawItem, layer: i32) {
        let (mut seg_start, mut seg_end, mut arc_center) = arc_points(item);
        if seg_start == seg_end {
            arc_center.y = -arc_center.y;
            seg_end.y = -seg_end.y;
            let _ = writeln!(
                self.out,
                "\t(gr_circle\n\t\t(center {} {}) (end {} {}) (layer {})",
                mm(arc_center.x),
                mm(arc_center.y),
                mm(seg_end.x),
                mm(seg_end.y),
                layer_name(layer)
            );
        } else {
            let mut seg_middle = arc_middle(seg_start, seg_end, arc_center);
            seg_middle.y = -seg_middle.y;
            seg_start.y = -seg_start.y;
            seg_end.y = -seg_end.y;
            let _ = writeln!(
                self.out,
                "\t(gr_arc\n\t\t(start {} {}) (mid {} {}) (end {} {}) (layer {})",
                mm(seg_start.x),
                mm(seg_start.y),
                mm(seg_middle.x),
                mm(seg_middle.y),
                mm(seg_end.x),
                mm(seg_end.y),
                layer_name(layer)
            );
        }
        self.export_stroke_info(f64::from(item.size.x));
        self.out.push_str("\t)\n");
    }

    fn export_copper_item(&mut self, image: &GerberImage, item: &DrawItem, index: usize, layer: i32) {
        if item.clear {
            return;
        }
        match shape_type(image, item) {
            ShapeType::SpotCircle | ShapeType::SpotRect | ShapeType::SpotOval | ShapeType::SpotPoly | ShapeType::SpotMacro => {
                self.export_flashed_copper_item(image, item, layer)
            }
            ShapeType::Arc => self.export_segarc_copper_item(item, layer),
            ShapeType::Polygon => self.write_trimmed_polygon(item, index, layer),
            ShapeType::Segment => {
                if dcode_of(image, item).is_some_and(|c| c.kind == ApertureKind::Rect) {
                    self.write_pcb_polygon(&segment_polygon(item), layer, V2::ZERO);
                } else {
                    let (mut seg_start, mut seg_end) = start_end(item);
                    seg_start.y = -seg_start.y;
                    seg_end.y = -seg_end.y;
                    let _ = writeln!(
                        self.out,
                        "\t(segment (start {} {}) (end {} {}) (width {}) (layer {}) (net 0))",
                        mm(seg_start.x),
                        mm(seg_start.y),
                        mm(seg_end.x),
                        mm(seg_end.y),
                        mm(item.size.x),
                        layer_name(layer)
                    );
                }
            }
        }
    }

    fn export_segarc_copper_item(&mut self, item: &DrawItem, layer: i32) {
        let (mut seg_start, mut seg_end, arc_center) = arc_points(item);
        let mut seg_middle = arc_middle(seg_start, seg_end, arc_center);
        seg_end.y = -seg_end.y;
        seg_start.y = -seg_start.y;
        seg_middle.y = -seg_middle.y;
        let _ = writeln!(
            self.out,
            "\t(arc\n\t\t(start {} {}) (mid {} {}) (end {} {}) (layer {})",
            mm(seg_start.x),
            mm(seg_start.y),
            mm(seg_middle.x),
            mm(seg_middle.y),
            mm(seg_end.x),
            mm(seg_end.y),
            layer_name(layer)
        );
        let _ = writeln!(self.out, "\t\t(width {}) (net 0 )", mm(item.size.x));
        self.out.push_str("\t)\n");
    }

    fn export_flashed_copper_item(&mut self, image: &GerberImage, item: &DrawItem, layer: i32) {
        let dummy = default_dcode();
        let dcode = dcode_of(image, item).unwrap_or(&dummy);
        let kind = shape_type(image, item);
        let (start, _) = start_end(item);
        if kind == ShapeType::SpotCircle
            && let Some(via) = self.vias.iter_mut().find(|via| via.pos == start)
        {
            via.size = via.size.max(item.size.x);
            return;
        }
        let offset = ab_position(image, item, start);
        if kind == ShapeType::SpotCircle || (kind == ShapeType::SpotOval && dcode.size.x == dcode.size.y) {
            self.write_pcb_filled_circle(offset, dcode.size.x / 2, layer);
            return;
        }
        if dcode.kind == ApertureKind::Macro {
            let Some(mut shape) = macro_shape(image, item, dcode, V2::ZERO) else { return };
            if shape.outline_count() == 0 {
                return;
            }
            shape.outline_mut(0).mirror(V2::ZERO, FlipDirection::TopBottom);
            self.write_pcb_polygon(&shape, layer, offset);
        } else {
            let polygon = dcode_polygon(image, item, dcode);
            self.write_pcb_polygon(&polygon, layer, offset);
        }
    }

    fn export_via(&mut self, via: &Via) {
        let pos = V2::new(via.pos.x, -via.pos.y);
        let _ = write!(self.out, "\t(via (at {} {}) (size {}) (drill {})", mm(pos.x), mm(pos.y), mm(via.size), mm(via.drill));
        let _ = writeln!(self.out, " (layers {} {}))", F_CU.name(), B_CU.name());
    }

    fn export_slot(&mut self, slot: &Slot) {
        let start = V2::new(slot.start.x, -slot.start.y);
        let end = V2::new(slot.end.x, -slot.end.y);
        let dir = V2::new(end.x - start.x, end.y - start.y);
        let minor_axis = slot.width;
        let major_axis = slot.width + dir.euclidean_norm();
        let center = V2::new((start.x + end.x) / 2, (start.y + end.y) / 2);
        let _ = writeln!(
            self.out,
            "\t(footprint \"slot\" (pad 1 thru_hole oval (at {} {} {}) (size {} {}) (drill oval {} {})))",
            mm(center.x),
            mm(center.y),
            format_double2str(EdaAngle::from_vector(dir).as_degrees()),
            mm(major_axis + 1),
            mm(minor_axis + 1),
            mm(major_axis),
            mm(minor_axis)
        );
    }
}

pub fn export_pcb(layers: &[ExportLayer], copper_layers: i32) -> String {
    let mut exporter = Exporter { out: String::new(), copper_layers, vias: Vec::new(), slots: Vec::new(), clear_shapes: Vec::new() };
    exporter.write_pcb_header();
    for layer in layers {
        if layer.excellon || layer.pcb_layer == UNDEFINED_LAYER {
            for item in &layer.image.items {
                exporter.collect_hole(layer.image, item);
            }
        }
    }
    for layer in layers {
        if !is_pcb_layer(layer.pcb_layer) || PcbLayerId(layer.pcb_layer).is_copper() {
            continue;
        }
        exporter.collect_clear_shapes(layer.image);
        for (ii, item) in layer.image.items.iter().enumerate() {
            exporter.export_non_copper_item(layer.image, item, ii, layer.pcb_layer);
        }
    }
    for layer in layers {
        if !PcbLayerId(layer.pcb_layer).is_copper() {
            continue;
        }
        exporter.collect_clear_shapes(layer.image);
        for (ii, item) in layer.image.items.iter().enumerate() {
            exporter.export_copper_item(layer.image, item, ii, layer.pcb_layer);
        }
    }
    let vias = std::mem::take(&mut exporter.vias);
    for via in &vias {
        exporter.export_via(via);
    }
    let slots = std::mem::take(&mut exporter.slots);
    for slot in &slots {
        exporter.export_slot(slot);
    }
    exporter.out.push_str(")\n");
    exporter.out
}
