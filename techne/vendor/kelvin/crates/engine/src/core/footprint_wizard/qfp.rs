// Port of KiCad 10.0.8 pcbnew/python/plugins/qfp_wizard.py.

use crate::pcb::layer::{F_CRTYD, F_FAB, F_SILKS};
use crate::pcb::padstack::PadShape;

use super::draw::{Draw, Flip};
use super::pads::{PadArray, smd_pad};
use super::{Num, Param, Params, TEXT_SIZE, Units, WizardDef, from_mm, put_on_grid_mm, set_attributes, to_mm};

pub(super) const QFP: WizardDef = WizardDef {
    name: "QFP",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "Quad Flat Package (QFP) footprint wizard",
    parameters,
    check: |_| {},
    value,
    build,
};

fn parameters() -> Vec<Param> {
    vec![
        Param::new("Pads", "n", Units::Integer, "100").multiple(4).min(Num::Int(4)),
        Param::new("Pads", "pitch", Units::Mm, "0.5").designator("e"),
        Param::new("Pads", "width", Units::Mm, "0.25").designator("X1"),
        Param::new("Pads", "length", Units::Mm, "1.5").designator("Y1"),
        Param::new("Pads", "horizontal spacing", Units::Mm, "15").designator("C1"),
        Param::new("Pads", "vertical spacing", Units::Mm, "15").designator("C2"),
        Param::new("Pads", "oval", Units::Bool, "True"),
        Param::new("Package", "width", Units::Mm, "14").designator("D1"),
        Param::new("Package", "height", Units::Mm, "14").designator("E1"),
        Param::new("Package", "courtyard margin", Units::Mm, "0.25").min(Num::Float(0.2)),
    ]
}

fn value(params: &Params) -> String {
    let g = |value: f64| crate::pcb::units::format_g(value, 6);
    format!(
        "QFP-{}_{}x{}_Pitch{}mm",
        params.num("Pads", "n") as i64,
        g(to_mm(params.num("Package", "width"))),
        g(to_mm(params.num("Package", "height"))),
        g(to_mm(params.num("Pads", "pitch")))
    )
}

fn build(params: &Params, draw: &mut Draw) {
    let pad_pitch = params.num("Pads", "pitch");
    let pad_length = params.num("Pads", "length");
    let pad_width = params.num("Pads", "width");
    let v_pitch = params.num("Pads", "vertical spacing");
    let h_pitch = params.num("Pads", "horizontal spacing");
    let pads_per_row = (params.num("Pads", "n") / 4.0).floor() as i64;
    let row_len = (pads_per_row - 1) as f64 * pad_pitch;
    let pad_shape = if params.truth("Pads", "oval") { PadShape::Oval } else { PadShape::Rectangle };

    let h_pad = smd_pad(pad_length, pad_width, pad_shape, 90.0);
    let v_pad = smd_pad(pad_length, pad_width, pad_shape, 0.0);

    let mut array = PadArray::new(h_pad.clone());
    array.set_first_pad_in_array(1);
    array.line(draw, pads_per_row, pad_pitch, true, ((-h_pitch / 2.0).trunc(), 0.0));
    let mut array = PadArray::new(v_pad.clone());
    array.set_first_pad_in_array(pads_per_row + 1);
    array.line(draw, pads_per_row, pad_pitch, false, (0.0, (v_pitch / 2.0).trunc()));
    let mut array = PadArray::new(h_pad);
    array.set_first_pad_in_array(2 * pads_per_row + 1);
    array.line(draw, pads_per_row, -pad_pitch, true, ((h_pitch / 2.0).trunc(), 0.0));
    let mut array = PadArray::new(v_pad);
    array.set_first_pad_in_array(3 * pads_per_row + 1);
    array.line(draw, pads_per_row, -pad_pitch, false, (0.0, (-v_pitch / 2.0).trunc()));

    let offset = from_mm(0.15);
    let x = params.num("Package", "width") / 2.0 + offset;
    let y = params.num("Package", "height") / 2.0 + offset;
    let inner = (row_len / 2.0) + pad_pitch;

    draw.set_layer(F_FAB);
    let thick = draw.line_thickness();
    let w = params.num("Package", "width");
    let h = params.num("Package", "height");
    let bevel = from_mm(1.0).min(w / 2.0).min(h / 2.0);
    let right_edge = (h_pitch + pad_length) / 2.0;
    let left_edge = -right_edge;
    let bottom_edge = (v_pitch + pad_length) / 2.0;

    draw.set_line_thickness(from_mm(0.1));
    draw.box_with_diagonal_at_corner(0.0, 0.0, w, h, bevel, Flip::None);

    draw.set_layer(F_SILKS);
    draw.set_line_thickness(from_mm(0.12));
    draw.polyline(&[[-inner, -y], [-x, -y], [-x, -inner], [left_edge, -inner]], None, None);
    draw.polyline(&[[inner, -y], [x, -y], [x, -inner]], None, None);
    draw.polyline(&[[-inner, y], [-x, y], [-x, inner]], None, None);
    draw.polyline(&[[inner, y], [x, y], [x, inner]], None, None);

    let cmargin = params.num("Package", "courtyard margin");
    draw.set_layer(F_CRTYD);
    let sizex = put_on_grid_mm((right_edge + cmargin) * 2.0, 0.1);
    let sizey = put_on_grid_mm((bottom_edge + cmargin) * 2.0, 0.1);
    draw.set_line_thickness(from_mm(0.05));
    draw.box_(0.0, 0.0, sizex, sizey);
    draw.set_line_thickness(from_mm(thick));

    let text_size = TEXT_SIZE;
    let text_offset = v_pitch / 2.0 + text_size + pad_length / 2.0;
    draw.value(0.0, text_offset, text_size, 0.0);
    draw.reference(0.0, -text_offset, text_size, 0.0);
    draw.add_text("${REFERENCE}", F_FAB, text_size);
    set_attributes(draw, true);
}
