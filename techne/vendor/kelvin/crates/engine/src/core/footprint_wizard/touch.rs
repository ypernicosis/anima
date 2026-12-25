// Port of KiCad 10.0.8 pcbnew/python/plugins/mutualcap_button_wizard.py and touch_slider_wizard.py.

use crate::geom::V2;
use crate::pcb::layer::{F_CRTYD, F_CU, F_FAB, F_MASK, F_SILKS, Lset};
use crate::pcb::pad::{Pad, PadAttrib};
use crate::pcb::padstack::PadShape;

use super::draw::Draw;
use super::pads::{new_pad, smd_rect_pad_on};
use super::{Num, Param, Params, TEXT_SIZE, Units, WizardDef, from_mm, set_attributes, to_mm};

pub(super) const MUTUALCAP: WizardDef = WizardDef {
    name: "Mutualcap Touch Button",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "Wizard for Mutual Capacitance Touch Buttons.",
    parameters: mutualcap_parameters,
    check: |_| {},
    value: mutualcap_value,
    build: mutualcap_build,
};

pub(super) const SLIDER: WizardDef = WizardDef {
    name: "Touch Slider",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "Capacitive Touch Slider wizard",
    parameters: slider_parameters,
    check: |_| {},
    value: slider_value,
    build: slider_build,
};

fn mutualcap_parameters() -> Vec<Param> {
    vec![
        Param::new("Pads", "Width", Units::Mm, "12"),
        Param::new("Pads", "Height", Units::Mm, "12"),
        Param::new("Pads", "Outer electrode width", Units::Mm, "1"),
        Param::new("Pads", "Inner electrode width", Units::Mm, "0.1"),
        Param::new("Pads", "Draw line around button", Units::Bool, "True"),
    ]
}

fn mutualcap_value(params: &Params) -> String {
    let g = |value: f64| crate::pcb::units::format_g(value, 6);
    format!("TouchButton-{}x{}mm", g(to_mm(params.num("Pads", "Width"))), g(to_mm(params.num("Pads", "Height"))))
}

fn size(x: f64, y: f64) -> V2 {
    V2::new(x as i32, y as i32)
}

fn mutualcap_build(params: &Params, draw: &mut Draw) {
    let w = params.num("Pads", "Width");
    let h = params.num("Pads", "Height");
    let oew = params.num("Pads", "Outer electrode width");
    let iew = params.num("Pads", "Inner electrode width");
    let draw_box = params.truth("Pads", "Draw line around button");

    let o_finger_count = ((w - 3.0 * oew - iew) / (1.5 * oew + iew)).trunc();
    let o_border_width = (w - oew - iew - o_finger_count * (1.5 * oew + iew)) / 2.0;
    let clearance = oew / 2.0;
    let layers = Lset::of(&[F_CU]);

    draw.footprint.layer = F_CU;
    let add = |draw: &mut Draw, pad_size: V2, x: f64, y: f64, name: &str| {
        draw.footprint.pads.push(smd_rect_pad_on(pad_size, size(x, y), name, layers));
    };

    let size_pad = size(w, oew);
    add(draw, size_pad, 0.0, ((-h / 2.0) + oew / 2.0).trunc(), "1");
    add(draw, size_pad, 0.0, ((h / 2.0) - oew / 2.0).trunc(), "1");
    let size_pad = size(o_border_width.trunc(), (h - 2.0 * oew).trunc());
    add(draw, size_pad, ((-w / 2.0) + o_border_width / 2.0).trunc(), 0.0, "1");
    add(draw, size_pad, ((w / 2.0) - o_border_width / 2.0).trunc(), 0.0, "1");

    let mut x_pos = -w / 2.0 + o_border_width + clearance + iew;
    let o_finger_size = size((oew / 2.0).trunc(), (h - oew - iew - 2.0 * clearance - oew).trunc());
    let i_finger_size = size(iew.trunc(), (h - 2.0 * oew - 2.0 * clearance).trunc());
    add(draw, size((w - 2.0 * o_border_width - 2.0 * clearance).trunc(), iew.trunc()), 0.0, (h / 2.0 - oew - clearance - iew / 2.0).trunc(), "2");
    for _ in 0..o_finger_count as i64 {
        add(draw, i_finger_size, (x_pos - iew / 2.0).trunc(), 0.0, "2");
        add(draw, o_finger_size, (x_pos + oew * 0.75).trunc(), (-w / h - oew - iew / 2.0 + oew / 2.0).trunc(), "1");
        x_pos += oew * 1.5 + iew;
    }
    add(draw, i_finger_size, (x_pos - iew / 2.0).trunc(), 0.0, "2");

    let text_size = TEXT_SIZE;
    draw.value(0.0, h / 2.0 + text_size, text_size, 0.0);
    draw.reference(0.0, -h / 2.0 - text_size, text_size, 0.0);
    draw.add_text("${REFERENCE}", F_FAB, text_size);

    if draw_box {
        draw.set_layer(F_SILKS);
        draw.set_line_thickness(from_mm(0.12));
        draw.box_(0.0, 0.0, w, h);
    }
    draw.set_layer(F_CRTYD);
    draw.set_line_thickness(from_mm(0.05));
    let margin = from_mm(0.25);
    draw.box_(0.0, 0.0, w + margin * 2.0, h + margin * 2.0);
}

fn slider_parameters() -> Vec<Param> {
    vec![
        Param::new("Pads", "steps", Units::Integer, "4").min(Num::Int(2)),
        Param::new("Pads", "bands", Units::Integer, "2").min(Num::Int(1)),
        Param::new("Pads", "width", Units::Mm, "10"),
        Param::new("Pads", "length", Units::Mm, "50"),
        Param::new("Pads", "clearance", Units::Mm, "1"),
    ]
}

fn slider_value(params: &Params) -> String {
    let g = |value: f64| crate::pcb::units::format_g(value, 6);
    format!("TouchSlider-{}_{}x{}mm", params.num("Pads", "steps") as i64, g(to_mm(params.num("Pads", "length"))), g(to_mm(params.num("Pads", "width"))))
}

fn conn_smd_mask() -> Lset {
    Lset::of(&[F_CU, F_MASK])
}

fn triangle_pad(pad_size: V2, pos: V2, name: &str, up_down: i32, left_right: i32) -> Pad {
    let mut pad = new_pad();
    pad.padstack.set_size(pad_size, F_CU);
    pad.padstack.copper_layer_mut(F_CU).shape.shape = PadShape::Trapezoid;
    pad.set_attribute(PadAttrib::Smd);
    pad.padstack.layer_set = conn_smd_mask();
    pad.pos = pos;
    pad.number = name.to_string();
    pad.padstack.copper_layer_mut(F_CU).shape.trapezoid_delta_size = V2::new(left_right * pad_size.y, up_down * pad_size.x);
    pad
}

fn rect_pad(pad_size: V2, pos: V2, name: &str) -> Pad {
    smd_rect_pad_on(pad_size, pos, name, conn_smd_mask())
}

fn half(value: i32) -> f64 {
    f64::from(value) / 2.0
}

fn add_start_pad(draw: &mut Draw, position: V2, touch_width: f64, step_length: f64, clearance: f64, name: &str) {
    let step_length = step_length - clearance;
    let size_pad = size((step_length / 2.0 + step_length / 3.0).trunc(), touch_width.trunc());
    draw.footprint.pads.push(rect_pad(size_pad, position - V2::new((step_length / 6.0).trunc() as i32, 0), name));
    let size_pad = size((step_length / 2.0).trunc(), touch_width.trunc());
    let triangle = V2::new(size_pad.x, half(size_pad.y).trunc() as i32);
    draw.footprint.pads.push(triangle_pad(triangle, position + V2::new(half(size_pad.x).trunc() as i32, (f64::from(size_pad.y) / 4.0).trunc() as i32), name, 1, 0));
    draw.footprint.pads.push(triangle_pad(triangle, position + V2::new(half(size_pad.x).trunc() as i32, (-f64::from(size_pad.y) / 4.0).trunc() as i32), name, -1, 0));
}

fn add_middle_pad(draw: &mut Draw, position: V2, touch_width: f64, step_length: f64, clearance: f64, name: &str) {
    let step_length = step_length - clearance;
    let size_pad = size((step_length / 2.0).trunc(), touch_width.trunc());
    draw.footprint.pads.push(rect_pad(size_pad, position, name));
    let triangle = V2::new(size_pad.x, half(size_pad.y).trunc() as i32);
    draw.footprint.pads.push(triangle_pad(triangle, position + V2::new(half(size_pad.x).trunc() as i32, (f64::from(size_pad.y) / 4.0).trunc() as i32), name, 1, 0));
    draw.footprint.pads.push(triangle_pad(triangle, position + V2::new(half(size_pad.x).trunc() as i32, (-f64::from(size_pad.y) / 4.0).trunc() as i32), name, -1, 0));
    draw.footprint.pads.push(triangle_pad(triangle, position + V2::new(-size_pad.x, 0), name, 0, -1));
}

fn add_final_pad(draw: &mut Draw, position: V2, touch_width: f64, step_length: f64, clearance: f64, name: &str) {
    let step_length = step_length - clearance;
    let size_pad = size((step_length / 2.0).trunc(), touch_width.trunc());
    draw.footprint.pads.push(rect_pad(
        V2::new((f64::from(size_pad.x) + step_length / 3.0).trunc() as i32, size_pad.y),
        position + V2::new((step_length / 6.0).trunc() as i32, 0),
        name,
    ));
    let triangle = V2::new(size_pad.x, half(size_pad.y).trunc() as i32);
    draw.footprint.pads.push(triangle_pad(triangle, position + V2::new(-size_pad.x, 0), name, 0, -1));
}

fn add_strip(draw: &mut Draw, mut pos: V2, steps: i64, touch_width: f64, step_length: f64, touch_clearance: f64) {
    add_start_pad(draw, pos, touch_width, step_length, touch_clearance, "1");
    for n in 2..steps {
        pos = pos + V2::new(step_length.trunc() as i32, 0);
        add_middle_pad(draw, pos, touch_width, step_length, touch_clearance, &n.to_string());
    }
    pos = pos + V2::new(step_length.trunc() as i32, 0);
    add_final_pad(draw, pos, touch_width, step_length, touch_clearance, &steps.to_string());
}

fn slider_build(params: &Params, draw: &mut Draw) {
    let steps = params.num("Pads", "steps") as i64;
    let bands = params.num("Pads", "bands") as i64;
    let touch_width = params.num("Pads", "width");
    let touch_length = params.num("Pads", "length");
    let touch_clearance = params.num("Pads", "clearance");
    let step_length = touch_length / steps as f64;

    let t_size = TEXT_SIZE;
    let w_text = draw.line_thickness();
    let mut ypos = touch_width / 2.0 + t_size / 2.0 + w_text;
    draw.value(0.0, -ypos, t_size, 0.0);
    ypos += t_size + w_text * 2.0;
    draw.reference(0.0, -ypos, t_size, 0.0);

    set_attributes(draw, true);

    let band_width = touch_width / bands as f64;
    let xpos = -0.5 * (steps - 1) as f64 * step_length;
    let ypos = -0.5 * (bands - 1) as f64 * band_width;
    let mut pos = V2::new(xpos.trunc() as i32, ypos.trunc() as i32);
    for _ in 0..bands {
        add_strip(draw, pos, steps, band_width, step_length, touch_clearance);
        pos = pos + V2::new(0, band_width.trunc() as i32);
    }
}
