// Port of KiCad 10.0.8 eeschema/sch_label.cpp (persisted state, spin style) and libs/kimath/src/geometry/eda_angle.cpp
// (KeepUpright).

use crate::kiid::Kiid;

use super::common::{EdaText, HAlign, VAlign};
use super::field::{Field, FieldId};
use super::format::mils_to_iu;
use super::shape::normalize_degrees;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelKind {
    Local,
    Global,
    Hierarchical,
    Directive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelShape {
    Input,
    Output,
    Bidi,
    TriState,
    Unspecified,
    Dot,
    Round,
    Diamond,
    Rectangle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinStyle {
    Left,
    Up,
    Right,
    Bottom,
}

pub fn rotate_ccw(spin: SpinStyle) -> SpinStyle {
    match spin {
        SpinStyle::Left => SpinStyle::Bottom,
        SpinStyle::Bottom => SpinStyle::Right,
        SpinStyle::Right => SpinStyle::Up,
        SpinStyle::Up => SpinStyle::Left,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub kind: LabelKind,
    pub text: EdaText,
    pub shape: LabelShape,
    pub pin_length: i32,
    pub fields: Vec<Field>,
    pub fields_autoplaced: bool,
    pub uuid: Kiid,
}

impl Label {
    pub fn new(kind: LabelKind) -> Label {
        let mut text = EdaText::new("");
        text.multiline = false;
        let mut fields = Vec::new();
        let shape = match kind {
            LabelKind::Local | LabelKind::Hierarchical => LabelShape::Input,
            LabelKind::Global => {
                text.v_align = VAlign::Center;
                let mut field = Field::new(FieldId::IntersheetRefs, "Intersheetrefs", 0);
                field.set_text("${INTERSHEET_REFS}");
                field.text.visible = false;
                field.text.v_align = VAlign::Center;
                fields.push(field);
                LabelShape::Bidi
            }
            LabelKind::Directive => LabelShape::Round,
        };
        Label { kind, text, shape, pin_length: mils_to_iu(100.0), fields, fields_autoplaced: false, uuid: Kiid::random() }
    }

    pub fn centers_vertically(&self) -> bool {
        matches!(self.kind, LabelKind::Global | LabelKind::Hierarchical)
    }

    pub fn next_field_ordinal(&self) -> i32 {
        super::field::next_field_ordinal(&self.fields)
    }
}

pub fn set_spin_style(text: &mut EdaText, spin: SpinStyle, center_vertically: bool) {
    let (angle, h_align) = match spin {
        SpinStyle::Right => (0.0, HAlign::Left),
        SpinStyle::Up => (90.0, HAlign::Left),
        SpinStyle::Left => (0.0, HAlign::Right),
        SpinStyle::Bottom => (90.0, HAlign::Right),
    };
    text.angle = angle;
    text.h_align = h_align;
    text.v_align = if center_vertically { VAlign::Center } else { VAlign::Bottom };
}

pub fn spin_style(text: &EdaText) -> SpinStyle {
    let right = text.h_align == HAlign::Right;
    match (text.angle == 90.0, right) {
        (true, true) => SpinStyle::Bottom,
        (true, false) => SpinStyle::Up,
        (false, true) => SpinStyle::Left,
        (false, false) => SpinStyle::Right,
    }
}

pub fn keep_upright(degrees: f64) -> f64 {
    let normalized = normalize_degrees(degrees);
    if normalized <= 45.0 || normalized >= 315.0 || (normalized > 135.0 && normalized <= 225.0) { 0.0 } else { 90.0 }
}
