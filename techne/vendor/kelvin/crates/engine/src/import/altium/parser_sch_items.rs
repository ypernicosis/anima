// Port of KiCad 10.0.8 eeschema/sch_io/altium/altium_parser_sch.cpp and its header: the records from ASCH_BEZIER on.

use super::parser_sch::*;
use super::props_utils::{read_bool, read_double, read_int, read_string, Props};
use crate::geom::vector2d::V2;

#[derive(Debug, Clone, Default)]
pub struct AschBezier {
    pub owner: AschOwner,
    pub border: AschBorder,
    pub points: Vec<V2>,
}

impl AschBezier {
    pub fn new(props: &Props) -> AschBezier {
        AschBezier { owner: AschOwner::new(props), border: AschBorder::new(props), points: read_points(props) }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschPolyline {
    pub owner: AschOwner,
    pub border: AschBorder,
    pub points: Vec<V2>,
    pub line_style: i32,
}

impl AschPolyline {
    pub fn new(props: &Props) -> AschPolyline {
        let line_style_ext = read_enum(props, "LINESTYLEEXT", 0, 3, line_style::SOLID);
        AschPolyline {
            owner: AschOwner::new(props),
            border: AschBorder::new(props),
            points: read_points(props),
            line_style: read_enum(props, "LINESTYLE", 0, 3, line_style_ext),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschPolygon {
    pub owner: AschOwner,
    pub fill: AschFill,
    pub border: AschBorder,
    pub points: Vec<V2>,
}

impl AschPolygon {
    pub fn new(props: &Props) -> AschPolygon {
        AschPolygon { owner: AschOwner::new(props), fill: AschFill::new(props), border: AschBorder::new(props), points: read_points(props) }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschRoundRectangle {
    pub owner: AschOwner,
    pub fill: AschFill,
    pub border: AschBorder,
    pub bottom_left: V2,
    pub top_right: V2,
    pub corner_radius: V2,
}

impl AschRoundRectangle {
    pub fn new(props: &Props) -> AschRoundRectangle {
        AschRoundRectangle {
            owner: AschOwner::new(props),
            fill: AschFill::new(props),
            border: AschBorder::new(props),
            bottom_left: read_location(props),
            top_right: read_corner(props),
            corner_radius: V2::new(
                read_kicad_unit_frac(props, "CORNERXRADIUS"),
                read_kicad_unit_frac(props, "CORNERYRADIUS").wrapping_neg(),
            ),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschArc {
    pub owner: AschOwner,
    pub border: AschBorder,
    pub fill: AschFill,
    pub is_elliptical: bool,
    pub center: V2,
    pub radius: i32,
    pub secondary_radius: i32,
    pub start_angle: f64,
    pub end_angle: f64,
}

impl AschArc {
    pub fn new(props: &Props) -> AschArc {
        let is_elliptical = read_record(props) == record::ELLIPTICAL_ARC;
        let radius = read_kicad_unit_frac(props, "RADIUS");
        AschArc {
            owner: AschOwner::new(props),
            border: AschBorder::new(props),
            fill: AschFill::new(props),
            is_elliptical,
            center: read_location(props),
            radius,
            secondary_radius: if is_elliptical { read_kicad_unit_frac(props, "SECONDARYRADIUS") } else { radius },
            start_angle: read_double(props, "STARTANGLE", 0.0),
            end_angle: read_double(props, "ENDANGLE", 0.0),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschEllipse {
    pub owner: AschOwner,
    pub fill: AschFill,
    pub border: AschBorder,
    pub center: V2,
    pub radius: i32,
    pub secondary_radius: f64,
}

impl AschEllipse {
    pub fn new(props: &Props) -> AschEllipse {
        AschEllipse {
            owner: AschOwner::new(props),
            fill: AschFill::new(props),
            border: AschBorder::new(props),
            center: read_location(props),
            radius: read_kicad_unit_frac(props, "RADIUS"),
            secondary_radius: f64::from(read_kicad_unit_frac(props, "SECONDARYRADIUS")),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschLine {
    pub owner: AschOwner,
    pub border: AschBorder,
    pub point1: V2,
    pub point2: V2,
    pub line_style: i32,
}

impl AschLine {
    pub fn new(props: &Props) -> AschLine {
        let line_style_ext = read_enum(props, "LINESTYLEEXT", 0, 3, line_style::SOLID);
        AschLine {
            owner: AschOwner::new(props),
            border: AschBorder::new(props),
            point1: read_location(props),
            point2: read_corner(props),
            line_style: read_enum(props, "LINESTYLE", 0, 3, line_style_ext),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschSignalHarness {
    pub owner: AschOwner,
    pub point1: V2,
    pub point2: V2,
    pub points: Vec<V2>,
    pub color: i32,
    pub line_width: i32,
}

impl AschSignalHarness {
    pub fn new(props: &Props) -> AschSignalHarness {
        AschSignalHarness {
            owner: AschOwner::new(props),
            point1: V2::default(),
            point2: V2::default(),
            points: read_points(props),
            color: read_int(props, "COLOR", 0),
            line_width: read_kicad_unit_frac(props, "LINEWIDTH"),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschHarnessConnector {
    pub owner: AschOwner,
    pub location: V2,
    pub size: V2,
    pub area_color: i32,
    pub color: i32,
    pub line_width: i32,
    pub primary_connection_position: i32,
    pub harness_connector_side: i32,
}

impl AschHarnessConnector {
    pub fn new(props: &Props) -> AschHarnessConnector {
        AschHarnessConnector {
            owner: AschOwner { indexinsheet: 0, ..AschOwner::new(props) },
            location: read_location(props),
            size: V2::new(read_kicad_unit_frac(props, "XSIZE"), read_kicad_unit_frac(props, "YSIZE")),
            color: read_int(props, "COLOR", 0),
            area_color: read_int(props, "AREACOLOR", 0),
            line_width: 0,
            primary_connection_position: read_int(props, "PRIMARYCONNECTIONPOSITION", 0),
            harness_connector_side: read_enum(props, "SIDE", 0, 3, entry_side::RIGHT),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschHarnessEntry {
    pub owner: AschOwner,
    pub area_color: i32,
    pub color: i32,
    pub distance_from_top: i32,
    pub text_color: i32,
    pub text_font_id: i32,
    pub text_style: i32,
    pub owner_index_additional_list: bool,
    pub name: String,
    pub side: i32,
}

impl AschHarnessEntry {
    pub fn new(props: &Props) -> AschHarnessEntry {
        AschHarnessEntry {
            owner: AschOwner::new(props),
            distance_from_top: read_kicad_unit_frac1(props, "DISTANCEFROMTOP"),
            side: read_enum(props, "SIDE", 0, 3, entry_side::LEFT),
            name: read_string(props, "NAME", ""),
            owner_index_additional_list: read_bool(props, "OWNERINDEXADDITIONALLIST", true),
            color: read_int(props, "COLOR", 0),
            area_color: read_int(props, "AREACOLOR", 0),
            text_color: read_int(props, "TEXTCOLOR", 0),
            text_font_id: read_int(props, "TEXTFONTID", 0),
            text_style: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschHarnessType {
    pub owner: AschOwner,
    pub color: i32,
    pub font_id: i32,
    pub is_hidden: bool,
    pub owner_index_additional_list: bool,
    pub location: V2,
    pub text: String,
}

impl AschHarnessType {
    pub fn new(props: &Props) -> AschHarnessType {
        AschHarnessType {
            owner: AschOwner::new(props),
            text: read_string(props, "TEXT", ""),
            location: read_location(props),
            is_hidden: read_bool(props, "ISHIDDEN", false),
            owner_index_additional_list: read_bool(props, "OWNERINDEXADDITIONALLIST", true),
            color: read_int(props, "COLOR", 0),
            font_id: read_int(props, "TEXTFONTID", 0),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschRectangle {
    pub owner: AschOwner,
    pub fill: AschFill,
    pub border: AschBorder,
    pub bottom_left: V2,
    pub top_right: V2,
}

impl AschRectangle {
    pub fn new(props: &Props) -> AschRectangle {
        AschRectangle {
            owner: AschOwner::new(props),
            fill: AschFill::new(props),
            border: AschBorder::new(props),
            bottom_left: read_location(props),
            top_right: read_corner(props),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschSheetSymbol {
    pub owner: AschOwner,
    pub location: V2,
    pub size: V2,
    pub is_solid: bool,
    pub color: i32,
    pub areacolor: i32,
}

impl AschSheetSymbol {
    pub fn new(props: &Props) -> AschSheetSymbol {
        AschSheetSymbol {
            owner: AschOwner::new(props),
            location: read_location(props),
            size: V2::new(read_kicad_unit_frac(props, "XSIZE"), read_kicad_unit_frac(props, "YSIZE")),
            is_solid: read_bool(props, "ISSOLID", false),
            color: read_int(props, "COLOR", 0),
            areacolor: read_int(props, "AREACOLOR", 0),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschSheetEntry {
    pub owner: AschOwner,
    pub distance_from_top: i32,
    pub side: i32,
    pub iotype: i32,
    pub style: i32,
    pub name: String,
    pub harness_type: String,
}

impl AschSheetEntry {
    pub fn new(props: &Props) -> AschSheetEntry {
        AschSheetEntry {
            owner: AschOwner::new(props),
            distance_from_top: read_kicad_unit_frac1(props, "DISTANCEFROMTOP"),
            side: read_enum(props, "SIDE", 0, 3, entry_side::LEFT),
            name: read_string(props, "NAME", ""),
            harness_type: read_string(props, "HARNESSTYPE", ""),
            iotype: read_enum(props, "IOTYPE", 0, 3, port_iotype::UNSPECIFIED),
            style: read_enum(props, "STYLE", 0, 7, port_style::NONE_HORIZONTAL),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschPowerPort {
    pub owner: AschOwner,
    pub text: String,
    pub show_net_name: bool,
    pub location: V2,
    pub orientation: i32,
    pub style: i32,
}

impl AschPowerPort {
    pub fn new(props: &Props) -> AschPowerPort {
        AschPowerPort {
            owner: AschOwner::new(props),
            location: read_location(props),
            orientation: read_enum(props, "ORIENTATION", 0, 3, orientation::RIGHTWARDS),
            text: read_string(props, "TEXT", ""),
            show_net_name: read_bool(props, "SHOWNETNAME", true),
            style: read_enum(props, "STYLE", 0, 10, power_port_style::CIRCLE),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschPort {
    pub owner: AschOwner,
    pub name: String,
    pub harness_type: String,
    pub location: V2,
    pub width: i32,
    pub height: i32,
    pub area_color: i32,
    pub color: i32,
    pub text_color: i32,
    pub font_id: i32,
    pub align: i32,
    pub io_type: i32,
    pub style: i32,
}

impl AschPort {
    pub fn new(props: &Props) -> AschPort {
        AschPort {
            owner: AschOwner::new(props),
            location: read_location(props),
            name: read_string(props, "NAME", ""),
            harness_type: read_string(props, "HARNESSTYPE", ""),
            width: read_kicad_unit_frac(props, "WIDTH"),
            height: read_kicad_unit_frac(props, "HEIGHT"),
            io_type: read_enum(props, "IOTYPE", 0, 3, port_iotype::UNSPECIFIED),
            style: read_enum(props, "STYLE", 0, 7, port_style::NONE_HORIZONTAL),
            area_color: read_int(props, "AREACOLOR", 0),
            color: read_int(props, "COLOR", 0),
            font_id: read_int(props, "TEXTFONTID", 0),
            text_color: read_int(props, "TEXTCOLOR", 0),
            align: read_enum(props, "ALIGNMENT", 0, 2, port_alignment::CENTER),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschNoErc {
    pub location: V2,
    pub is_active: bool,
    pub suppress_all: bool,
}

impl AschNoErc {
    pub fn new(props: &Props) -> AschNoErc {
        AschNoErc {
            location: read_location(props),
            is_active: read_bool(props, "ISACTIVE", true),
            suppress_all: read_bool(props, "SUPPRESSALL", true),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschNetLabel {
    pub owner: AschOwner,
    pub text: String,
    pub location: V2,
    pub justification: i32,
    pub orientation: i32,
}

impl AschNetLabel {
    pub fn new(props: &Props) -> AschNetLabel {
        AschNetLabel {
            owner: AschOwner::new(props),
            text: read_string(props, "TEXT", ""),
            location: read_location(props),
            justification: read_enum(props, "JUSTIFICATION", 0, 8, justification::BOTTOM_LEFT),
            orientation: read_enum(props, "ORIENTATION", 0, 3, orientation::RIGHTWARDS),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschBus {
    pub owner: AschOwner,
    pub line_width: i32,
    pub points: Vec<V2>,
}

impl AschBus {
    pub fn new(props: &Props) -> AschBus {
        AschBus { owner: AschOwner::new(props), points: read_points(props), line_width: read_kicad_unit_frac(props, "LINEWIDTH") }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschJunction {
    pub owner: AschOwner,
    pub location: V2,
}

impl AschJunction {
    pub fn new(props: &Props) -> AschJunction {
        AschJunction { owner: AschOwner::new(props), location: read_location(props) }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschImage {
    pub owner: AschOwner,
    pub border: AschBorder,
    pub filename: String,
    pub location: V2,
    pub corner: V2,
    pub embedimage: bool,
    pub keepaspect: bool,
}

impl AschImage {
    pub fn new(props: &Props) -> AschImage {
        AschImage {
            owner: AschOwner::new(props),
            border: AschBorder::new(props),
            filename: read_string(props, "FILENAME", ""),
            location: read_location(props),
            corner: read_corner(props),
            embedimage: read_bool(props, "EMBEDIMAGE", false),
            keepaspect: read_bool(props, "KEEPASPECT", false),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschSheetFont {
    pub owner: AschOwner,
    pub font_name: String,
    pub size: i32,
    pub rotation: i32,
    pub area_color: i32,
    pub italic: bool,
    pub bold: bool,
    pub underline: bool,
}

impl AschSheetFont {
    pub fn new(props: &Props, id: i32) -> AschSheetFont {
        AschSheetFont {
            owner: AschOwner::new(props),
            font_name: read_string(props, &format!("FONTNAME{id}"), ""),
            size: read_kicad_unit_frac(props, &format!("SIZE{id}")),
            rotation: read_int(props, &format!("ROTATION{id}"), 0),
            italic: read_bool(props, &format!("ITALIC{id}"), false),
            bold: read_bool(props, &format!("BOLD{id}"), false),
            underline: read_bool(props, &format!("UNDERLINE{id}"), false),
            area_color: read_int(props, &format!("AREACOLOR{id}"), 0),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschSheet {
    pub owner: AschOwner,
    pub fonts: Vec<AschSheetFont>,
    pub use_custom_sheet: bool,
    pub custom_size: V2,
    pub sheet_size: i32,
    pub sheet_orientation: i32,
}

impl AschSheet {
    pub fn new(props: &Props) -> AschSheet {
        let font_count = read_int(props, "FONTIDCOUNT", 0);
        AschSheet {
            owner: AschOwner::new(props),
            fonts: (1..=font_count).map(|i| AschSheetFont::new(props, i)).collect(),
            use_custom_sheet: read_bool(props, "USECUSTOMSHEET", false),
            custom_size: V2::new(read_kicad_unit_frac(props, "CUSTOMX"), read_kicad_unit_frac(props, "CUSTOMY")),
            sheet_size: read_enum(props, "SHEETSTYLE", 0, 17, sheet_size::A4),
            sheet_orientation: read_enum(props, "WORKSPACEORIENTATION", 0, 1, workspace_orientation::LANDSCAPE),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschSheetName {
    pub owner: AschOwner,
    pub text: String,
    pub orientation: i32,
    pub location: V2,
    pub is_hidden: bool,
}

impl AschSheetName {
    pub fn new(props: &Props) -> AschSheetName {
        AschSheetName {
            owner: AschOwner::new(props),
            text: read_string(props, "TEXT", ""),
            orientation: read_enum(props, "ORIENTATION", 0, 3, orientation::RIGHTWARDS),
            location: read_location(props),
            is_hidden: read_bool(props, "ISHIDDEN", false),
        }
    }
}

pub type AschFileName = AschSheetName;

#[derive(Debug, Clone, Default)]
pub struct AschDesignator {
    pub owner: AschOwner,
    pub name: String,
    pub text: String,
    pub font_id: i32,
    pub orientation: i32,
    pub justification: i32,
    pub location: V2,
}

impl AschDesignator {
    pub fn new(props: &Props) -> AschDesignator {
        AschDesignator {
            owner: AschOwner::new(props),
            name: read_string(props, "NAME", ""),
            text: read_string(props, "TEXT", ""),
            font_id: read_int(props, "FONTID", 0),
            justification: read_enum(props, "JUSTIFICATION", 0, 8, justification::BOTTOM_LEFT),
            orientation: read_enum(props, "ORIENTATION", 0, 3, orientation::RIGHTWARDS),
            location: read_location(props),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschImplementation {
    pub owner: AschOwner,
    pub name: String,
    pub model_type: String,
    pub libname: String,
    pub description: String,
    pub is_current: bool,
}

impl AschImplementation {
    pub fn new(props: &Props) -> AschImplementation {
        AschImplementation {
            owner: AschOwner::new(props),
            name: read_string(props, "MODELNAME", ""),
            model_type: read_string(props, "MODELTYPE", ""),
            libname: read_string(props, "MODELDATAFILE0", ""),
            description: read_string(props, "DESCRIPTION", ""),
            is_current: read_bool(props, "ISCURRENT", false),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschBusEntry {
    pub owner: AschOwner,
    pub location: V2,
    pub corner: V2,
}

impl AschBusEntry {
    pub fn new(props: &Props) -> AschBusEntry {
        AschBusEntry { owner: AschOwner::new(props), location: read_location(props), corner: read_corner(props) }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AschParameter {
    pub owner: AschOwner,
    pub location: V2,
    pub justification: i32,
    pub orientation: i32,
    pub name: String,
    pub text: String,
    pub is_hidden: bool,
    pub is_mirrored: bool,
    pub is_show_name: bool,
    pub font_id: i32,
}

impl AschParameter {
    pub fn new(props: &Props) -> AschParameter {
        AschParameter {
            owner: AschOwner::new(props),
            location: read_location(props),
            justification: read_enum(props, "JUSTIFICATION", 0, 8, justification::BOTTOM_LEFT),
            orientation: read_enum(props, "ORIENTATION", 0, 3, orientation::RIGHTWARDS),
            name: read_string(props, "NAME", ""),
            text: read_string(props, "TEXT", ""),
            is_hidden: read_bool(props, "ISHIDDEN", false),
            is_mirrored: read_bool(props, "ISMIRRORED", false),
            is_show_name: read_bool(props, "SHOWNAME", false),
            font_id: read_int(props, "FONTID", 0),
        }
    }
}
