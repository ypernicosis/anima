// Port of KiCad 10.0.8 pcbnew/tools/pcb_point_editor.cpp (SHAPE_GROUP_POINT_EDIT_BEHAVIOR).

use crate::geom::V2;
use crate::geom::box2::Box2I;

use super::item::Drawing;
use super::point_editor::{EditPoints, Edited, pin_edited_corner};
use super::shape::EdaShape;
use super::units::ki_round;

const RECT_TOP_LEFT: usize = 0;
const RECT_TOP_RIGHT: usize = 1;
const RECT_BOT_RIGHT: usize = 2;
const RECT_BOT_LEFT: usize = 3;
const RECT_CENTER: usize = 4;
const MIN_SCALE: f64 = 0.01;

pub enum GroupEdit {
    Move(V2),
    Scale { about: V2, scale: f64 },
}

pub fn group_box(boxes: impl IntoIterator<Item = Box2I>) -> Box2I {
    let mut merged = Box2I::default();
    for found in boxes {
        merged.merge(&found);
    }
    merged
}

pub fn make_group_points(bbox: &Box2I) -> EditPoints {
    let (top_left, bot_right) = (bbox.origin(), bbox.end());
    let mut points = EditPoints::default();
    points.add_point(top_left);
    points.add_point(V2::new(bot_right.x, top_left.y));
    points.add_point(bot_right);
    points.add_point(V2::new(top_left.x, bot_right.y));
    points.add_point(bbox.centre());
    points.add_indicator_line(RECT_TOP_LEFT, RECT_TOP_RIGHT);
    points.add_indicator_line(RECT_TOP_RIGHT, RECT_BOT_RIGHT);
    points.add_indicator_line(RECT_BOT_RIGHT, RECT_BOT_LEFT);
    points.add_indicator_line(RECT_BOT_LEFT, RECT_TOP_LEFT);
    points
}

pub fn update_group(old_box: &Box2I, edited: Edited, points: &EditPoints) -> GroupEdit {
    let old_center = old_box.centre();
    if edited == Edited::Point(RECT_CENTER) {
        return GroupEdit::Move(points.points[RECT_CENTER] - old_center);
    }
    let mut top_left = points.points[RECT_TOP_LEFT];
    let mut top_right = points.points[RECT_TOP_RIGHT];
    let mut bot_left = points.points[RECT_BOT_LEFT];
    let mut bot_right = points.points[RECT_BOT_RIGHT];
    pin_edited_corner(edited, &mut top_left, &mut top_right, &mut bot_left, &mut bot_right, 0, 0);
    let sx = f64::from(bot_right.x - top_left.x) / old_box.width() as f64;
    let sy = f64::from(bot_right.y - top_left.y) / old_box.height() as f64;
    let scale = (sx + sy) / 2.0;
    GroupEdit::Scale { about: old_center, scale: if scale < MIN_SCALE { MIN_SCALE } else { scale } }
}

pub fn apply_group_edit(drawing: &mut Drawing, edit: &GroupEdit, original_width: f64) -> f64 {
    let Drawing::Shape(shape) = drawing else { return original_width };
    match *edit {
        GroupEdit::Move(delta) => {
            shape.base.move_by(delta);
            original_width
        }
        GroupEdit::Scale { about, scale } => {
            shape.base.move_by(V2::new(-about.x, -about.y));
            shape.base.scale(scale);
            shape.base.move_by(about);
            let width = original_width * scale;
            shape.base.stroke.width = ki_round(width);
            width
        }
    }
}

pub fn shape_of(drawing: &Drawing) -> Option<&EdaShape> {
    match drawing {
        Drawing::Shape(shape) => Some(&shape.base),
        _ => None,
    }
}
