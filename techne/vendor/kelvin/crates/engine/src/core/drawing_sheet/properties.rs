// Port of KiCad 10.0.8 pagelayout_editor/dialogs/properties_frame.cpp: CopyPrmsFromItemToPanel, CopyPrmsFromPanelToItem, CopyPrmsFromGeneralToPanel, CopyPrmsFromPanelToGeneral.

use serde_json::{Value, json};

use crate::project::drawing_sheet::{Color, CornerAnchor, DrawingSheet, DsItem, DsItemKind, HAlign, PageOption, VAlign, Xy, DS_MAX_REPEAT_COUNT, TB_DEFAULT_TEXTSIZE};

use super::geometry::quantize;
use crate::core::CommandError;

const TEXT: u8 = 1;
const LINE: u8 = 2;
const RECT: u8 = 4;
const POLYGONS: u8 = 8;
const BITMAP: u8 = 16;
const ALL: u8 = 31;

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Length,
    Angle,
    Integer,
    Bool,
    Choice(&'static [&'static str]),
    Colour,
}

struct Prop {
    name: &'static str,
    label: &'static str,
    group: &'static str,
    kind: Kind,
    items: u8,
    read_only: bool,
}

const PAGE_OPTIONS: &[&str] = &["Show on all pages", "First page only", "Subsequent pages only"];
const CORNERS: &[&str] = &["Upper Right", "Upper Left", "Lower Right", "Lower Left"];
const H_ALIGN: &[&str] = &["Left", "Center", "Right"];
const V_ALIGN: &[&str] = &["Top", "Middle", "Bottom"];

const fn prop(name: &'static str, label: &'static str, group: &'static str, kind: Kind, items: u8) -> Prop {
    Prop { name, label, group, kind, items, read_only: false }
}

const ITEM_PROPS: &[Prop] = &[
    Prop { name: "type", label: "Item Type", group: "Item", kind: Kind::Text, items: ALL, read_only: true },
    prop("page_option", "Page", "Item", Kind::Choice(PAGE_OPTIONS), ALL),
    prop("info", "Comment", "Item", Kind::Text, ALL),
    prop("text", "Text", "Text", Kind::Text, TEXT),
    prop("font", "Font", "Text", Kind::Text, TEXT),
    prop("bold", "Bold", "Text", Kind::Bool, TEXT),
    prop("italic", "Italic", "Text", Kind::Bool, TEXT),
    prop("h_justify", "Horizontal alignment", "Text", Kind::Choice(H_ALIGN), TEXT),
    prop("v_justify", "Vertical alignment", "Text", Kind::Choice(V_ALIGN), TEXT),
    prop("color", "Color", "Text", Kind::Colour, TEXT),
    prop("size_x", "Text width", "Text", Kind::Length, TEXT),
    prop("size_y", "Text height", "Text", Kind::Length, TEXT),
    prop("bounding_x", "Maximum width", "Text", Kind::Length, TEXT),
    prop("bounding_y", "Maximum height", "Text", Kind::Length, TEXT),
    prop("x", "X", "Position", Kind::Length, ALL),
    prop("y", "Y", "Position", Kind::Length, ALL),
    prop("anchor", "From", "Position", Kind::Choice(CORNERS), ALL),
    prop("end_x", "X", "End Position", Kind::Length, LINE | RECT),
    prop("end_y", "Y", "End Position", Kind::Length, LINE | RECT),
    prop("end_anchor", "From", "End Position", Kind::Choice(CORNERS), LINE | RECT),
    prop("line_width", "Line width", "Item", Kind::Length, TEXT | LINE | RECT | POLYGONS),
    prop("rotation", "Rotation", "Item", Kind::Angle, TEXT | POLYGONS),
    prop("ppi", "Bitmap DPI", "Item", Kind::Integer, BITMAP),
    prop("repeat", "Count", "Repeat Parameters", Kind::Integer, ALL),
    prop("increment_label", "Step text", "Repeat Parameters", Kind::Integer, TEXT),
    prop("step_x", "Step X", "Repeat Parameters", Kind::Length, ALL),
    prop("step_y", "Step Y", "Repeat Parameters", Kind::Length, ALL),
];

const SETTING_PROPS: &[Prop] = &[
    prop("default_text_width", "Text width", "Default Values", Kind::Length, ALL),
    prop("default_text_height", "Text height", "Default Values", Kind::Length, ALL),
    prop("default_line_width", "Line thickness", "Default Values", Kind::Length, ALL),
    prop("default_text_thickness", "Text thickness", "Default Values", Kind::Length, ALL),
    prop("left_margin", "Left", "Page Margins", Kind::Length, ALL),
    prop("right_margin", "Right", "Page Margins", Kind::Length, ALL),
    prop("top_margin", "Top", "Page Margins", Kind::Length, ALL),
    prop("bottom_margin", "Bottom", "Page Margins", Kind::Length, ALL),
];

pub fn class_name(kind: &DsItemKind) -> &'static str {
    match kind {
        DsItemKind::Text(_) => "Text",
        DsItemKind::Segment => "Line",
        DsItemKind::Rect => "Rectangle",
        DsItemKind::Polygons(_) => "Imported Shape",
        DsItemKind::Bitmap(_) => "Image",
    }
}

fn mask(kind: &DsItemKind) -> u8 {
    match kind {
        DsItemKind::Text(_) => TEXT,
        DsItemKind::Segment => LINE,
        DsItemKind::Rect => RECT,
        DsItemKind::Polygons(_) => POLYGONS,
        DsItemKind::Bitmap(_) => BITMAP,
    }
}

fn corner_index(anchor: CornerAnchor) -> usize {
    match anchor {
        CornerAnchor::RtCorner => 0,
        CornerAnchor::LtCorner => 1,
        CornerAnchor::RbCorner => 2,
        CornerAnchor::LbCorner => 3,
    }
}

fn corner_from_index(index: usize) -> CornerAnchor {
    [CornerAnchor::RtCorner, CornerAnchor::LtCorner, CornerAnchor::RbCorner, CornerAnchor::LbCorner][index]
}

fn image_ppi(item: &DsItem) -> i64 {
    let DsItemKind::Bitmap(bitmap) = &item.kind else { return 300 };
    let ppi = bitmap.header().map_or(300, |header| header.ppi);
    (f64::from(ppi) / bitmap.scale) as i64
}

fn value_of(item: &DsItem, name: &str) -> Value {
    let text = if let DsItemKind::Text(text) = &item.kind { Some(text) } else { None };
    match name {
        "type" => json!(class_name(&item.kind)),
        "page_option" => json!(PAGE_OPTIONS[match item.page_option {
            PageOption::AllPages => 0,
            PageOption::FirstPageOnly => 1,
            PageOption::SubsequentPages => 2,
        }]),
        "info" => json!(item.info),
        "x" => json!(item.pos.pos.x),
        "y" => json!(item.pos.pos.y),
        "anchor" => json!(CORNERS[corner_index(item.pos.anchor)]),
        "end_x" => json!(item.end.pos.x),
        "end_y" => json!(item.end.pos.y),
        "end_anchor" => json!(CORNERS[corner_index(item.end.anchor)]),
        "line_width" => json!(item.line_width),
        "repeat" => json!(item.repeat_count),
        "step_x" => json!(item.increment.x),
        "step_y" => json!(item.increment.y),
        "increment_label" => json!(item.increment_label),
        "ppi" => json!(image_ppi(item)),
        "rotation" => match &item.kind {
            DsItemKind::Text(text) => json!(text.orient),
            DsItemKind::Polygons(polygons) => json!(polygons.orient),
            _ => Value::Null,
        },
        _ => {
            let Some(text) = text else { return Value::Null };
            match name {
                "text" => json!(text.text_base),
                "font" => json!(text.font_face),
                "bold" => json!(text.bold),
                "italic" => json!(text.italic),
                "h_justify" => json!(H_ALIGN[text.h_justify as usize]),
                "v_justify" => json!(V_ALIGN[text.v_justify as usize]),
                "color" => text.color.map_or(Value::Null, |c| {
                    json!({ "r": f64::from(c.r) / 255.0, "g": f64::from(c.g) / 255.0, "b": f64::from(c.b) / 255.0, "a": c.a })
                }),
                "size_x" => json!(text.size.x),
                "size_y" => json!(text.size.y),
                "bounding_x" => json!(text.bounding_box_size.x),
                "bounding_y" => json!(text.bounding_box_size.y),
                _ => Value::Null,
            }
        }
    }
}

fn describe_row(prop: &Prop, value: Value) -> Value {
    let (kind, unit, choices): (&str, Value, Value) = match prop.kind {
        Kind::Text => ("string", Value::Null, Value::Null),
        Kind::Length => ("length", json!("mm"), Value::Null),
        Kind::Angle => ("angle", json!("deg"), Value::Null),
        Kind::Integer => ("integer", Value::Null, Value::Null),
        Kind::Bool => ("bool", Value::Null, Value::Null),
        Kind::Choice(choices) => ("enum", Value::Null, json!(choices)),
        Kind::Colour => ("colour", Value::Null, Value::Null),
    };
    json!({ "name": prop.name, "label": prop.label, "group": prop.group, "type": kind, "unit": unit, "choices": choices, "value": value, "writable": !prop.read_only })
}

pub fn describe(item: &DsItem) -> Vec<Value> {
    let kind = mask(&item.kind);
    ITEM_PROPS.iter().filter(|prop| prop.items & kind != 0).map(|prop| describe_row(prop, value_of(item, prop.name))).collect()
}

fn setting_value(sheet: &DrawingSheet, name: &str) -> f64 {
    match name {
        "default_text_width" => sheet.default_text_size.x,
        "default_text_height" => sheet.default_text_size.y,
        "default_line_width" => sheet.default_line_width,
        "default_text_thickness" => sheet.default_text_thickness,
        "left_margin" => sheet.left_margin,
        "right_margin" => sheet.right_margin,
        "top_margin" => sheet.top_margin,
        _ => sheet.bottom_margin,
    }
}

pub fn describe_settings(sheet: &DrawingSheet) -> Vec<Value> {
    SETTING_PROPS.iter().map(|prop| describe_row(prop, json!(setting_value(sheet, prop.name)))).collect()
}

fn out_of_range(name: &str, reason: String) -> CommandError {
    CommandError::PropertyOutOfRange { name: name.to_string(), reason }
}

fn number(name: &str, value: &Value) -> Result<f64, CommandError> {
    value.as_f64().ok_or_else(|| out_of_range(name, format!("expected a number, found {value}")))
}

fn integer(name: &str, value: &Value) -> Result<i64, CommandError> {
    value.as_i64().ok_or_else(|| out_of_range(name, format!("expected an integer, found {value}")))
}

fn text_value<'a>(name: &str, value: &'a Value) -> Result<&'a str, CommandError> {
    value.as_str().ok_or_else(|| out_of_range(name, format!("expected a string, found {value}")))
}

fn boolean(name: &str, value: &Value) -> Result<bool, CommandError> {
    value.as_bool().ok_or_else(|| out_of_range(name, format!("expected true or false, found {value}")))
}

fn choice(name: &str, choices: &[&str], value: &Value) -> Result<usize, CommandError> {
    let found = match value {
        Value::String(text) => choices.iter().position(|choice| choice.eq_ignore_ascii_case(text)),
        Value::Number(number) => number.as_u64().map(|index| index as usize).filter(|index| *index < choices.len()),
        _ => None,
    };
    found.ok_or_else(|| out_of_range(name, format!("{value} is not one of {}", choices.join(", "))))
}

fn validated_length(label: &str, value: &Value, min: f64, max: f64) -> Result<f64, CommandError> {
    let length = quantize(number(label, value)?);
    if length < min {
        return Err(out_of_range(label, format!("{label} must be at least {} mm.", format_mm(min))));
    }
    if length > max {
        return Err(out_of_range(label, format!("{label} must be less than {} mm.", format_mm(max))));
    }
    Ok(length)
}

fn format_mm(value: f64) -> String {
    format!("{value}")
}

fn colour(name: &str, value: &Value) -> Result<Option<Color>, CommandError> {
    if value.is_null() {
        return Ok(None);
    }
    let channel = |key: &str| {
        value.get(key).and_then(Value::as_f64).filter(|v| (0.0..=1.0).contains(v)).ok_or_else(|| out_of_range(name, format!("{key} is a number from 0 to 1")))
    };
    Ok(Some(Color { r: (channel("r")? * 255.0).round() as u8, g: (channel("g")? * 255.0).round() as u8, b: (channel("b")? * 255.0).round() as u8, a: channel("a")? }))
}

pub fn set_item_property(item: &mut DsItem, name: &str, value: &Value) -> Result<(), CommandError> {
    let Some(prop) = ITEM_PROPS.iter().find(|prop| prop.name == name) else {
        return Err(CommandError::UnknownProperty(name.to_string()));
    };
    if prop.items & mask(&item.kind) == 0 {
        return Err(CommandError::PropertyNotAvailable(name.to_string()));
    }
    if prop.read_only {
        return Err(CommandError::ReadOnlyProperty(name.to_string()));
    }
    let length = |value: &Value| number(name, value).map(quantize);
    match name {
        "page_option" => {
            item.page_option = [PageOption::AllPages, PageOption::FirstPageOnly, PageOption::SubsequentPages][choice(name, PAGE_OPTIONS, value)?]
        }
        "info" => item.info = text_value(name, value)?.to_string(),
        "x" => item.pos.pos.x = length(value)?,
        "y" => item.pos.pos.y = length(value)?,
        "anchor" => item.pos.anchor = corner_from_index(choice(name, CORNERS, value)?),
        "end_x" => item.end.pos.x = length(value)?,
        "end_y" => item.end.pos.y = length(value)?,
        "end_anchor" => item.end.anchor = corner_from_index(choice(name, CORNERS, value)?),
        "line_width" => item.line_width = validated_length("Line width", value, 0.0, 10.0)?,
        "repeat" => {
            let count = integer(name, value)?;
            if !(1..=i64::from(DS_MAX_REPEAT_COUNT)).contains(&count) {
                return Err(out_of_range(name, format!("the repeat count is from 1 to {DS_MAX_REPEAT_COUNT}")));
            }
            item.repeat_count = count as i32;
        }
        "step_x" => item.increment.x = length(value)?,
        "step_y" => item.increment.y = length(value)?,
        "increment_label" => {
            let count = integer(name, value)?;
            item.increment_label = i32::try_from(count).map_err(|_| out_of_range(name, "the increment label step fits a 32-bit integer".to_string()))?;
        }
        "rotation" => {
            let degrees = number(name, value)?;
            match &mut item.kind {
                DsItemKind::Text(text) => text.orient = degrees,
                DsItemKind::Polygons(polygons) => polygons.orient = degrees,
                _ => unreachable!("rotation belongs to text and polygons"),
            }
        }
        "ppi" => {
            let ppi = integer(name, value)?;
            let DsItemKind::Bitmap(bitmap) = &mut item.kind else { unreachable!("ppi belongs to bitmaps") };
            if ppi < 1 {
                return Err(out_of_range(name, "the resolution is at least 1".to_string()));
            }
            let image_ppi = bitmap.header().map_or(300, |header| header.ppi);
            bitmap.scale = f64::from(image_ppi) / ppi as f64;
        }
        _ => {
            let DsItemKind::Text(text) = &mut item.kind else { unreachable!("the other properties belong to text") };
            match name {
                "text" => text.text_base = text_value(name, value)?.to_string(),
                "font" => text.font_face = text_value(name, value)?.to_string(),
                "bold" => text.bold = boolean(name, value)?,
                "italic" => text.italic = boolean(name, value)?,
                "h_justify" => text.h_justify = [HAlign::Left, HAlign::Center, HAlign::Right][choice(name, H_ALIGN, value)?],
                "v_justify" => text.v_justify = [VAlign::Top, VAlign::Center, VAlign::Bottom][choice(name, V_ALIGN, value)?],
                "color" => text.color = colour(name, value)?,
                "size_x" => text.size.x = validated_length("Text width", value, 0.0, 100.0)?,
                "size_y" => text.size.y = validated_length("Text height", value, 0.0, 100.0)?,
                "bounding_x" => text.bounding_box_size.x = length(value)?,
                "bounding_y" => text.bounding_box_size.y = length(value)?,
                _ => unreachable!("every text property is listed"),
            }
        }
    }
    Ok(())
}

pub fn set_setting(sheet: &mut DrawingSheet, name: &str, value: &Value) -> Result<(), CommandError> {
    if !SETTING_PROPS.iter().any(|prop| prop.name == name) {
        return Err(CommandError::UnknownProperty(name.to_string()));
    }
    match name {
        "default_text_width" => sheet.default_text_size.x = validated_length("Text width", value, 0.01, 100.0)?,
        "default_text_height" => sheet.default_text_size.y = validated_length("Text height", value, 0.01, 100.0)?,
        "default_line_width" => sheet.default_line_width = validated_length("Line thickness", value, 0.0, 10.0)?,
        "default_text_thickness" => sheet.default_text_thickness = validated_length("Text thickness", value, 0.0, 5.0)?,
        "left_margin" => sheet.left_margin = quantize(number(name, value)?),
        "right_margin" => sheet.right_margin = quantize(number(name, value)?),
        "top_margin" => sheet.top_margin = quantize(number(name, value)?),
        _ => sheet.bottom_margin = quantize(number(name, value)?),
    }
    Ok(())
}

pub fn set_default_values(sheet: &mut DrawingSheet) {
    sheet.default_text_size = Xy { x: TB_DEFAULT_TEXTSIZE, y: TB_DEFAULT_TEXTSIZE };
    sheet.default_line_width = 0.15;
    sheet.default_text_thickness = 0.15;
}
