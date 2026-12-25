// Port of KiCad 10.0.8 pcbnew/python/plugins/zip_wizard.py (RowedFootprint, ZIPWizard, ZOICWizard).

use crate::pcb::layer::{F_CRTYD, F_FAB};
use crate::pcb::pad::Pad;
use crate::pcb::padstack::PadShape;

use super::draw::{Draw, Flip};
use super::pads::{PadArray, smd_pad, th_pad};
use super::{Num, Param, Params, TEXT_SIZE, Units, WizardDef, from_mm, put_on_grid_mm, set_attributes};

pub(super) const ZIP: WizardDef = WizardDef {
    name: "ZIP",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "N lines Zip Package Footprint Wizard",
    parameters: zip_parameters,
    check: |_| {},
    value: zip_value,
    build: |params, draw| build(params, draw, true),
};

pub(super) const ZOIC: WizardDef = WizardDef {
    name: "ZOIC",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "ZOIC, etc, Footprint Wizard",
    parameters: zoic_parameters,
    check: |_| {},
    value: zoic_value,
    build: |params, draw| build(params, draw, false),
};

fn common_parameters() -> Vec<Param> {
    vec![
        Param::new("Pads", "pad count", Units::Integer, "24"),
        Param::new("Pads", "line count", Units::Integer, "2"),
        Param::new("Body", "silkscreen inside", Units::Bool, "False"),
        Param::new("Body", "courtyard margin", Units::Mm, "0.5").min(Num::Float(0.2)),
    ]
}

fn zip_parameters() -> Vec<Param> {
    let mut list = common_parameters();
    list.extend([
        Param::new("Pads", "pitch", Units::Mm, "1.27"),
        Param::new("Pads", "pad width", Units::Mm, "1.2"),
        Param::new("Pads", "pad height", Units::Mm, "2"),
        Param::new("Pads", "line spacing", Units::Mm, "2.54"),
        Param::new("Pads", "drill size", Units::Mm, "0.8"),
        Param::new("Body", "outline x margin", Units::Mm, "1"),
        Param::new("Body", "outline y margin", Units::Mm, "0.5"),
    ]);
    list
}

fn zoic_parameters() -> Vec<Param> {
    let mut list = common_parameters();
    list.extend([
        Param::new("Pads", "pitch", Units::Mm, "0.6"),
        Param::new("Pads", "pad width", Units::Mm, "0.6"),
        Param::new("Pads", "pad height", Units::Mm, "1.8"),
        Param::new("Pads", "line spacing", Units::Mm, "5.2"),
        Param::new("Body", "outline x margin", Units::Mm, "0.5"),
        Param::new("Body", "outline y margin", Units::Mm, "1"),
    ]);
    list
}

fn zip_value(params: &Params) -> String {
    let name = match params.num("Pads", "line count") as i64 {
        1 => "SIP",
        2 => "ZIP",
        _ => "xIP",
    };
    format!("{name}-{}", params.num("Pads", "pad count") as i64)
}

fn zoic_value(params: &Params) -> String {
    format!("ZOIC--{}", params.num("Pads", "pad count") as i64)
}

fn rowed_pad(params: &Params, through_hole: bool) -> Pad {
    let (v_size, h_size) = (params.num("Pads", "pad height"), params.num("Pads", "pad width"));
    if through_hole {
        th_pad(v_size, h_size, params.num("Pads", "drill size"), PadShape::Oval, 0.0)
    } else {
        smd_pad(v_size, h_size, PadShape::Rectangle, 0.0)
    }
}

fn build(params: &Params, draw: &mut Draw, through_hole: bool) {
    let pad_count = params.num("Pads", "pad count") as i64;
    let pad_v_size = params.num("Pads", "pad height");
    let pad_h_size = params.num("Pads", "pad width");
    let line_pitch = params.num("Pads", "line spacing");
    let pad_pitch = params.num("Pads", "pitch");
    let line_count = params.num("Pads", "line count") as i64;

    let array = PadArray::new(rowed_pad(params, through_hole));
    array.z_grid(draw, pad_count, line_count, line_pitch, pad_pitch, (0.0, 0.0));

    let ssx_offset = pad_h_size / 2.0 + params.num("Body", "outline x margin");
    let ssy_offset = pad_v_size / 2.0 + params.num("Body", "outline y margin");

    let pin1_pos_x = pad_pitch * (pad_count - 1) as f64 / 2.0;
    let pin1_pos_y = line_pitch * (line_count - 1) as f64 / 2.0;
    let leftx = pin1_pos_x + ssx_offset;
    let lowy = pin1_pos_y + ssy_offset;

    let mut cornery = lowy;
    let linew = draw.line_thickness();
    if params.truth("Body", "silkscreen inside") && line_count == 2 {
        cornery = pin1_pos_y - ssy_offset;
        if cornery < linew {
            cornery = linew;
        }
    }

    let thick = draw.line_thickness();
    draw.set_line_thickness(from_mm(0.12));
    let (size_x, size_y) = (leftx * 2.0, cornery * 2.0);
    let setback = from_mm(1.0).min(size_y / 2.0);
    draw.box_with_diagonal_at_corner(0.0, 0.0, size_x, size_y, setback, Flip::Y);

    let cmargin_x = params.num("Body", "courtyard margin");
    let cmargin_y = cmargin_x;
    draw.set_layer(F_CRTYD);
    let sizex = put_on_grid_mm((pin1_pos_x + cmargin_x) * 2.0 + pad_h_size + thick, 0.1);
    let sizey = put_on_grid_mm((pin1_pos_y + cmargin_y) * 2.0 + pad_v_size + thick, 0.1);
    draw.set_line_thickness(from_mm(0.05));
    draw.box_(0.0, 0.0, sizex, sizey);
    draw.set_line_thickness(from_mm(thick));

    let text_size = TEXT_SIZE;
    let t_posy = lowy + text_size;
    draw.value(0.0, t_posy, text_size, 0.0);
    draw.reference(0.0, -t_posy, text_size, 0.0);
    draw.add_text("${REFERENCE}", F_FAB, text_size);
    set_attributes(draw, !through_hole);
}
