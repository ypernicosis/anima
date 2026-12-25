// Port of KiCad 10.0.8 libs/kimath/include/geometry/shape.h, src/geometry/shape.cpp,
// geometry/approximation.h and include/core/mirror.h.

use super::box2::Box2I;
use super::eda_angle::EdaAngle;
use super::seg::{Ecoord, Seg};
use super::shape_arc::ShapeArc;
use super::shape_circle::ShapeCircle;
use super::shape_compound::ShapeCompound;
use super::shape_line_chain::ShapeLineChain;
use super::shape_line_chain_base::LineChainBase;
use super::shape_poly_set::{ShapePolySet, TriRef};
use super::shape_rect::ShapeRect;
use super::shape_segment::ShapeSegment;
use super::shape_simple::ShapeSimple;
use super::vector2d::{ECOORD_MAX, V2};

pub const MIN_PRECISION_IU: i32 = 4;
pub const ARC_HIGH_DEF: i32 = 5000;
pub const ARC_LOW_DEF: i32 = 20000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorLoc {
    Outside,
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlipDirection {
    LeftRight,
    TopBottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeType {
    Rect = 0,
    Segment,
    LineChain,
    Circle,
    Simple,
    PolySet,
    Compound,
    Arc,
    Null,
    PolySetTriangle,
}

impl ShapeType {
    pub fn as_str(self) -> &'static str {
        match self {
            ShapeType::Rect => "SH_RECT",
            ShapeType::Segment => "SH_SEGMENT",
            ShapeType::LineChain => "SH_LINE_CHAIN",
            ShapeType::Circle => "SH_CIRCLE",
            ShapeType::Simple => "SH_SIMPLE",
            ShapeType::PolySet => "SH_POLY_SET",
            ShapeType::Compound => "SH_COMPOUND",
            ShapeType::Arc => "SH_ARC",
            ShapeType::Null => "SH_NULL",
            ShapeType::PolySetTriangle => "SH_POLY_SET_TRIANGLE",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Shape {
    Rect(ShapeRect),
    Segment(ShapeSegment),
    LineChain(Box<ShapeLineChain>),
    Circle(ShapeCircle),
    Simple(Box<ShapeSimple>),
    PolySet(Box<ShapePolySet>),
    Compound(ShapeCompound),
    Arc(Box<ShapeArc>),
    Null,
}

const _: () = assert!(std::mem::size_of::<Shape>() <= 32);

#[derive(Clone, Copy, Debug)]
pub enum ShapeRef<'a> {
    Rect(&'a ShapeRect),
    Segment(&'a ShapeSegment),
    LineChain(&'a ShapeLineChain),
    Circle(&'a ShapeCircle),
    Simple(&'a ShapeSimple),
    PolySet(&'a ShapePolySet),
    Compound(&'a ShapeCompound),
    Arc(&'a ShapeArc),
    Null,
    Tri(TriRef<'a>),
}

impl Shape {
    pub fn as_ref(&self) -> ShapeRef<'_> {
        match self {
            Shape::Rect(s) => ShapeRef::Rect(s),
            Shape::Segment(s) => ShapeRef::Segment(s),
            Shape::LineChain(s) => ShapeRef::LineChain(s),
            Shape::Circle(s) => ShapeRef::Circle(s),
            Shape::Simple(s) => ShapeRef::Simple(s),
            Shape::PolySet(s) => ShapeRef::PolySet(s),
            Shape::Compound(s) => ShapeRef::Compound(s),
            Shape::Arc(s) => ShapeRef::Arc(s),
            Shape::Null => ShapeRef::Null,
        }
    }

    pub fn move_by(&mut self, v: V2) {
        match self {
            Shape::Rect(s) => s.move_by(v),
            Shape::Segment(s) => s.move_by(v),
            Shape::LineChain(s) => s.move_by(v),
            Shape::Circle(s) => s.move_by(v),
            Shape::Simple(s) => s.move_by(v),
            Shape::PolySet(s) => s.move_by(v),
            Shape::Compound(s) => s.move_by(v),
            Shape::Arc(s) => s.move_by(v),
            Shape::Null => {}
        }
    }

    pub fn rotate(&mut self, angle: EdaAngle, center: V2) {
        match self {
            Shape::Rect(s) => s.rotate(angle, center),
            Shape::Segment(s) => s.rotate(angle, center),
            Shape::LineChain(s) => s.rotate(angle, center),
            Shape::Circle(s) => s.rotate(angle, center),
            Shape::Simple(s) => s.rotate(angle, center),
            Shape::PolySet(s) => s.rotate(angle, center),
            Shape::Compound(s) => s.rotate(angle, center),
            Shape::Arc(s) => s.rotate(angle, center),
            Shape::Null => {}
        }
    }

    pub fn set_width(&mut self, width: i32) {
        match self {
            Shape::Segment(s) => s.set_width(width),
            Shape::LineChain(s) => s.set_width(width),
            Shape::Arc(s) => s.set_width(width),
            _ => {}
        }
    }
}

impl<'a> ShapeRef<'a> {
    pub fn shape_type(&self) -> ShapeType {
        match self {
            ShapeRef::Rect(_) => ShapeType::Rect,
            ShapeRef::Segment(_) => ShapeType::Segment,
            ShapeRef::LineChain(_) => ShapeType::LineChain,
            ShapeRef::Circle(_) => ShapeType::Circle,
            ShapeRef::Simple(_) => ShapeType::Simple,
            ShapeRef::PolySet(_) => ShapeType::PolySet,
            ShapeRef::Compound(_) => ShapeType::Compound,
            ShapeRef::Arc(_) => ShapeType::Arc,
            ShapeRef::Null => ShapeType::Null,
            ShapeRef::Tri(_) => ShapeType::PolySetTriangle,
        }
    }

    pub fn type_name(&self) -> &'static str {
        self.shape_type().as_str()
    }

    pub fn is_null(&self) -> bool {
        self.shape_type() == ShapeType::Null
    }

    pub fn bbox(&self, clearance: i32) -> Box2I {
        match self {
            ShapeRef::Rect(s) => s.bbox(clearance),
            ShapeRef::Segment(s) => s.bbox(clearance),
            ShapeRef::LineChain(s) => s.bbox(clearance),
            ShapeRef::Circle(s) => s.bbox(clearance),
            ShapeRef::Simple(s) => s.bbox(clearance),
            ShapeRef::PolySet(s) => s.bbox(clearance),
            ShapeRef::Compound(s) => s.bbox(clearance),
            ShapeRef::Arc(s) => s.bbox(clearance),
            ShapeRef::Null => Box2I::default(),
            ShapeRef::Tri(t) => t.bbox(clearance),
        }
    }

    pub fn centre(&self) -> V2 {
        self.bbox(0).centre()
    }

    pub fn is_solid(&self) -> bool {
        !matches!(self, ShapeRef::LineChain(_) | ShapeRef::Null)
    }

    pub fn get_start(&self) -> V2 {
        match self {
            ShapeRef::Arc(s) => s.p0(),
            ShapeRef::Segment(s) => s.get_start(),
            _ => V2::ZERO,
        }
    }

    pub fn get_end(&self) -> V2 {
        match self {
            ShapeRef::Arc(s) => s.p1(),
            ShapeRef::Segment(s) => s.get_end(),
            _ => V2::ZERO,
        }
    }

    pub fn get_width(&self) -> i32 {
        match self {
            ShapeRef::Arc(s) => s.width(),
            ShapeRef::Segment(s) => s.width(),
            ShapeRef::Rect(s) => s.width(),
            _ => 0,
        }
    }

    pub fn as_line_chain_base(&self) -> Option<&dyn LineChainBase> {
        match self {
            ShapeRef::LineChain(s) => Some(*s),
            ShapeRef::Simple(s) => Some(*s),
            ShapeRef::Tri(t) => Some(t),
            _ => None,
        }
    }

    pub fn collide_seg(&self, seg: &Seg, clearance: i32, actual: Option<&mut i32>, location: Option<&mut V2>) -> bool {
        match self {
            ShapeRef::Rect(s) => s.collide_seg(seg, clearance, actual, location),
            ShapeRef::Segment(s) => s.collide_seg(seg, clearance, actual, location),
            ShapeRef::LineChain(s) => s.collide_seg(seg, clearance, actual, location),
            ShapeRef::Circle(s) => s.collide_seg(seg, clearance, actual, location),
            ShapeRef::Simple(s) => LineChainBase::collide_seg(*s, seg, clearance, actual, location),
            ShapeRef::PolySet(s) => s.collide_seg(seg, clearance, actual, location),
            ShapeRef::Compound(s) => s.collide_seg(seg, clearance, actual, location),
            ShapeRef::Arc(s) => s.collide_seg(seg, clearance, actual, location),
            ShapeRef::Null => false,
            ShapeRef::Tri(t) => t.collide_seg(seg, clearance, actual, location),
        }
    }

    pub fn collide_point(&self, p: V2, clearance: i32, actual: Option<&mut i32>, location: Option<&mut V2>) -> bool {
        match self {
            ShapeRef::Segment(s) => s.collide_point(p, clearance, actual, location),
            ShapeRef::LineChain(s) => s.collide_point(p, clearance, actual, location),
            ShapeRef::Simple(s) => LineChainBase::collide_point(*s, p, clearance, actual, location),
            ShapeRef::PolySet(s) => s.collide_point(p, clearance, actual, location),
            ShapeRef::Arc(s) => s.collide_point(p, clearance, actual, location),
            ShapeRef::Tri(t) => t.collide_point(p, clearance, actual, location),
            _ => self.collide_seg(&Seg::new(p, p), clearance, actual, location),
        }
    }

    pub fn transform_to_polygon(&self, buffer: &mut ShapePolySet, error: i32, error_loc: ErrorLoc) {
        match self {
            ShapeRef::Rect(s) => s.transform_to_polygon(buffer, error, error_loc),
            ShapeRef::Segment(s) => s.transform_to_polygon(buffer, error, error_loc),
            ShapeRef::LineChain(s) => s.transform_to_polygon(buffer, error, error_loc),
            ShapeRef::Circle(s) => s.transform_to_polygon(buffer, error, error_loc),
            ShapeRef::Simple(s) => s.transform_to_polygon(buffer, error, error_loc),
            ShapeRef::PolySet(s) => s.transform_to_polygon(buffer, error, error_loc),
            ShapeRef::Compound(s) => s.transform_to_polygon(buffer, error, error_loc),
            ShapeRef::Arc(s) => s.transform_to_polygon(buffer, error, error_loc),
            ShapeRef::Null | ShapeRef::Tri(_) => {}
        }
    }

    pub fn squared_distance(&self, p: V2, outline_only: bool) -> Ecoord {
        if let Some(lcb) = self.as_line_chain_base() {
            return lcb.squared_distance(p, outline_only);
        }
        if let ShapeRef::PolySet(s) = self {
            return s.squared_distance(p, outline_only);
        }
        let mut buffer = ShapePolySet::new();
        self.transform_to_polygon(&mut buffer, 0, ErrorLoc::Inside);
        if buffer.outline_count() < 1 {
            return ECOORD_MAX;
        }
        buffer.coutline(0).squared_distance(p, outline_only)
    }

    pub fn distance(&self, p: V2) -> i32 {
        (self.squared_distance(p, false) as f64).sqrt() as i32
    }

    pub fn point_inside(&self, pt: V2, accuracy: i32, use_bbox_cache: bool) -> bool {
        if let Some(lcb) = self.as_line_chain_base() {
            return lcb.point_inside(pt, accuracy, use_bbox_cache);
        }
        if let ShapeRef::PolySet(s) = self {
            return s.point_inside(pt, accuracy, use_bbox_cache);
        }
        let mut buffer = ShapePolySet::new();
        self.transform_to_polygon(&mut buffer, accuracy, ErrorLoc::Inside);
        if buffer.outline_count() < 1 {
            return false;
        }
        buffer.coutline(0).point_inside(pt, accuracy, use_bbox_cache)
    }

    pub fn has_indexable_subshapes(&self) -> bool {
        match self {
            ShapeRef::Compound(_) => true,
            ShapeRef::PolySet(s) => s.has_indexable_subshapes(),
            _ => false,
        }
    }

    pub fn get_indexable_subshape_count(&self) -> usize {
        match self {
            ShapeRef::Compound(s) => s.shapes().len(),
            ShapeRef::PolySet(s) => s.get_indexable_subshape_count(),
            _ => 0,
        }
    }

    pub fn get_indexable_subshapes(&self) -> Vec<ShapeRef<'a>> {
        match *self {
            ShapeRef::Compound(s) => s.shapes().iter().map(|sh| sh.as_ref()).collect(),
            ShapeRef::PolySet(s) => s.get_indexable_subshapes().into_iter().map(ShapeRef::Tri).collect(),
            _ => Vec::new(),
        }
    }

    pub fn get_clearance(&self, other: &ShapeRef<'_>) -> i32 {
        let mut actual_clearance = i32::MAX;
        let mut a_shapes = clearance_subshapes(*self);
        let mut b_shapes = clearance_subshapes(*other);
        if self.get_indexable_subshape_count() == 0 {
            a_shapes.push(*self);
        }
        if other.get_indexable_subshape_count() == 0 {
            b_shapes.push(*other);
        }
        for a in &a_shapes {
            for b in &b_shapes {
                let mut temp_dist = 0;
                a.collide(b, i32::MAX / 2, Some(&mut temp_dist), None);
                if temp_dist < actual_clearance {
                    actual_clearance = temp_dist;
                }
            }
        }
        actual_clearance
    }

    pub fn format(&self, cplusplus: bool) -> String {
        match self {
            ShapeRef::Rect(s) => s.format(),
            ShapeRef::Segment(s) => s.format(cplusplus),
            ShapeRef::LineChain(s) => s.format(),
            ShapeRef::Circle(s) => s.format(cplusplus),
            ShapeRef::PolySet(s) => s.format(),
            ShapeRef::Compound(s) => s.format(),
            _ => format!("shape {}", self.shape_type() as i32),
        }
    }
}

fn clearance_subshapes(s: ShapeRef<'_>) -> Vec<ShapeRef<'_>> {
    if let ShapeRef::PolySet(p) = s {
        if p.outline_count() > 0 {
            return vec![ShapeRef::LineChain(p.coutline(0))];
        }
        return Vec::new();
    }
    s.get_indexable_subshapes()
}
