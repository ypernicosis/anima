// Port of KiCad 10.0.8 pcbnew/python/plugins/qrcode_footprint_wizard.py.

use crate::geom::V2;
use crate::pcb::item::Drawing;
use crate::pcb::layer::{F_CRTYD, F_CU, F_MASK, F_SILKS, Lset, PcbLayerId};
use crate::pcb::pad::PadAttrib;
use crate::pcb::padstack::PadShape;
use crate::pcb::shape::{FillType, Shape, ShapeType};
use crate::pcb::text::FieldId;

use super::pads::new_pad;
use super::qr_encoder::{LEVEL_H, LEVEL_L, LEVEL_M, LEVEL_Q, MAX_TYPE_NUMBER, QrCode, get_max_length};
use super::{Draw, Num, Param, Params, Units, WizardDef, from_mm};

pub(super) const QRCODE: WizardDef = WizardDef {
    name: "2D Barcode QRCode",
    description: "QR Code barcode generator",
    reference_prefix: "QR***",
    parameters,
    check,
    value,
    build,
};

const PIXEL_WIDTH: &str = "Qr Pixel Width";
const BORDER: &str = "Border Margin (Px)";
const LEVEL: &str = "Error Correction Level";
const TYPE_NUMBER: &str = "Type Number";
const CONTENTS: &str = "Contents";

fn parameters() -> Vec<Param> {
    vec![
        Param::new("Barcode", PIXEL_WIDTH, Units::Mm, "0.5"),
        Param::new("Barcode", BORDER, Units::Integer, "0").min(Num::Int(0)),
        Param::new("Barcode", LEVEL, Units::Text, "M").hint("One of L(7%), M(15%), Q(25%), H(30%)"),
        Param::new("Barcode", TYPE_NUMBER, Units::Integer, "0").min(Num::Int(0)).max(Num::Int(MAX_TYPE_NUMBER as i64)).hint("Set to 0 for autodetect (will use the smallest possible)"),
        Param::new("Barcode", CONTENTS, Units::Text, "Example"),
        Param::new("Barcode", "Negative", Units::Bool, "False"),
        Param::new("Barcode", "Use SilkS layer", Units::Bool, "False"),
        Param::new("Barcode", "Use Cu layer", Units::Bool, "True"),
        Param::new("Caption", "Enabled", Units::Bool, "True"),
        Param::new("Caption", "Height", Units::Mm, "1.0"),
        Param::new("Caption", "Width", Units::Mm, "1.0"),
        Param::new("Caption", "Thickness", Units::Mm, "0.15"),
    ]
}

fn value(params: &Params) -> String {
    params.text("Barcode", CONTENTS).to_string()
}

fn level_of(raw: &str) -> Option<i64> {
    match raw {
        "L" => Some(LEVEL_L),
        "M" => Some(LEVEL_M),
        "Q" => Some(LEVEL_Q),
        "H" => Some(LEVEL_H),
        _ => None,
    }
}

fn error_correct_level(params: &Params) -> Option<i64> {
    level_of(&params.text("Barcode", LEVEL).to_uppercase())
}

fn add_error(params: &mut Params, name: &str, message: String) {
    params.list.iter_mut().find(|param| param.page == "Barcode" && param.name == name).expect("a parameter of the wizard").errors.push(message);
}

fn check(params: &mut Params) {
    let level = error_correct_level(params);
    if level.is_none() {
        add_error(params, LEVEL, "\"Error Correction Level\" must be one of L(7%), M(15%), Q(25%), H(30%)".to_string());
    }
    let type_number = params.num("Barcode", TYPE_NUMBER) as usize;
    let max_type_number = if type_number == 0 { MAX_TYPE_NUMBER } else { type_number };
    let max_length = get_max_length(max_type_number, level.unwrap_or(LEVEL_M));
    let length = params.text("Barcode", CONTENTS).chars().count();
    if length > max_length {
        add_error(params, CONTENTS, format!("Content too long ({length} > {max_length}) for the provided parameters."));
    }
}

fn pixel_square_area(layer: PcbLayerId, size: f64, x: i64, y: i64) -> Shape {
    let mut rectangle = Shape::new(ShapeType::Rectangle);
    rectangle.base.stroke.width = 0;
    rectangle.base.fill = FillType::FilledShape;
    rectangle.set_layer(layer);
    let half = (size / 2.0).trunc() as i64;
    rectangle.base.start = V2::new((-half + x) as i32, (-half + y) as i32);
    rectangle.base.end = V2::new((half + x) as i32, (half + y) as i32);
    rectangle
}

fn draw_qr_pixel(draw: &mut Draw, params: &Params, x: i64, y: i64) {
    let pixel = params.num("Barcode", PIXEL_WIDTH);
    if params.truth("Barcode", "Use Cu layer") {
        let mut pad = new_pad();
        pad.padstack.set_size(V2::new(pixel as i32, pixel as i32), F_CU);
        pad.pos = V2::new(x as i32, y as i32);
        pad.padstack.copper_layer_mut(F_CU).shape.shape = PadShape::Rectangle;
        pad.set_attribute(PadAttrib::Smd);
        pad.number = String::new();
        pad.padstack.layer_set = Lset::of(&[F_CU]);
        draw.footprint.pads.push(pad);
    }
    if params.truth("Barcode", "Use SilkS layer") {
        draw.footprint.drawings.push(Drawing::Shape(pixel_square_area(F_SILKS, pixel, x, y)));
    }
}

fn set_text(draw: &mut Draw, id: FieldId, y: i64, height: i64, width: i64, thickness: i64) {
    let text = &mut draw.footprint.fields.iter_mut().find(|field| field.id == id).expect("mandatory fields exist").text;
    text.base.pos = V2::new(0, y as i32);
    text.base.size = V2::new(width as i32, height as i32);
    text.base.stroke_width = thickness as i32;
}

fn run(params: &Params, draw: &mut Draw) -> Result<(), String> {
    let contents = params.text("Barcode", CONTENTS);
    let level = error_correct_level(params).unwrap_or(LEVEL_M);
    let type_number = params.num("Barcode", TYPE_NUMBER) as usize;
    let x = params.num("Barcode", PIXEL_WIDTH);
    let negative = params.truth("Barcode", "Negative");
    let border = params.num("Barcode", BORDER) as i64;
    let text_height = params.num("Caption", "Height") as i64;
    let text_thickness = params.num("Caption", "Thickness") as i64;
    let text_width = params.num("Caption", "Width") as i64;

    let qr = if type_number == 0 {
        QrCode::minimum(contents, level)?
    } else {
        let mut qr = QrCode::new(type_number, level, contents);
        qr.make()?;
        qr
    };

    let size = qr.modules.len() + (border * 2) as usize;
    let mut array = vec![vec![false; size]; size];
    for (line, modules) in qr.modules.iter().enumerate() {
        for (column, module) in modules.iter().enumerate() {
            array[line + border as usize][column + border as usize] = module.unwrap_or(false);
        }
    }

    let half_number_of_elements = array.len() as f64 / 2.0;
    let area_width = array.len() as f64 * x + (border * 2) as f64;
    let first = -((half_number_of_elements * x).trunc() as i64) + (x / 2.0).trunc() as i64;
    let mut yposition = first;
    let area_height = array.len() as f64 * x + (border * 2) as f64;

    for line in &array {
        let mut xposition = first as f64;
        for &pixel in line {
            if negative != pixel {
                draw_qr_pixel(draw, params, xposition as i64, yposition);
            }
            xposition += x;
        }
        yposition += x as i64;
    }

    let text_position = (text_height as f64 + ((1.0 + half_number_of_elements) * x)).trunc() as i64;
    set_text(draw, FieldId::Value, -text_position, text_height, text_width, text_thickness);
    set_text(draw, FieldId::Reference, text_position, text_height, text_width, text_thickness);
    draw.footprint.fields.iter_mut().find(|field| field.id == FieldId::Value).expect("mandatory fields exist").text.layer = F_SILKS;

    draw.set_layer(F_CRTYD);
    draw.set_line_thickness(from_mm(0.05));
    let cr_margin = from_mm(0.1);
    draw.box_(0.0, 0.0, area_width + cr_margin * 2.0, area_height + cr_margin * 2.0);

    if params.truth("Barcode", "Use Cu layer") {
        draw.set_line_thickness(0.0);
        let sm_margin = from_mm(0.05);
        draw.footprint.drawings.push(Drawing::Shape(pixel_square_area(F_MASK, area_width + sm_margin * 2.0, 0, 0)));
    }
    Ok(())
}

fn build(params: &Params, draw: &mut Draw) {
    if let Err(error) = run(params, draw) {
        draw.error = Some(error);
    }
}
