use crate::pcb::text::EdaText as PcbEdaText;
use crate::sch::common::EdaText as SchEdaText;

use super::core::{Accessor, GetFn, SetFn};
use super::item::{ItemMut, ItemRef};
use super::value::{PropError, Value};

pub type Done = Result<(), PropError>;

pub fn wrong_item() -> ! {
    panic!("a property was applied to an item of another class")
}

pub fn int(value: Value) -> i32 {
    match value {
        Value::Int(v) | Value::Enum(v) => v,
        _ => panic!("the property value is not an integer"),
    }
}

pub fn long(value: Value) -> i64 {
    match value {
        Value::Long(v) => v,
        _ => panic!("the property value is not a long"),
    }
}

pub fn uint(value: Value) -> u32 {
    match value {
        Value::Uint(v) => v,
        _ => panic!("the property value is not unsigned"),
    }
}

pub fn double(value: Value) -> f64 {
    match value {
        Value::Double(v) | Value::Angle(v) => v,
        _ => panic!("the property value is not a double"),
    }
}

pub fn clamp_sch_text_size(size: i32) -> i32 {
    size.clamp(10, 2_500_000)
}

pub fn boolean(value: Value) -> bool {
    match value {
        Value::Bool(v) => v,
        _ => panic!("the property value is not a boolean"),
    }
}

pub fn string(value: Value) -> String {
    match value {
        Value::Str(v) => v,
        _ => panic!("the property value is not a string"),
    }
}

pub fn opt_int(value: Value) -> Option<i32> {
    match value {
        Value::OptInt(v) => v,
        _ => panic!("the property value is not an optional integer"),
    }
}

pub fn opt_double(value: Value) -> Option<f64> {
    match value {
        Value::OptDouble(v) => v,
        _ => panic!("the property value is not an optional double"),
    }
}

pub fn read_only(get: GetFn) -> Option<Accessor> {
    Some(Accessor { get, set: None, incomplete: "" })
}

pub fn read_write(get: GetFn, set: SetFn) -> Option<Accessor> {
    Some(Accessor { get, set: Some(set), incomplete: "" })
}

pub fn partial(get: GetFn, set: SetFn, incomplete: &'static str) -> Option<Accessor> {
    Some(Accessor { get, set: Some(set), incomplete })
}

pub fn accessor(class: &str, name: &str) -> Option<Accessor> {
    super::acc_eda::accessor(class, name)
        .or_else(|| super::acc_board::accessor(class, name))
        .or_else(|| super::acc_pcb::accessor(class, name))
        .or_else(|| super::acc_sch::accessor(class, name))
}

pub enum TextRef<'a> {
    Pcb(&'a PcbEdaText),
    Sch(&'a SchEdaText),
}

pub enum TextMut<'a> {
    Pcb(&'a mut PcbEdaText),
    Sch(&'a mut SchEdaText),
}

pub fn text_ref<'a>(item: &'a ItemRef) -> TextRef<'a> {
    match item {
        ItemRef::PcbText(t) => TextRef::Pcb(&t.base),
        ItemRef::PcbField(f) => TextRef::Pcb(&f.text.base),
        ItemRef::PcbTextBox(t) => TextRef::Pcb(&t.text),
        ItemRef::PcbTableCell(c) => TextRef::Pcb(&c.textbox.text),
        ItemRef::Dimension(d) => TextRef::Pcb(&d.text.base),
        ItemRef::SchText(t) => TextRef::Sch(&t.text),
        ItemRef::SchTextBox(t) => TextRef::Sch(&t.text),
        ItemRef::SchField(f) => TextRef::Sch(&f.text),
        ItemRef::SchLabel(l) => TextRef::Sch(&l.text),
        _ => wrong_item(),
    }
}

pub fn text_mut<'a>(item: &'a mut ItemMut) -> TextMut<'a> {
    match item {
        ItemMut::PcbText(t) => TextMut::Pcb(&mut t.base),
        ItemMut::PcbField(f) => TextMut::Pcb(&mut f.text.base),
        ItemMut::PcbTextBox(t) => TextMut::Pcb(&mut t.text),
        ItemMut::PcbTableCell(c) => TextMut::Pcb(&mut c.textbox.text),
        ItemMut::Dimension(d) => TextMut::Pcb(&mut d.text.base),
        ItemMut::SchText(t) => TextMut::Sch(&mut t.text),
        ItemMut::SchTextBox(t) => TextMut::Sch(&mut t.text),
        ItemMut::SchField(f) => TextMut::Sch(&mut f.text),
        ItemMut::SchLabel(l) => TextMut::Sch(&mut l.text),
        _ => wrong_item(),
    }
}

pub fn unported<T>(needs: &'static str) -> Result<T, PropError> {
    Err(PropError::SetterIncomplete(needs))
}
