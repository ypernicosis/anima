// Port of KiCad 10.0.8 pcbnew/pcb_io/allegro/convert/allegro_pcb_structs.h: the file header and the fields of each
// block that the board builder reads. The fields that no code reads are read from the stream and dropped.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FmtVer {
    PreV16,
    V160,
    V162,
    V164,
    V165,
    V166,
    V172,
    V174,
    V175,
    V180,
    V181,
    V190,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LayerInfo {
    pub class: u8,
    pub subclass: u8,
}

pub mod layer_class {
    pub const BOARD_GEOMETRY: u8 = 0x01;
    pub const COMPONENT_VALUE: u8 = 0x02;
    pub const DEVICE_TYPE: u8 = 0x03;
    pub const DRAWING_FORMAT: u8 = 0x04;
    pub const ETCH: u8 = 0x06;
    pub const MANUFACTURING: u8 = 0x07;
    pub const ANALYSIS: u8 = 0x08;
    pub const PACKAGE_GEOMETRY: u8 = 0x09;
    pub const PACKAGE_KEEPIN: u8 = 0x0A;
    pub const PACKAGE_KEEPOUT: u8 = 0x0B;
    pub const PIN: u8 = 0x0C;
    pub const REF_DES: u8 = 0x0D;
    pub const ROUTE_KEEPIN: u8 = 0x0E;
    pub const ROUTE_KEEPOUT: u8 = 0x0F;
    pub const TOLERANCE: u8 = 0x10;
    pub const USER_PART_NUMBER: u8 = 0x11;
    pub const VIA_CLASS: u8 = 0x12;
    pub const VIA_KEEPOUT: u8 = 0x13;
    pub const ANTI_ETCH: u8 = 0x14;
    pub const BOUNDARY: u8 = 0x15;
    pub const CONSTRAINTS_REGION: u8 = 0x16;
}

pub mod subclass {
    pub const BGEOM_OUTLINE: u8 = 0xEA;
    pub const BGEOM_CONSTRAINT_AREA: u8 = 0xEB;
    pub const BGEOM_OFF_GRID_AREA: u8 = 0xEC;
    pub const BGEOM_SOLDERMASK_BOTTOM: u8 = 0xED;
    pub const BGEOM_SOLDERMASK_TOP: u8 = 0xEE;
    pub const BGEOM_ASSEMBLY_DETAIL: u8 = 0xEF;
    pub const BGEOM_SILKSCREEN_BOTTOM: u8 = 0xF0;
    pub const BGEOM_SILKSCREEN_TOP: u8 = 0xF1;
    pub const BGEOM_SWITCH_AREA_BOTTOM: u8 = 0xF2;
    pub const BGEOM_SWITCH_AREA_TOP: u8 = 0xF3;
    pub const BGEOM_BOTH_ROOMS: u8 = 0xF4;
    pub const BGEOM_BOTTOM_ROOM: u8 = 0xF5;
    pub const BGEOM_TOP_ROOM: u8 = 0xF6;
    pub const BGEOM_PLACE_GRID_BOTTOM: u8 = 0xF7;
    pub const BGEOM_PLACE_GRID_TOP: u8 = 0xF8;
    pub const BGEOM_DIMENSION: u8 = 0xF9;
    pub const BGEOM_TOOLING_CORNERS: u8 = 0xFA;
    pub const BGEOM_ASSEMBLY_NOTES: u8 = 0xFB;
    pub const BGEOM_PLATING_BAR: u8 = 0xFC;
    pub const BGEOM_DESIGN_OUTLINE: u8 = 0xFD;

    pub const DISPLAY_BOTTOM: u8 = 0xF8;
    pub const DISPLAY_TOP: u8 = 0xF9;
    pub const SILKSCREEN_BOTTOM: u8 = 0xFA;
    pub const SILKSCREEN_TOP: u8 = 0xFB;
    pub const ASSEMBLY_BOTTOM: u8 = 0xFC;
    pub const ASSEMBLY_TOP: u8 = 0xFD;

    pub const ANALYSIS_PCB_TEMPERATURE: u8 = 0xF8;
    pub const ANALYSIS_HIGH_ISOCONTOUR: u8 = 0xF9;
    pub const ANALYSIS_MEDIUM3_ISOCONTOUR: u8 = 0xFA;
    pub const ANALYSIS_MEDIUM2_ISOCONTOUR: u8 = 0xFB;
    pub const ANALYSIS_MEDIUM1_ISOCONTOUR: u8 = 0xFC;
    pub const ANALYSIS_LOW_ISOCONTOUR: u8 = 0xFD;

    pub const DFMT_REVISION_DATA: u8 = 0xF9;
    pub const DFMT_REVISION_BLOCK: u8 = 0xFA;
    pub const DFMT_TITLE_DATA: u8 = 0xFB;
    pub const DFMT_TITLE_BLOCK: u8 = 0xFC;
    pub const DFMT_OUTLINE: u8 = 0xFD;

    pub const PGEOM_PASTEMASK_BOTTOM: u8 = 0xEC;
    pub const PGEOM_PASTEMASK_TOP: u8 = 0xED;
    pub const PGEOM_DFA_BOUND_BOTTOM: u8 = 0xEE;
    pub const PGEOM_DFA_BOUND_TOP: u8 = 0xEF;
    pub const PGEOM_DISPLAY_BOTTOM: u8 = 0xF1;
    pub const PGEOM_DISPLAY_TOP: u8 = 0xF2;
    pub const PGEOM_SOLDERMASK_BOTTOM: u8 = 0xF3;
    pub const PGEOM_SOLDERMASK_TOP: u8 = 0xF4;
    pub const PGEOM_BODY_CENTER: u8 = 0xF5;
    pub const PGEOM_SILKSCREEN_BOTTOM: u8 = 0xF6;
    pub const PGEOM_SILKSCREEN_TOP: u8 = 0xF7;
    pub const PGEOM_PAD_STACK_NAME: u8 = 0xF8;
    pub const PGEOM_PIN_NUMBER: u8 = 0xF9;
    pub const PGEOM_PLACE_BOUND_BOTTOM: u8 = 0xFA;
    pub const PGEOM_PLACE_BOUND_TOP: u8 = 0xFB;
    pub const PGEOM_ASSEMBLY_BOTTOM: u8 = 0xFC;
    pub const PGEOM_ASSEMBLY_TOP: u8 = 0xFD;

    pub const MFR_XSECTION_CHART: u8 = 0xF0;
    pub const MFR_NO_PROBE_BOTTOM: u8 = 0xF1;
    pub const MFR_NO_PROBE_TOP: u8 = 0xF2;
    pub const MFR_AUTOSILK_BOTTOM: u8 = 0xF3;
    pub const MFR_AUTOSILK_TOP: u8 = 0xF4;
    pub const MFR_PROBE_BOTTOM: u8 = 0xF5;
    pub const MFR_PROBE_TOP: u8 = 0xF6;
    pub const MFR_NCDRILL_FIGURE: u8 = 0xF7;
    pub const MFR_NCDRILL_LEGEND: u8 = 0xF8;
    pub const MFR_NO_GLOSS_INTERNAL: u8 = 0xF9;
    pub const MFR_NO_GLOSS_BOTTOM: u8 = 0xFA;
    pub const MFR_NO_GLOSS_TOP: u8 = 0xFB;
    pub const MFR_NO_GLOSS_ALL: u8 = 0xFC;
    pub const MFR_PHOTOPLOT_OUTLINE: u8 = 0xFD;

    pub const CREG_ALL: u8 = 0xFD;
    pub const KEEPIN_ALL: u8 = 0xFD;
    pub const KEEPOUT_BOTTOM: u8 = 0xFB;
    pub const KEEPOUT_TOP: u8 = 0xFC;
    pub const KEEPOUT_ALL: u8 = 0xFD;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LinkedList {
    pub tail: u32,
    pub head: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardUnits {
    Mils = 1,
    Inches = 2,
    Millimeters = 3,
    Centimeters = 4,
    Micrometers = 5,
}

#[derive(Debug, Clone, Default)]
pub struct Header {
    pub magic: u32,
    pub object_count: u32,
    pub ll_0x04: LinkedList,
    pub ll_0x06: LinkedList,
    pub ll_0x0c: LinkedList,
    pub ll_shapes: LinkedList,
    pub ll_0x14: LinkedList,
    pub ll_0x1b_nets: LinkedList,
    pub ll_0x1c: LinkedList,
    pub ll_0x24_0x28: LinkedList,
    pub ll_unknown1: LinkedList,
    pub ll_0x2b: LinkedList,
    pub ll_0x03_0x30: LinkedList,
    pub ll_0x0a: LinkedList,
    pub ll_0x1d_0x1e_0x1f: LinkedList,
    pub ll_unknown2: LinkedList,
    pub ll_0x38: LinkedList,
    pub ll_0x2c: LinkedList,
    pub ll_0x0c_2: LinkedList,
    pub ll_unknown3: LinkedList,
    pub ll_unknown5: LinkedList,
    pub ll_0x36: LinkedList,
    pub ll_unknown6: LinkedList,
    pub ll_0x0a_2: LinkedList,
    pub ll_v18: Option<[LinkedList; 6]>,
    pub allegro_version: Vec<u8>,
    pub board_units: Option<BoardUnits>,
    pub units_divisor: u32,
    pub string_count: u32,
    pub x27_end: u32,
    pub layer_map: Vec<u32>,
}
