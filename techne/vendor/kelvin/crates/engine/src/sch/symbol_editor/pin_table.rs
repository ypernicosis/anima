// Port of KiCad 10.0.8 eeschema/dialogs/dialog_lib_edit_pin_table.cpp (GetPinTableColLabel, PIN_INFO_FORMATTER,
// PIN_TABLE_EXPORT, PIN_TABLE_IMPORT), eeschema/pin_type.cpp (PinTypeNames, PinShapeNames, PinOrientationNames),
// LIB_SYMBOL::GetUnitDisplayName and GetBodyStyleDescription (eeschema/lib_symbol.cpp).

use crate::csv::{auto_decode_csv, write_lines};
use crate::libeval::units::{EdaDataType, EdaUnits, SCH_IU_SCALE};
use crate::properties::units::{string_from_value, value_from_string};
use crate::sch::connectivity::design::letter_sub_reference;
use crate::sch::lib_symbol::{LibSymbol, Pin, PinOrientation, PinShape, PinType};

use super::pins::change_length;

#[derive(Clone, Copy, PartialEq)]
enum ColOrder {
    PinCount,
    Number,
    Name,
    Type,
    Shape,
    Orientation,
    NumberSize,
    NameSize,
    Length,
    PosX,
    PosY,
    Visible,
    Unit,
    BodyStyle,
}

const COLUMNS: [ColOrder; 14] = [
    ColOrder::PinCount,
    ColOrder::Number,
    ColOrder::Name,
    ColOrder::Type,
    ColOrder::Shape,
    ColOrder::Orientation,
    ColOrder::NumberSize,
    ColOrder::NameSize,
    ColOrder::Length,
    ColOrder::PosX,
    ColOrder::PosY,
    ColOrder::Visible,
    ColOrder::Unit,
    ColOrder::BodyStyle,
];

const EXPORT_COLS: [ColOrder; 13] = [
    ColOrder::Number,
    ColOrder::Name,
    ColOrder::Type,
    ColOrder::Shape,
    ColOrder::Orientation,
    ColOrder::NumberSize,
    ColOrder::NameSize,
    ColOrder::Length,
    ColOrder::PosX,
    ColOrder::PosY,
    ColOrder::Visible,
    ColOrder::Unit,
    ColOrder::BodyStyle,
];

const PIN_TYPE_NAMES: [(PinType, &str); 12] = [
    (PinType::Input, "Input"),
    (PinType::Output, "Output"),
    (PinType::Bidi, "Bidirectional"),
    (PinType::TriState, "Tri-state"),
    (PinType::Passive, "Passive"),
    (PinType::Nic, "Free"),
    (PinType::Unspecified, "Unspecified"),
    (PinType::PowerIn, "Power input"),
    (PinType::PowerOut, "Power output"),
    (PinType::OpenCollector, "Open collector"),
    (PinType::OpenEmitter, "Open emitter"),
    (PinType::Nc, "Unconnected"),
];

const PIN_SHAPE_NAMES: [(PinShape, &str); 9] = [
    (PinShape::Line, "Line"),
    (PinShape::Inverted, "Inverted"),
    (PinShape::Clock, "Clock"),
    (PinShape::InvertedClock, "Inverted clock"),
    (PinShape::InputLow, "Input low"),
    (PinShape::ClockLow, "Clock low"),
    (PinShape::OutputLow, "Output low"),
    (PinShape::FallingEdgeClock, "Falling edge clock"),
    (PinShape::NonLogic, "NonLogic"),
];

const PIN_ORIENTATION_NAMES: [(PinOrientation, &str); 4] = [
    (PinOrientation::Right, "Right"),
    (PinOrientation::Left, "Left"),
    (PinOrientation::Up, "Up"),
    (PinOrientation::Down, "Down"),
];

const UNITS_ALL: &str = "ALL";
const DEMORGAN_ALL: &str = "ALL";
const BOOL_TRUE: &str = "True";
const BOOL_FALSE: &str = "False";

fn get_pin_table_col_label(col: ColOrder) -> &'static str {
    match col {
        ColOrder::PinCount => "Count",
        ColOrder::Number => "Number",
        ColOrder::Name => "Name",
        ColOrder::Type => "Electrical Type",
        ColOrder::Shape => "Graphic Style",
        ColOrder::Orientation => "Orientation",
        ColOrder::NumberSize => "Number Text Size",
        ColOrder::NameSize => "Name Text Size",
        ColOrder::Length => "Length",
        ColOrder::PosX => "X Position",
        ColOrder::PosY => "Y Position",
        ColOrder::Visible => "Visible",
        ColOrder::Unit => "Unit",
        ColOrder::BodyStyle => "Body Style",
    }
}

fn get_col_type_for_string(text: &str) -> Option<ColOrder> {
    COLUMNS.into_iter().find(|&col| get_pin_table_col_label(col).to_lowercase() == text.to_lowercase())
}

fn name_of<T: PartialEq + Copy>(names: &[(T, &'static str)], value: T) -> &'static str {
    names.iter().find(|(candidate, _)| *candidate == value).map(|(_, name)| *name).unwrap_or_default()
}

fn value_of<T: Copy>(names: &[(T, &'static str)], text: &str) -> Option<T> {
    names.iter().find(|(_, name)| name.to_lowercase() == text.to_lowercase()).map(|(value, _)| *value)
}

pub fn get_unit_display_name(symbol: &LibSymbol, unit: i32, label: bool) -> String {
    match symbol.unit_display_names.get(&unit) {
        Some(name) => name.clone(),
        None if label => format!("Unit {}", letter_sub_reference(unit, 'A' as u32)),
        None => letter_sub_reference(unit, 'A' as u32),
    }
}

pub fn get_body_style_description(symbol: &LibSymbol, body_style: i32) -> String {
    if symbol.demorgan {
        match body_style {
            2 => return "Alternate".to_string(),
            1 => return "Standard".to_string(),
            _ => {}
        }
    } else if symbol.is_multi_body_style() && body_style >= 1 && body_style as usize <= symbol.body_style_names.len() {
        return symbol.body_style_names[body_style as usize - 1].clone();
    }
    "?".to_string()
}

struct PinInfoFormatter<'a> {
    symbol: &'a LibSymbol,
    units: EdaUnits,
}

impl PinInfoFormatter<'_> {
    fn string_from_value(&self, value: i32) -> String {
        string_from_value(&SCH_IU_SCALE, self.units, f64::from(value), false, EdaDataType::Distance)
    }

    fn value_from_string(&self, text: &str) -> i32 {
        value_from_string(&SCH_IU_SCALE, self.units, text, EdaDataType::Distance) as i32
    }

    fn format(&self, pin: &Pin, field: ColOrder) -> String {
        match field {
            ColOrder::Name => pin.name.clone(),
            ColOrder::Number => pin.number.clone(),
            ColOrder::Type => name_of(&PIN_TYPE_NAMES, pin.kind).to_string(),
            ColOrder::Shape => name_of(&PIN_SHAPE_NAMES, pin.shape).to_string(),
            ColOrder::Orientation => name_of(&PIN_ORIENTATION_NAMES, pin.orientation).to_string(),
            ColOrder::NumberSize => self.string_from_value(pin.number_text_size),
            ColOrder::NameSize => self.string_from_value(pin.name_text_size),
            ColOrder::Length => self.string_from_value(pin.length),
            ColOrder::PosX => self.string_from_value(pin.position.x),
            ColOrder::PosY => self.string_from_value(pin.position.y),
            ColOrder::Visible => (if pin.visible { BOOL_TRUE } else { BOOL_FALSE }).to_string(),
            ColOrder::Unit if self.symbol.unit_count <= 1 || pin.unit == 0 => UNITS_ALL.to_string(),
            ColOrder::Unit => get_unit_display_name(self.symbol, pin.unit, true),
            ColOrder::BodyStyle if !self.symbol.is_multi_body_style() => UNITS_ALL.to_string(),
            ColOrder::BodyStyle if pin.body_style == 0 => DEMORGAN_ALL.to_string(),
            ColOrder::BodyStyle => get_body_style_description(self.symbol, pin.body_style),
            ColOrder::PinCount => String::new(),
        }
    }

    fn update_pin(&self, pin: &mut Pin, value: &str, field: ColOrder, messages: &mut Vec<String>) {
        match field {
            ColOrder::Number => pin.set_number(value),
            ColOrder::Name => pin.set_name(value),
            ColOrder::Type => pin.kind = value_of(&PIN_TYPE_NAMES, value).unwrap_or(pin.kind),
            ColOrder::Shape => pin.shape = value_of(&PIN_SHAPE_NAMES, value).unwrap_or(pin.shape),
            ColOrder::Orientation => pin.orientation = value_of(&PIN_ORIENTATION_NAMES, value).unwrap_or(pin.orientation),
            ColOrder::NumberSize => pin.number_text_size = self.value_from_string(value),
            ColOrder::NameSize => pin.name_text_size = self.value_from_string(value),
            ColOrder::Length => change_length(pin, self.value_from_string(value)),
            ColOrder::PosX => pin.position.x = self.value_from_string(value),
            ColOrder::PosY => pin.position.y = self.value_from_string(value),
            ColOrder::Visible => pin.visible = bool_from_string(value, messages),
            ColOrder::Unit if self.symbol.unit_count <= 1 => {}
            ColOrder::Unit if value.to_lowercase() == UNITS_ALL.to_lowercase() => pin.unit = 0,
            ColOrder::Unit => {
                if let Some(unit) = (1..=self.symbol.unit_count)
                    .find(|&unit| value == get_unit_display_name(self.symbol, unit, true) || value == get_unit_display_name(self.symbol, unit, false))
                {
                    pin.unit = unit;
                }
            }
            ColOrder::BodyStyle if !self.symbol.is_multi_body_style() => {}
            ColOrder::BodyStyle if value.to_lowercase() == DEMORGAN_ALL.to_lowercase() => pin.body_style = 0,
            ColOrder::BodyStyle => {
                if let Some(body_style) =
                    (1..=self.symbol.body_style_count()).find(|&body_style| value == get_body_style_description(self.symbol, body_style))
                {
                    pin.body_style = body_style;
                }
            }
            ColOrder::PinCount => {}
        }
    }
}

fn bool_from_string(value: &str, messages: &mut Vec<String>) -> bool {
    if value == "1" {
        return true;
    }
    if value == "0" {
        return false;
    }
    if value.to_lowercase() == BOOL_TRUE.to_lowercase() {
        return true;
    }
    if value.to_lowercase() == BOOL_FALSE.to_lowercase() {
        return false;
    }
    messages.push(format!("The value '{value}' can't be converted to boolean correctly, it has been interpreted as 'False'"));
    false
}

pub fn export_data(symbol: &LibSymbol, pins: &[&Pin], units: EdaUnits) -> String {
    let formatter = PinInfoFormatter { symbol, units };
    let mut export_table: Vec<Vec<String>> = vec![EXPORT_COLS.iter().map(|&col| get_pin_table_col_label(col).to_string()).collect()];
    for pin in pins {
        export_table.push(EXPORT_COLS.iter().map(|&col| formatter.format(pin, col)).collect());
    }
    write_lines(&export_table)
}

pub fn import_data(symbol: &LibSymbol, text: &str, units: EdaUnits) -> (Vec<Pin>, Vec<String>) {
    let mut messages = Vec::new();
    let Some(csv_data) = auto_decode_csv(text) else { return (Vec::new(), messages) };
    let header_cols: Vec<Option<ColOrder>> = csv_data[0].iter().map(|header| get_col_type_for_string(header)).collect();
    let unknown_headers: Vec<&str> =
        csv_data[0].iter().zip(&header_cols).filter(|(_, col)| col.is_none()).map(|(header, _)| header.as_str()).collect();
    if !unknown_headers.is_empty() {
        messages.push(format!("Unknown columns in data: {}. These columns will be ignored.", unknown_headers.join(", ")));
    }
    let formatter = PinInfoFormatter { symbol, units };
    let mut pins = Vec::new();
    for cols in &csv_data[1..] {
        let mut pin = Pin::new();
        for (value, col) in cols.iter().zip(&header_cols) {
            if let Some(col) = col {
                formatter.update_pin(&mut pin, value, *col, &mut messages);
            }
        }
        pins.push(pin);
    }
    (pins, messages)
}
