// Port of KiCad 10.0.8 pcbnew/python/plugins/circular_pad_array_wizard.py.

use crate::pcb::layer::{F_CRTYD, F_FAB, F_SILKS};
use crate::pcb::padstack::PadShape;

use super::draw::Draw;
use super::pads::{PadArray, th_pad};
use super::{Num, Param, Params, TEXT_SIZE, TEXT_THICKNESS, Units, WizardDef, from_mm, to_mm};

pub(super) const CIRCULAR: WizardDef = WizardDef {
    name: "Circular Pad Array",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "Circular array of pads",
    parameters,
    check,
    value,
    build,
};

fn parameters() -> Vec<Param> {
    vec![
        Param::new("Pads", "count", Units::Integer, "6").min(Num::Int(1)).designator("n"),
        Param::new("Pads", "center diameter", Units::Mm, "5").min(Num::Int(0)).designator("r").hint("Center distance between pads"),
        Param::new("Pads", "diameter", Units::Mm, "1.5"),
        Param::new("Pads", "drill", Units::Mm, "0.8"),
        Param::new("Pads", "angle", Units::Degrees, "0").designator("a"),
        Param::new("Pads", "rectangle", Units::Bool, "False"),
        Param::new("Pads", "pad 1 rectangle", Units::Bool, "False"),
        Param::new("Pad rotation", "pad rotation", Units::Bool, "False").designator("r"),
        Param::new("Pad rotation", "pad angle offset", Units::Degrees, "0").designator("o"),
        Param::new("Numbering", "initial", Units::Integer, "1").min(Num::Int(1)),
        Param::new("Numbering", "clockwise", Units::Bool, "True"),
        Param::new("Outline", "diameter", Units::Mm, "7").designator("D"),
        Param::new("Outline", "margin", Units::Mm, "0.25").min(Num::Float(0.2)),
    ]
}

fn check(params: &mut Params) {
    let pad_dia = to_mm(params.num("Pads", "diameter"));
    let centres = to_mm(params.num("Pads", "center diameter"));
    let n_pads = params.num("Pads", "count");
    params.check_param("Pads", "diameter", None, Some(Num::Float(centres * std::f64::consts::PI / n_pads)), None, Some("Pads overlap"));
    let d_min = pad_dia + centres;
    params.check_param("Outline", "diameter", Some(Num::Float(d_min)), None, None, Some("Outline diameter is too small"));
}

fn value(params: &Params) -> String {
    format!("CPA_{}", params.num("Pads", "count") as i64)
}

fn build(params: &Params, draw: &mut Draw) {
    let diameter = params.num("Pads", "diameter");
    let drill = params.num("Pads", "drill");
    let pad_shape = if params.truth("Pads", "rectangle") { PadShape::Rectangle } else { PadShape::Oval };
    let pad = th_pad(diameter, diameter, drill, pad_shape, 0.0);

    let mut array = PadArray::new(pad);
    if params.truth("Pads", "pad 1 rectangle") {
        array.set_first_pad_type(th_pad(diameter, diameter, drill, PadShape::Rectangle, 0.0));
    }
    array.set_first_pad_in_array(params.num("Numbering", "initial") as i64);
    array.circle(
        draw,
        params.num("Pads", "count") as i64,
        params.num("Pads", "center diameter") / 2.0,
        params.num("Pads", "angle"),
        params.truth("Numbering", "clockwise"),
        params.truth("Pad rotation", "pad rotation"),
        params.num("Pad rotation", "pad angle offset"),
    );

    let margin = params.num("Outline", "margin");
    let mut body_radius = params.num("Outline", "diameter") / 2.0;
    draw.set_layer(F_FAB);
    draw.set_line_thickness(from_mm(0.1));
    draw.circle(0.0, 0.0, body_radius, false);

    body_radius += from_mm(0.12);
    draw.set_line_thickness(from_mm(0.12));
    draw.set_layer(F_SILKS);
    draw.circle(0.0, 0.0, body_radius, false);

    draw.set_layer(F_CRTYD);
    draw.set_line_thickness(from_mm(0.05));
    draw.circle(0.0, 0.0, body_radius + margin, false);

    let text_size = TEXT_SIZE;
    let thickness = TEXT_THICKNESS;
    let textposy = body_radius + draw.line_thickness() / 2.0 + TEXT_SIZE / 2.0 + thickness + margin;
    draw.value(0.0, textposy, text_size, 0.0);
    draw.reference(0.0, -textposy, text_size, 0.0);
    draw.add_text("${REFERENCE}", F_FAB, text_size);
}
