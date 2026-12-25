// Port of KiCad 10.0.8 pcbnew/python/plugins/qfn_wizard.py.

use crate::pcb::layer::{B_MASK, F_CRTYD, F_CU, F_FAB, F_MASK, F_SILKS, Lset};
use crate::pcb::pad::PadProp;
use crate::pcb::padstack::PadShape;

use super::draw::{Draw, Flip};
use super::pads::{PadArray, aperture_pad, smd_pad, th_round_pad};
use super::{Num, Param, Params, TEXT_SIZE, Units, WizardDef, from_mm, put_on_grid_mm, set_attributes, to_mm};

pub(super) const QFN: WizardDef = WizardDef {
    name: "QFN",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "Quad Flat No-lead (QFN) footprint wizard",
    parameters,
    check: |_| {},
    value,
    build,
};

fn parameters() -> Vec<Param> {
    vec![
        Param::new("Pads", "nx", Units::Integer, "25"),
        Param::new("Pads", "ny", Units::Integer, "25").min(Num::Int(1)),
        Param::new("Pads", "pitch", Units::Mm, "0.4").designator("e"),
        Param::new("Pads", "width", Units::Mm, "0.2").designator("X1"),
        Param::new("Pads", "length", Units::Mm, "0.75").designator("Y1"),
        Param::new("Pads", "offset", Units::Mm, "0.0"),
        Param::new("Pads", "oval", Units::Bool, "True"),
        Param::new("EPad", "epad", Units::Bool, "True"),
        Param::new("EPad", "width", Units::Mm, "10").designator("E2"),
        Param::new("EPad", "length", Units::Mm, "10").designator("D2"),
        Param::new("EPad", "thermal vias", Units::Bool, "False"),
        Param::new("EPad", "thermal vias drill", Units::Mm, "0.6").min(Num::Float(0.1)),
        Param::new("EPad", "x divisions", Units::Integer, "4").min(Num::Int(1)),
        Param::new("EPad", "y divisions", Units::Integer, "4").min(Num::Int(1)),
        Param::new("EPad", "paste margin", Units::Mm, "0.75"),
        Param::new("Package", "width", Units::Mm, "14").designator("E"),
        Param::new("Package", "height", Units::Mm, "14").designator("D"),
        Param::new("Package", "margin", Units::Mm, "0.25"),
    ]
}

fn value(params: &Params) -> String {
    let g = |value: f64| crate::pcb::units::format_g(value, 6);
    format!(
        "QFN-{}_{}{}x{}_Pitch{}mm",
        (params.num("Pads", "nx") as i64 + params.num("Pads", "ny") as i64) * 2,
        if params.truth("EPad", "epad") { "EP_" } else { "" },
        g(to_mm(params.num("Package", "width"))),
        g(to_mm(params.num("Package", "height"))),
        g(to_mm(params.num("Pads", "pitch")))
    )
}

fn build(params: &Params, draw: &mut Draw) {
    let pad_pitch = params.num("Pads", "pitch");
    let pad_length = params.num("Pads", "length");
    let pad_offset = params.num("Pads", "offset");
    let pad_width = params.num("Pads", "width");
    let mut v_pitch = params.num("Package", "height");
    let mut h_pitch = params.num("Package", "width");
    let v_pads_per_row = params.num("Pads", "ny") as i64;
    let h_pads_per_row = params.num("Pads", "nx") as i64;
    let v_row_len = (v_pads_per_row - 1) as f64 * pad_pitch;
    let h_row_len = (h_pads_per_row - 1) as f64 * pad_pitch;
    let pad_shape = if params.truth("Pads", "oval") { PadShape::Oval } else { PadShape::Rectangle };

    let h_pad = smd_pad(pad_length, pad_width, pad_shape, 90.0);
    let v_pad = smd_pad(pad_length, pad_width, pad_shape, 0.0);

    h_pitch = (h_pitch / 2.0 - pad_length + pad_offset + pad_length / 2.0).trunc();
    v_pitch = (v_pitch / 2.0 - pad_length + pad_offset + pad_length / 2.0).trunc();

    let mut array = PadArray::new(h_pad.clone());
    array.set_first_pad_in_array(1);
    array.line(draw, v_pads_per_row, pad_pitch, true, (-h_pitch, 0.0));
    let mut array = PadArray::new(v_pad.clone());
    array.set_first_pad_in_array(v_pads_per_row + 1);
    array.line(draw, h_pads_per_row, pad_pitch, false, (0.0, v_pitch));
    let mut array = PadArray::new(h_pad);
    array.set_first_pad_in_array(v_pads_per_row + h_pads_per_row + 1);
    array.line(draw, v_pads_per_row, -pad_pitch, true, (h_pitch, 0.0));
    let mut array = PadArray::new(v_pad);
    array.set_first_pad_in_array(2 * v_pads_per_row + h_pads_per_row + 1);
    array.line(draw, h_pads_per_row, -pad_pitch, false, (0.0, -v_pitch));

    let lim_x = params.num("Package", "width") / 2.0;
    let lim_y = params.num("Package", "height") / 2.0;

    let epad_width = params.num("EPad", "width");
    let epad_length = params.num("EPad", "length");
    let aper_pad_ny = params.num("EPad", "x divisions") as i64;
    let aper_pad_nx = params.num("EPad", "y divisions") as i64;
    let epad_via_drill = params.num("EPad", "thermal vias drill");

    if params.truth("EPad", "epad") {
        let epad_num = (params.num("Pads", "nx") as i64 + params.num("Pads", "ny") as i64) * 2 + 1;
        let aper_pad_w = epad_length / aper_pad_nx as f64;
        let aper_pad_l = epad_width / aper_pad_ny as f64;
        let mut paste_margin = params.num("EPad", "paste margin");
        if paste_margin >= aper_pad_w {
            paste_margin = aper_pad_w - 1.0;
        }
        if paste_margin >= aper_pad_l {
            paste_margin = aper_pad_l - 1.0;
        }

        let aperture = aperture_pad(aper_pad_w - paste_margin, aper_pad_l - paste_margin, PadShape::Rectangle, 0.0);
        let mut epad = smd_pad(epad_length, epad_width, PadShape::Rectangle, 0.0);
        epad.padstack.layer_set = Lset::of(&[F_MASK, F_CU]);
        epad.pos = crate::geom::V2::new(0, 0);
        epad.number = epad_num.to_string();
        draw.footprint.pads.push(epad);

        let array = PadArray::new(aperture);
        array.epad_grid(draw, aper_pad_ny, aper_pad_nx, aper_pad_l, aper_pad_w, (0.0, 0.0));

        if params.truth("EPad", "thermal vias") {
            let via_diam = aper_pad_w.min(aper_pad_l) / 2.0;
            let via_drill = (via_diam / 2.0).min(epad_via_drill);
            let mut via = th_round_pad(via_diam, via_drill);
            via.property = PadProp::Heatsink;
            via.padstack.layer_set = Lset::all_cu().or(Lset::of(&[B_MASK, F_MASK]));
            let mut via_array = PadArray::new(via);
            via_array.set_first_pad_in_array(epad_num);
            via_array.epad_grid(draw, aper_pad_ny - 1, aper_pad_nx - 1, aper_pad_l, aper_pad_w, (0.0, 0.0));
        }
    }

    let bevel = from_mm(1.0).min(params.num("Package", "width") / 2.0).min(params.num("Package", "height") / 2.0);
    draw.set_layer(F_FAB);
    let w = params.num("Package", "width");
    let h = params.num("Package", "height");
    draw.box_with_diagonal_at_corner(0.0, 0.0, w, h, bevel, Flip::None);

    draw.set_layer(F_SILKS);
    let offset = draw.line_thickness();
    let h_clip = h_row_len / 2.0 + params.num("Pads", "pitch");
    let v_clip = v_row_len / 2.0 + params.num("Pads", "pitch");
    draw.set_line_thickness(from_mm(0.12));
    if h_pads_per_row > 0 {
        draw.polyline(&[[h_clip, -h / 2.0 - offset], [w / 2.0 + offset, -h / 2.0 - offset], [w / 2.0 + offset, -v_clip]], None, None);
        draw.polyline(&[[h_clip, h / 2.0 + offset], [w / 2.0 + offset, h / 2.0 + offset], [w / 2.0 + offset, v_clip]], None, None);
        draw.polyline(&[[-h_clip, h / 2.0 + offset], [-w / 2.0 - offset, h / 2.0 + offset], [-w / 2.0 - offset, v_clip]], None, None);
        draw.line(-h_clip, -h / 2.0 - offset, -w / 2.0 - pad_length / 2.0, -h / 2.0 - offset);
    } else {
        draw.polyline(
            &[[-w / 2.0 - offset, v_clip], [-w / 2.0 - offset, h / 2.0 + offset], [w / 2.0 + offset, h / 2.0 + offset], [w / 2.0 + offset, v_clip]],
            None,
            None,
        );
        draw.polyline(&[[-h / 2.0 - offset, -h / 2.0 - offset], [w / 2.0 + offset, -h / 2.0 - offset], [w / 2.0 + offset, -v_clip]], None, None);
    }
    draw.set_line_thickness(offset);

    let cmargin = params.num("Package", "margin");
    draw.set_layer(F_CRTYD);
    let sizex = put_on_grid_mm((lim_x + cmargin) * 2.0 + pad_length, 0.1);
    let sizey = put_on_grid_mm((lim_y + cmargin) * 2.0 + pad_length, 0.1);
    let thick = draw.line_thickness();
    draw.set_line_thickness(from_mm(0.05));
    draw.box_(0.0, 0.0, sizex, sizey);
    draw.set_line_thickness(from_mm(thick));

    let text_size = TEXT_SIZE;
    let text_offset = sizey / 2.0 + text_size;
    draw.value(0.0, text_offset, text_size, 0.0);
    draw.reference(0.0, -text_offset, text_size, 0.0);
    draw.add_text("${REFERENCE}", F_FAB, text_size);
    set_attributes(draw, true);
}
