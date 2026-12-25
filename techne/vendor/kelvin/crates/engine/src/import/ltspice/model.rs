// Port of KiCad 10.0.8 eeschema/sch_io/ltspice/ltspice_schematic.h: the data structures of the LTspice reader.

use std::collections::BTreeMap;

use crate::geom::box2::Box2I;
use crate::geom::V2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStyle {
    Solid,
    Dash,
    Dot,
    DashDot,
    DashDotDot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineWidth {
    Normal,
    Wide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    PinInput,
    Output,
    Bidir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolType {
    Cell,
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Justification {
    None,
    Bottom,
    Left,
    Right,
    Center,
    Top,
    VBottom,
    VLeft,
    VRight,
    VCenter,
    VTop,
    Invisible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    R0,
    R90,
    R180,
    R270,
    M0,
    M90,
    M180,
    M270,
}

#[derive(Debug, Clone, Copy)]
pub struct Line {
    pub start: V2,
    pub end: V2,
    pub line_width: LineWidth,
    pub line_style: LineStyle,
}

#[derive(Debug, Clone)]
pub struct LtPin {
    pub pin_location: V2,
    pub pin_justification: Justification,
    pub name_off_set: i32,
    pub pin_attribute: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy)]
pub struct Circle {
    pub top_left: V2,
    pub bot_right: V2,
    pub line_width: LineWidth,
    pub line_style: LineStyle,
}

#[derive(Debug, Clone, Copy)]
pub struct LtWindow {
    pub window_number: i32,
    pub font_size: i32,
    pub position: V2,
    pub justification: Justification,
}

#[derive(Debug, Clone, Copy)]
pub struct Arc {
    pub top_left: V2,
    pub bot_right: V2,
    pub arc_start: V2,
    pub arc_end: V2,
    pub line_width: LineWidth,
    pub line_style: LineStyle,
}

#[derive(Debug, Clone, Copy)]
pub struct Rectangle {
    pub top_left: V2,
    pub bot_right: V2,
    pub line_width: LineWidth,
    pub line_style: LineStyle,
}

#[derive(Debug, Clone, Copy)]
pub struct Wire {
    pub start: V2,
    pub end: V2,
}

#[derive(Debug, Clone)]
pub struct Flag {
    pub offset: V2,
    pub font_size: i32,
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct DataFlag {
    pub offset: V2,
    pub font_size: i32,
    pub expression: String,
}

#[derive(Debug, Clone)]
pub struct Text {
    pub offset: V2,
    pub justification: Justification,
    pub font_size: i32,
    pub value: String,
}

#[derive(Debug, Clone, Copy)]
pub struct IoPin {
    pub location: V2,
    pub polarity: Polarity,
}

#[derive(Debug, Clone, Copy)]
pub struct BusTap {
    pub start: V2,
    pub end: V2,
}

#[derive(Debug, Clone)]
pub struct LtSymbol {
    pub name: String,
    pub asy_key: String,
    pub symbol_type: SymbolType,
    pub offset: V2,
    pub sym_attributes: BTreeMap<String, String>,
    pub pins: Vec<LtPin>,
    pub lines: Vec<Line>,
    pub circles: Vec<Circle>,
    pub windows: Vec<LtWindow>,
    pub arcs: Vec<Arc>,
    pub rectangles: Vec<Rectangle>,
    pub texts: Vec<Text>,
    pub symbol_orientation: Orientation,
}

impl LtSymbol {
    pub fn new(name: &str) -> LtSymbol {
        LtSymbol {
            name: name.to_string(),
            asy_key: String::new(),
            symbol_type: SymbolType::Cell,
            offset: V2::ZERO,
            sym_attributes: BTreeMap::new(),
            pins: Vec::new(),
            lines: Vec::new(),
            circles: Vec::new(),
            windows: Vec::new(),
            arcs: Vec::new(),
            rectangles: Vec::new(),
            texts: Vec::new(),
            symbol_orientation: Orientation::R0,
        }
    }

    pub fn attribute(&self, key: &str) -> String {
        self.sym_attributes.get(key).cloned().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct LtAsc {
    pub sheet_size: V2,
    pub version: i32,
    pub version_minor: i32,
    pub sheet_number: i32,
    pub symbols: Vec<LtSymbol>,
    pub lines: Vec<Line>,
    pub circles: Vec<Circle>,
    pub arcs: Vec<Arc>,
    pub rectangles: Vec<Rectangle>,
    pub wires: Vec<Wire>,
    pub flags: Vec<Flag>,
    pub data_flags: Vec<DataFlag>,
    pub iopins: Vec<IoPin>,
    pub bustap: Vec<BusTap>,
    pub texts: Vec<Text>,
    pub bounding_box: Box2I,
}
