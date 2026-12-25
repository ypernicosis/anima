// Port of KiCad 10.0.8 pcbnew/router/pns_debug_decorator.h.

use std::cell::RefCell;

use crate::geom::box2::Box2I;
use crate::geom::seg::Seg;
use crate::geom::shape::ShapeRef;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_rect::ShapeRect;
use crate::geom::V2;
use crate::settings::color4d::EdaColor;

use super::pns_item::ItemRef;

pub trait DebugDecorator {
    fn is_debug_enabled(&self) -> bool;

    fn set_iteration(&self, _iter: i32) {}

    fn message(&self, _msg: &str) {}

    fn new_stage(&self, _name: &str, _iter: i32) {}

    fn begin_group(&self, _name: &str, _level: i32) {}

    fn end_group(&self) {}

    fn add_point(&self, _p: V2, _color: EdaColor, _size: i32, _name: &str) {}

    fn add_item(&self, _item: ItemRef<'_>, _color: EdaColor, _override_width: i32, _name: &str) {}

    fn add_shape(&self, _shape: ShapeRef<'_>, _color: EdaColor, _override_width: i32, _name: &str) {}

    fn add_box(&self, bbox: &Box2I, color: EdaColor, override_width: i32, name: &str) {
        let r = ShapeRect::from_box(bbox);
        self.add_shape(ShapeRef::Rect(&r), color, override_width, name);
    }

    fn add_seg(&self, seg: &Seg, color: EdaColor, override_width: i32, name: &str) {
        let mut lc = ShapeLineChain::new();
        lc.append(seg.a, false);
        lc.append(seg.b, false);
        self.add_shape(ShapeRef::LineChain(&lc), color, override_width, name);
    }

    fn clear(&self) {}
}

pub fn pns_dbg(dbg: Option<&dyn DebugDecorator>) -> Option<&dyn DebugDecorator> {
    dbg.filter(|d| d.is_debug_enabled())
}

pub struct NullDebugDecorator;

impl DebugDecorator for NullDebugDecorator {
    fn is_debug_enabled(&self) -> bool {
        false
    }
}

#[derive(Default)]
pub struct RecordingDebugDecorator {
    pub entries: RefCell<Vec<String>>,
}

impl RecordingDebugDecorator {
    fn record(&self, entry: String) {
        self.entries.borrow_mut().push(entry);
    }
}

impl DebugDecorator for RecordingDebugDecorator {
    fn is_debug_enabled(&self) -> bool {
        true
    }

    fn set_iteration(&self, iter: i32) {
        self.record(format!("iteration {iter}"));
    }

    fn message(&self, msg: &str) {
        self.record(format!("message {msg}"));
    }

    fn new_stage(&self, name: &str, iter: i32) {
        self.record(format!("stage {name} {iter}"));
    }

    fn begin_group(&self, name: &str, level: i32) {
        self.record(format!("begin-group {name} {level}"));
    }

    fn end_group(&self) {
        self.record("end-group".to_string());
    }

    fn add_point(&self, p: V2, _color: EdaColor, size: i32, name: &str) {
        self.record(format!("point {name} {} {} {size}", p.x, p.y));
    }

    fn add_item(&self, item: ItemRef<'_>, _color: EdaColor, override_width: i32, name: &str) {
        self.record(format!("item {name} {} {override_width}", item.kind_str()));
    }

    fn add_shape(&self, shape: ShapeRef<'_>, _color: EdaColor, override_width: i32, name: &str) {
        self.record(format!("shape {name} {} {override_width}", shape.type_name()));
    }

    fn clear(&self) {
        self.entries.borrow_mut().clear();
    }
}
