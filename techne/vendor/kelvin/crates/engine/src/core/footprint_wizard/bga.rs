// Port of KiCad 10.0.8 pcbnew/python/plugins/bga_wizard.py.

use crate::pcb::layer::{F_CRTYD, F_FAB, F_SILKS};

use super::draw::{Draw, Flip};
use super::pads::{PadArray, alpha_name_from_number, smt_round_pad};
use super::params::python_float;
use super::{Num, Param, Params, Units, WizardDef, from_mm, put_on_grid_mm, set_attributes, to_mm, TEXT_SIZE};

pub(super) const BGA: WizardDef = WizardDef {
    name: "BGA",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "Ball Grid Array Footprint Wizard",
    parameters,
    check,
    value,
    build,
};

fn parameters() -> Vec<Param> {
    vec![
        Param::new("Pads", "pitch", Units::Mm, "1").designator("p"),
        Param::new("Pads", "size", Units::Mm, "0.5"),
        Param::new("Pads", "columns", Units::Integer, "5").designator("nx"),
        Param::new("Pads", "rows", Units::Integer, "5").designator("ny"),
        Param::new("Package", "width", Units::Mm, "6").designator("X"),
        Param::new("Package", "length", Units::Mm, "6").designator("Y"),
        Param::new("Package", "margin", Units::Mm, "0.25").min(Num::Float(0.2)).hint("Courtyard margin"),
    ]
}

fn check(params: &mut Params) {
    let width = to_mm(params.num("Pads", "pitch") * params.num("Pads", "columns"));
    let length = to_mm(params.num("Pads", "pitch") * params.num("Pads", "rows"));
    params.check_param("Package", "width", Some(Num::Float(width)), None, None, Some(&format!("Package width is too small (< {}mm)", python_float(width))));
    params.check_param("Package", "length", Some(Num::Float(length)), None, None, Some(&format!("Package length is too small (< {}mm)", python_float(length))));
}

fn value(params: &Params) -> String {
    let pins = params.num("Pads", "rows") as i64 * params.num("Pads", "columns") as i64;
    format!(
        "BGA-{pins}_{}x{}_{}x{}mm",
        params.num("Pads", "columns") as i64,
        params.num("Pads", "rows") as i64,
        python_float(to_mm(params.num("Package", "width"))),
        python_float(to_mm(params.num("Package", "length")))
    )
}

fn build(params: &Params, draw: &mut Draw) {
    let rows = params.num("Pads", "rows") as i64;
    let cols = params.num("Pads", "columns") as i64;
    let pad_pitch = params.num("Pads", "pitch");

    let array = PadArray::new(smt_round_pad(params.num("Pads", "size")));
    array.grid(draw, cols, rows, pad_pitch, pad_pitch, (0.0, 0.0), &|_, x, y| {
        format!("{}{}", alpha_name_from_number(y + 1, 1, "ABCDEFGHJKLMNPRTUVWY"), x + 1)
    });

    draw.set_layer(F_FAB);
    let ssx = params.num("Package", "width") / 2.0;
    let ssy = params.num("Package", "length") / 2.0;
    let mut bevel = if to_mm(ssx) < 1.0 { ssx } else { from_mm(1.0) };
    draw.set_line_thickness(from_mm(0.1));
    draw.box_with_diagonal_at_corner(0.0, 0.0, ssx * 2.0, ssy * 2.0, bevel, Flip::None);

    draw.set_layer(F_SILKS);
    draw.set_line_thickness(from_mm(0.12));
    let offset = draw.line_thickness();
    let len_x = 0.5 * ssx;
    let len_y = 0.5 * ssy;
    let edge = [[ssx + offset - len_x, -ssy - offset], [ssx + offset, -ssy - offset], [ssx + offset, -ssy - offset + len_y]];
    draw.polyline(&edge, None, None);
    draw.polyline(&edge, None, Some(0.0));
    draw.polyline(&edge, Some(0.0), Some(0.0));

    bevel += offset;
    let mut pin1 = vec![
        [-ssx - offset + len_x, -ssy - offset],
        [-ssx - offset + bevel, -ssy - offset],
        [-ssx - offset, -ssy - offset + bevel],
        [-ssx - offset, -ssy - offset + len_y],
    ];
    if bevel > len_x {
        pin1.remove(0);
    }
    if bevel > len_y {
        pin1.pop();
    }
    draw.polyline(&pin1, None, None);
    draw.circle(-ssx, -ssy, from_mm(0.2), true);

    let cmargin = params.num("Package", "margin");
    draw.set_layer(F_CRTYD);
    let sizex = put_on_grid_mm((ssx + cmargin) * 2.0, 0.1);
    let sizey = put_on_grid_mm((ssy + cmargin) * 2.0, 0.1);
    draw.set_line_thickness(from_mm(0.05));
    draw.box_(0.0, 0.0, sizex, sizey);
    draw.set_line_thickness(from_mm(cmargin));

    let text_size = TEXT_SIZE;
    let ypos = ssy + text_size;
    draw.value(0.0, ypos, text_size, 0.0);
    draw.reference(0.0, -ypos, text_size, 0.0);
    draw.add_text("${REFERENCE}", F_FAB, text_size);
    set_attributes(draw, true);
}
