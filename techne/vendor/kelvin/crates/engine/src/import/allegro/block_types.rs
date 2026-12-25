// Port of KiCad 10.0.8 pcbnew/pcb_io/allegro/convert/allegro_pcb_structs.h: the block structs. A field that no code reads
// is read from the stream and dropped.

#![allow(dead_code)]

use std::collections::HashMap;

use super::structs::{FmtVer, Header, LayerInfo};

#[derive(Debug, Clone)]
pub struct Arc {
    pub sub_type: u8,
    pub width: u32,
    pub parent: u32,
    pub start_x: i32,
    pub start_y: i32,
    pub end_x: i32,
    pub end_y: i32,
    pub center_x: f64,
    pub center_y: f64,
    pub radius: f64,
}

#[derive(Debug, Clone)]
pub enum Substruct {
    Word(u32),
    Pair([u32; 2]),
    Text(Vec<u8>),
    Other,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub hdr1: u16,
    pub sub_type: u8,
    pub hdr2: u8,
    pub size: u16,
    pub substruct: Substruct,
}

#[derive(Debug, Clone)]
pub struct NetAssignment {
    pub net: u32,
    pub conn_item: u32,
}

#[derive(Debug, Clone)]
pub struct Track {
    pub layer: LayerInfo,
    pub net_assignment: u32,
    pub first_seg_ptr: u32,
}

#[derive(Debug, Clone)]
pub struct Component {
    pub comp_device_type: u32,
    pub symbol_name: u32,
    pub first_inst_ptr: u32,
    pub fields: u32,
}

#[derive(Debug, Clone)]
pub struct ComponentInst {
    pub fp_inst_ptr: u32,
    pub ref_des_str_ptr: u32,
    pub first_pad_ptr: u32,
}

#[derive(Debug, Clone)]
pub struct PinNumber {
    pub str_ptr: Option<u32>,
    pub str_ptr_16x: Option<u32>,
    pub pin_name_ptr: u32,
}

#[derive(Debug, Clone)]
pub struct PinDef {
    pub layer: LayerInfo,
    pub shape: Option<u8>,
    pub shape_16x: Option<u32>,
    pub drill_char: Option<u8>,
    pub drill_chars: Option<u32>,
    pub coords: [i32; 2],
    pub size: [i32; 2],
    pub group_ptr: u32,
}

#[derive(Debug, Clone)]
pub struct PadDef {
    pub name_str_id: u32,
    pub coords_x: i32,
    pub coords_y: i32,
    pub pad_stack: u32,
    pub flags: u32,
    pub rotation: u32,
}

#[derive(Debug, Clone)]
pub struct Rect0E {
    pub layer: LayerInfo,
    pub fp_ptr: u32,
    pub coords: [i32; 4],
    pub rotation: u32,
}

#[derive(Debug, Clone)]
pub struct Graphic {
    pub layer: LayerInfo,
    pub parent: u32,
    pub flags: u32,
    pub segment_ptr: u32,
}

#[derive(Debug, Clone)]
pub struct Segment {
    pub parent: u32,
    pub flags: u32,
    pub width: u32,
    pub start_x: i32,
    pub start_y: i32,
    pub end_x: i32,
    pub end_y: i32,
}

#[derive(Debug, Clone)]
pub struct Net {
    pub net_name: u32,
    pub net_type: u32,
    pub assignment: u32,
    pub ratline: u32,
    pub fields_ptr: u32,
    pub match_group_ptr: u32,
    pub model_ptr: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct PadstackComponent {
    pub kind: u8,
    pub w: i32,
    pub h: i32,
    pub z1: Option<i32>,
    pub x3: i32,
    pub x4: i32,
    pub shape_ptr: u32,
}

pub mod pad_type {
    pub const NULL: u8 = 0x00;
    pub const CIRCLE: u8 = 0x02;
    pub const OCTAGON: u8 = 0x03;
    pub const CROSS: u8 = 0x04;
    pub const SQUARE: u8 = 0x05;
    pub const RECTANGLE: u8 = 0x06;
    pub const DIAMOND: u8 = 0x07;
    pub const PENTAGON: u8 = 0x0a;
    pub const OBLONG_X: u8 = 0x0b;
    pub const OBLONG_Y: u8 = 0x0c;
    pub const HEXAGON_X: u8 = 0x0f;
    pub const HEXAGON_Y: u8 = 0x10;
    pub const TRIANGLE: u8 = 0x12;
    pub const SHAPE_SYMBOL: u8 = 0x16;
    pub const ROUNDED_RECTANGLE: u8 = 0x1b;
    pub const CHAMFERED_RECTANGLE: u8 = 0x1c;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadKind {
    ThroughVia,
    Via,
    SmdPin,
    Slot,
    Npth,
}

#[derive(Debug, Clone)]
pub struct Padstack {
    pub pad_str: u32,
    pub n: u8,
    pub drill_size: u32,
    pub slot_x: u32,
    pub slot_y: u32,
    pub layer_count: usize,
    pub plated: bool,
    pub pad_kind: Option<PadKind>,
    pub drill_chars: Option<u32>,
    pub drill_char_16x: Option<u8>,
    pub components: Vec<PadstackComponent>,
    pub num_fixed_comp_entries: usize,
    pub num_comps_per_layer: usize,
}

#[derive(Debug, Clone)]
pub struct ConstraintSet {
    pub name_str_key: u32,
    pub field_ptr: u32,
    pub data_b: Vec<[u8; 56]>,
}

#[derive(Debug, Clone)]
pub struct Rect24 {
    pub layer: LayerInfo,
    pub parent: u32,
    pub coords: [i32; 4],
    pub rotation: u32,
}

#[derive(Debug, Clone)]
pub struct MatchGroup {
    pub member_ptr: u32,
    pub group_ptr: u32,
    pub const_ptr: u32,
}

#[derive(Debug, Clone)]
pub struct Shape28 {
    pub layer: LayerInfo,
    pub unknown2: u32,
    pub first_keepout_ptr: u32,
    pub first_segment_ptr: u32,
    pub table_ptr: u32,
    pub table_ptr_16x: u32,
    pub coords: [i32; 4],
}

impl Shape28 {
    pub fn table_ptr(&self) -> u32 {
        if self.table_ptr != 0 { self.table_ptr } else { self.table_ptr_16x }
    }
}

#[derive(Debug, Clone)]
pub enum LayerNames {
    Ref(Vec<u32>),
    Inline(Vec<Vec<u8>>),
}

#[derive(Debug, Clone)]
pub struct LayerList {
    pub names: LayerNames,
}

#[derive(Debug, Clone)]
pub struct FootprintDef {
    pub fp_str_ref: u32,
    pub first_inst_ptr: u32,
    pub sym_lib_path_ptr: u32,
}

#[derive(Debug, Clone)]
pub struct Table {
    pub sub_type: u16,
    pub string_ptr: u32,
    pub ptr1: u32,
    pub ptr2: u32,
    pub ptr3: u32,
    pub flags: u32,
}

#[derive(Debug, Clone)]
pub struct FootprintInst {
    pub layer: u8,
    pub flags: u32,
    pub rotation: u32,
    pub coord_x: i32,
    pub coord_y: i32,
    pub inst_ref: u32,
    pub inst_ref_16x: u32,
    pub graphic_ptr: u32,
    pub first_pad_ptr: u32,
    pub text_ptr: u32,
    pub assembly_ptr: u32,
    pub areas_ptr: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlignment {
    Left,
    Right,
    Center,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextReversal {
    Straight,
    Reversed,
    Reversed3,
    Unknown,
}

#[derive(Debug, Clone, Copy)]
pub struct TextProperties {
    pub key: u8,
    pub flags: u8,
    pub alignment: TextAlignment,
    pub reversal: TextReversal,
}

#[derive(Debug, Clone)]
pub struct StrWrapper {
    pub layer: LayerInfo,
    pub font: Option<TextProperties>,
    pub font_16x: Option<TextProperties>,
    pub str_graphic_ptr: u32,
    pub ptr_group_17x: Option<u32>,
    pub ptr_group_16x: Option<u32>,
    pub coords_x: u32,
    pub coords_y: u32,
    pub rotation: u32,
}

impl StrWrapper {
    pub fn font(&self) -> TextProperties {
        self.font.or(self.font_16x).expect("a text wrapper always carries one font")
    }

    pub fn group_ptr(&self) -> u32 {
        self.ptr_group_17x.or(self.ptr_group_16x).unwrap_or(0)
    }
}

#[derive(Debug, Clone)]
pub struct SGraphic {
    pub layer_code: u16,
    pub wrapper_ptr: u32,
    pub coords_x: u32,
    pub coords_y: u32,
    pub value: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct PlacedPad {
    pub layer: LayerInfo,
    pub net_ptr: u32,
    pub flags: u32,
    pub next_in_fp: u32,
    pub parent_fp: u32,
    pub track: u32,
    pub pad_ptr: u32,
    pub ratline: u32,
    pub ptr_pin_number: u32,
    pub next_in_comp_inst: u32,
    pub name_text: u32,
    pub coords: [i32; 4],
}

#[derive(Debug, Clone)]
pub struct Via {
    pub layer: LayerInfo,
    pub net_ptr: u32,
    pub coords_x: i32,
    pub coords_y: i32,
    pub connection: u32,
    pub padstack: u32,
}

#[derive(Debug, Clone)]
pub struct Keepout {
    pub layer: LayerInfo,
    pub flags: u32,
    pub first_segment_ptr: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct FontDef {
    pub char_height: u32,
    pub char_width: u32,
    pub stroke_width: u32,
}

#[derive(Debug, Clone)]
pub struct DefTable {
    pub code: u16,
    pub font_defs: Vec<FontDef>,
}

#[derive(Debug, Clone)]
pub struct PtrArray {
    pub group_ptr: u32,
    pub capacity: u32,
    pub count: u32,
    pub ptrs: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct FilmListNode {
    pub layer: LayerInfo,
}

#[derive(Debug, Clone)]
pub struct Film {
    pub layer_list: u32,
}

#[derive(Debug, Clone)]
pub struct FilmLayerList {
    pub parent: u32,
    pub head: u32,
}

#[derive(Debug, Clone)]
pub enum Data {
    Arc(Arc),
    Field(Field),
    NetAssignment(NetAssignment),
    Track(Track),
    Component(Component),
    ComponentInst(ComponentInst),
    PinNumber(PinNumber),
    PinDef(PinDef),
    PadDef(PadDef),
    Rect0E(Rect0E),
    Graphic(Graphic),
    Segment(Segment),
    Net(Net),
    Padstack(Padstack),
    ConstraintSet(ConstraintSet),
    Rect24(Rect24),
    MatchGroup(MatchGroup),
    Shape(Shape28),
    LayerList(LayerList),
    FootprintDef(FootprintDef),
    Table(Table),
    FootprintInst(FootprintInst),
    StrWrapper(StrWrapper),
    SGraphic(SGraphic),
    PlacedPad(PlacedPad),
    Via(Via),
    Keepout(Keepout),
    DefTable(DefTable),
    PtrArray(PtrArray),
    Film(Film),
    FilmLayerList(FilmLayerList),
    FilmListNode(FilmListNode),
    Other,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub block_type: u8,
    pub offset: usize,
    pub key: u32,
    pub next: u32,
    pub data: Data,
}

impl Block {
    pub fn primary_next(&self) -> u32 {
        match self.block_type {
            0x01 | 0x03 | 0x04 | 0x05 | 0x0E | 0x14 | 0x15 | 0x16 | 0x17 | 0x1B | 0x1D | 0x1E | 0x1F | 0x2B | 0x2D | 0x2E | 0x30 | 0x32 | 0x24 | 0x28 | 0x2C
            | 0x33 | 0x36 | 0x37 => self.next,
            _ => 0,
        }
    }
}

pub struct RawBoard {
    pub sentinels: std::collections::HashSet<u32>,
    pub header: Header,
    pub fmt_ver: FmtVer,
    pub string_table: HashMap<u32, Vec<u8>>,
    pub blocks: Vec<Block>,
    pub key_map: HashMap<u32, usize>,
}
